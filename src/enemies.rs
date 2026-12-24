//! Enemy spawning and simple AI (owned by the enemies agent).
//!
//! World convention used here: the floor is the XZ plane, tile `(x, y)` has its
//! centre at world `(x + 0.5, z = y + 0.5) * TILE`, and enemies sit at height `0.5`.
//! The player is assumed to use the same convention (its `Transform` is read from
//! the entity carrying `PlayerState`).
//!
//! Behaviour: idle until the player is within sight range and in line of sight,
//! then chase along the tile grid (BFS, refreshed periodically), and attack with
//! `DamagePlayer` once in range with line of sight. Death is `Actor.hp <= 0`,
//! handled here by despawning. Damage itself is applied by the combat module.
use std::collections::VecDeque;

use bevy::prelude::*;

use crate::shared::{Actor, AppState, DamagePlayer, Level, PlayerState, TILE};

/// Coarse AI state. The figures module can read it via `actor_state`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnemyState {
    Idle,
    Chase,
    Attack,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnemyKind {
    Guard,
    Officer,
    Ss,
    Dog,
    Mutant,
    Boss,
}

/// Per-kind tuning. Speeds are tiles per second, times are seconds, distances tiles.
#[derive(Clone, Copy, Debug)]
pub struct KindStats {
    pub hp: i32,
    pub speed: f32,
    pub sight: f32,
    pub range: f32,
    pub damage: i32,
    pub cooldown: f32,
}

pub fn stats(kind: EnemyKind) -> KindStats {
    match kind {
        EnemyKind::Guard => KindStats { hp: 25, speed: 1.6, sight: 10.0, range: 6.0, damage: 6, cooldown: 1.2 },
        EnemyKind::Officer => KindStats { hp: 50, speed: 1.8, sight: 10.0, range: 7.0, damage: 8, cooldown: 1.0 },
        EnemyKind::Ss => KindStats { hp: 100, speed: 1.8, sight: 12.0, range: 7.0, damage: 10, cooldown: 0.8 },
        EnemyKind::Dog => KindStats { hp: 1, speed: 3.0, sight: 10.0, range: 0.9, damage: 12, cooldown: 0.6 },
        EnemyKind::Mutant => KindStats { hp: 45, speed: 2.0, sight: 10.0, range: 6.0, damage: 10, cooldown: 0.8 },
        EnemyKind::Boss => KindStats { hp: 850, speed: 2.0, sight: 14.0, range: 8.0, damage: 20, cooldown: 0.5 },
    }
}

/// AI bookkeeping for one enemy. Spawned alongside `Actor` (which holds hp and code).
#[derive(Component, Clone, Debug)]
pub struct Enemy {
    pub kind: EnemyKind,
    pub state: EnemyState,
    pub cooldown: f32,
    pub path_timer: f32,
    pub next_tile: Option<IVec2>,
}

/// Read-only view of an enemy's AI state, for the figures module.
pub fn actor_state(enemy: &Enemy) -> EnemyState {
    enemy.state
}

/// Map a Wolf object code to an enemy kind.
///
/// Each kind has a stand block and a patrol block of 4 codes each (8 total),
/// repeated for the medium (+36) and hard (+72) difficulty variants.
/// NOTE: these base codes are from working knowledge of the Wolf map format and
/// have not been verified against retail data here; check them against a known map.
pub fn kind_for_code(code: u16) -> Option<EnemyKind> {
    const BLOCKS: [(u16, EnemyKind); 5] = [
        (108, EnemyKind::Guard),
        (116, EnemyKind::Officer),
        (126, EnemyKind::Ss),
        (134, EnemyKind::Dog),
        (234, EnemyKind::Mutant),
    ];
    const DIFFICULTY_OFFSETS: [u16; 3] = [0, 36, 72];

    for (base, kind) in BLOCKS {
        for off in DIFFICULTY_OFFSETS {
            let start = base + off;
            if (start..start + 8).contains(&code) {
                return Some(kind);
            }
        }
    }
    if (214..=224).contains(&code) {
        return Some(EnemyKind::Boss);
    }
    None
}

/// Tile containing a world XZ position.
fn tile_of(p: Vec2) -> IVec2 {
    IVec2::new((p.x / TILE).floor() as i32, (p.y / TILE).floor() as i32)
}

/// World XZ centre of a tile.
fn tile_centre(t: IVec2) -> Vec2 {
    (t.as_vec2() + Vec2::splat(0.5)) * TILE
}

fn tile_open(level: &Level, t: IVec2) -> bool {
    level.wall(t.x, t.y) == 0
}

/// Sample along the segment; blocked if any sampled tile has a nonzero wall code.
fn line_of_sight(level: &Level, a: Vec2, b: Vec2) -> bool {
    let delta = b - a;
    let steps = (delta.length() / 0.1).ceil().max(1.0) as i32;
    for i in 1..steps {
        let p = a + delta * (i as f32 / steps as f32);
        let t = tile_of(p);
        if level.wall(t.x, t.y) != 0 {
            return false;
        }
    }
    true
}

/// First tile to step onto on a shortest 4-connected path from `from` to `to`.
/// Returns `None` if already there or no path exists.
fn next_step(level: &Level, from: IVec2, to: IVec2) -> Option<IVec2> {
    if from == to {
        return None;
    }
    let w = level.width as i32;
    let h = level.height as i32;
    if w <= 0 || h <= 0 {
        return None;
    }
    let idx = |p: IVec2| (p.y * w + p.x) as usize;
    const NONE: usize = usize::MAX;
    let mut parent = vec![NONE; (w * h) as usize];
    let mut queue = VecDeque::new();
    parent[idx(from)] = idx(from);
    queue.push_back(from);

    const DIRS: [IVec2; 4] = [IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y];
    'search: while let Some(cur) = queue.pop_front() {
        for d in DIRS {
            let n = cur + d;
            if n.x < 0 || n.y < 0 || n.x >= w || n.y >= h {
                continue;
            }
            if parent[idx(n)] != NONE || !tile_open(level, n) {
                continue;
            }
            parent[idx(n)] = idx(cur);
            if n == to {
                break 'search;
            }
            queue.push_back(n);
        }
    }

    if parent[idx(to)] == NONE {
        return None;
    }
    // Walk back from the target until the node whose parent is `from`.
    let mut cur = to;
    loop {
        let p = parent[idx(cur)];
        let pp = IVec2::new(p as i32 % w, p as i32 / w);
        if pp == from {
            return Some(cur);
        }
        cur = pp;
    }
}

fn spawn_enemies(mut commands: Commands, level: Res<Level>, existing: Query<Entity, With<Enemy>>) {
    for e in &existing {
        commands.entity(e).despawn();
    }
    for y in 0..level.height {
        for x in 0..level.width {
            let Some(&code) = level.objects.get(level.index(x, y)) else {
                continue;
            };
            let Some(kind) = kind_for_code(code) else {
                continue;
            };
            let c = tile_centre(IVec2::new(x as i32, y as i32));
            commands.spawn((
                Actor { code, hp: stats(kind).hp },
                Enemy {
                    kind,
                    state: EnemyState::Idle,
                    cooldown: 0.0,
                    path_timer: 0.0,
                    next_tile: None,
                },
                Transform::from_xyz(c.x, 0.5, c.y),
            ));
        }
    }
}

fn update_enemies(
    mut commands: Commands,
    time: Res<Time>,
    level: Res<Level>,
    player: Query<&Transform, (With<PlayerState>, Without<Enemy>)>,
    mut enemies: Query<(Entity, &Actor, &mut Transform, &mut Enemy)>,
) {
    let dt = time.delta_secs();
    let Ok(player_tf) = player.single() else {
        return;
    };
    let player_pos = player_tf.translation.xz();
    let player_tile = tile_of(player_pos);

    for (entity, actor, mut tf, mut enemy) in &mut enemies {
        if actor.hp <= 0 {
            commands.entity(entity).despawn();
            continue;
        }
        let s = stats(enemy.kind);
        let pos = tf.translation.xz();
        let dist = pos.distance(player_pos);
        enemy.cooldown = (enemy.cooldown - dt).max(0.0);

        let sees = dist <= s.sight && line_of_sight(&level, pos, player_pos);
        if enemy.state == EnemyState::Idle {
            if !sees {
                continue;
            }
            enemy.state = EnemyState::Chase;
        }

        // In range with line of sight: stop and shoot.
        if dist <= s.range && sees {
            enemy.state = EnemyState::Attack;
            if enemy.cooldown <= 0.0 {
                commands.trigger(DamagePlayer { amount: s.damage });
                enemy.cooldown = s.cooldown;
            }
            continue;
        }
        enemy.state = EnemyState::Chase;

        // Refresh the grid path periodically, or when we have no waypoint.
        enemy.path_timer -= dt;
        if enemy.path_timer <= 0.0 || enemy.next_tile.is_none() {
            enemy.path_timer = 0.3;
            enemy.next_tile = if sees {
                None
            } else {
                next_step(&level, tile_of(pos), player_tile)
            };
        }

        // Pick the movement target: the player when visible, else the next tile centre.
        let target = if sees {
            player_pos
        } else if let Some(t) = enemy.next_tile {
            let c = tile_centre(t);
            if pos.distance(c) < 0.05 {
                // Reached the waypoint; pick a fresh one next frame.
                enemy.next_tile = None;
            }
            c
        } else {
            player_pos
        };

        let to_target = target - pos;
        let step = s.speed * TILE * dt;
        let new_pos = if to_target.length() <= step {
            target
        } else {
            pos + to_target.normalize() * step
        };
        tf.translation.x = new_pos.x;
        tf.translation.z = new_pos.y;
    }
}

/// Enemy plugin. Spawns enemies on entering `AppState::Playing` and runs AI while playing.
pub struct Enemies;

/// Plugin value for `app.add_plugins(enemies::EnemiesPlugin)`, matching the name used in main.rs.
pub const EnemiesPlugin: Enemies = Enemies;

impl Plugin for Enemies {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::Playing), spawn_enemies)
            .add_systems(Update, update_enemies.run_if(in_state(AppState::Playing)));
    }
}
