//! Doors and pushwalls.
//!
//! Door tiles are wall codes 90..=101 in `Level.walls`. A closed door keeps its
//! code there. While it opens or is open the tile is written as 0 so the player
//! and actors can pass; the code is written back once the door is fully shut.
//! Each door tile has a `DoorState` entity that the world-mesh module can read
//! for the open fraction.
//!
//! Assumptions to confirm against the player and world-mesh modules:
//! - World X = tile x and world Z = tile y; a tile spans [x, x+1).
//! - The player is the entity with `PlayerState` + `Transform`; its facing is
//!   `Transform::forward()` (snapped to the dominant cardinal axis).
//! - Pushwall tiles are marked in `Level.objects` with code 98 (info-plane marker),
//!   and the loader keeps that plane in `objects`.
//! - Lock codes: 92/93 need gold (`KEY_GOLD`), 94/95 need silver (`KEY_SILVER`).
//!   Keys are bits in `PlayerState.keys`. Other door codes are unlocked.

use bevy::ecs::query::Or;
use bevy::prelude::*;

use crate::shared::{Actor, AppState, Level, PlayerState, PLAYER_RADIUS};

pub const DOOR_CODE_MIN: u16 = 90;
pub const DOOR_CODE_MAX: u16 = 101;
pub const KEY_GOLD: u8 = 1;
pub const KEY_SILVER: u8 = 2;

/// Info-plane marker for a pushwall tile.
const PUSHWALL_INFO_CODE: u16 = 98;
/// Wall codes that can be pushed are 1..=63 (door codes are excluded).
const WALL_CODE_MAX: u16 = 63;

const DOOR_SLIDE_TIME: f32 = 0.5;
const DOOR_HOLD_TIME: f32 = 4.0;
const DOOR_RECHECK_TIME: f32 = 0.5;
const PUSHWALL_TIME: f32 = 0.6;
/// Distance from a door centre at which walking up to it opens it.
const WALK_IN_REACH: f32 = 0.9;
/// Distance from a door centre at which an occupant blocks it from closing.
const BLOCK_RADIUS: f32 = 0.5 + PLAYER_RADIUS + 0.05;

fn is_door_code(code: u16) -> bool {
    (DOOR_CODE_MIN..=DOOR_CODE_MAX).contains(&code)
}

fn key_for_code(code: u16) -> u8 {
    match code {
        92 | 93 => KEY_GOLD,
        94 | 95 => KEY_SILVER,
        _ => 0,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoorPhase {
    Closed,
    Opening,
    Open,
    Closing,
}

/// One door tile. `open` is 0.0 shut .. 1.0 fully open; the mesh module reads it.
#[derive(Component, Debug, Clone, Copy)]
pub struct DoorState {
    pub tile: (usize, usize),
    /// Index into `Level.walls`.
    pub index: usize,
    /// The original wall code (90..=101), restored when the door shuts.
    pub code: u16,
    /// Required key bit, or 0 if unlocked.
    pub key: u8,
    /// Even codes: the player crosses along X. Odd codes: along Y.
    pub crosses_x: bool,
    pub open: f32,
    pub phase: DoorPhase,
    timer: f32,
}

impl DoorState {
    pub fn open_fraction(&self) -> f32 {
        self.open
    }

    pub fn is_locked(&self) -> bool {
        self.key != 0
    }

    fn center(&self) -> Vec2 {
        Vec2::new(self.tile.0 as f32 + 0.5, self.tile.1 as f32 + 0.5)
    }

    fn unlocked_for(&self, keys: u8) -> bool {
        self.key == 0 || keys & self.key != 0
    }
}

/// A pushwall sliding one tile. `Level.walls` already holds the new position;
/// the mesh module can use `progress()` to draw the slide.
#[derive(Component, Debug, Clone, Copy)]
pub struct PushwallMove {
    pub code: u16,
    pub from: (usize, usize),
    pub to: (usize, usize),
    pub elapsed: f32,
}

impl PushwallMove {
    pub fn progress(&self) -> f32 {
        (self.elapsed / PUSHWALL_TIME).clamp(0.0, 1.0)
    }
}

/// Which level the door entities were built for.
#[derive(Resource, Default)]
struct DoorsBuilt(Option<(String, usize, usize)>);

/// Plugin for doors and pushwalls.
pub struct Doors;

/// Alias so `main.rs` can keep using `doors::DoorsPlugin`.
pub type DoorsPlugin = Doors;

impl Plugin for Doors {
    fn build(&self, app: &mut App) {
        app.init_resource::<DoorsBuilt>()
            .add_systems(OnExit(AppState::Playing), cleanup)
            .add_systems(
                Update,
                (sync_doors, read_use, step_doors, step_pushwalls)
                    .chain()
                    .run_if(in_state(AppState::Playing)),
            );
    }
}

fn occupant_positions(q: &Query<&Transform, Or<(With<PlayerState>, With<Actor>)>>) -> Vec<Vec2> {
    q.iter()
        .map(|t| Vec2::new(t.translation.x, t.translation.z))
        .collect()
}

fn occupied(centre: Vec2, occupants: &[Vec2]) -> bool {
    occupants.iter().any(|p| p.distance(centre) < BLOCK_RADIUS)
}

/// Spawns a `DoorState` for every door tile when a level is first seen.
fn sync_doors(
    mut commands: Commands,
    level: Res<Level>,
    mut built: ResMut<DoorsBuilt>,
    existing: Query<Entity, With<DoorState>>,
) {
    if level.walls.is_empty() || level.width == 0 {
        return;
    }
    let up_to_date = built
        .0
        .as_ref()
        .is_some_and(|(n, w, h)| *n == level.name && *w == level.width && *h == level.height);
    if up_to_date {
        return;
    }
    for e in &existing {
        commands.entity(e).despawn();
    }
    for (i, &code) in level.walls.iter().enumerate() {
        if !is_door_code(code) {
            continue;
        }
        let tile = (i % level.width, i / level.width);
        commands.spawn(DoorState {
            tile,
            index: i,
            code,
            key: key_for_code(code),
            crosses_x: code % 2 == 0,
            open: 0.0,
            phase: DoorPhase::Closed,
            timer: 0.0,
        });
    }
    built.0 = Some((level.name.clone(), level.width, level.height));
}

fn facing_dir(t: &Transform) -> IVec2 {
    let f = *t.forward();
    if f.x.abs() >= f.z.abs() {
        IVec2::new(if f.x >= 0.0 { 1 } else { -1 }, 0)
    } else {
        IVec2::new(0, if f.z >= 0.0 { 1 } else { -1 })
    }
}

fn begin_opening(door: &mut DoorState, level: &mut Level) {
    door.phase = DoorPhase::Opening;
    level.walls[door.index] = 0;
}

/// Handles use-presses (E / Space) and walking up to unlocked doors,
/// and starts pushwall moves.
fn read_use(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut level: ResMut<Level>,
    player: Query<(&Transform, &PlayerState)>,
    mut doors: Query<&mut DoorState>,
    moves: Query<(), With<PushwallMove>>,
    occupants: Query<&Transform, Or<(With<PlayerState>, With<Actor>)>>,
) {
    let Ok((t, ps)) = player.single() else {
        return;
    };
    let pos = Vec2::new(t.translation.x, t.translation.z);
    let ptile = IVec2::new(pos.x.floor() as i32, pos.y.floor() as i32);
    let use_pressed = keys.just_pressed(KeyCode::KeyE) || keys.just_pressed(KeyCode::Space);

    // Walking into an unlocked door opens it.
    for mut door in &mut doors {
        if door.phase != DoorPhase::Closed || !door.unlocked_for(ps.keys) {
            continue;
        }
        let dt = (door.tile.0 as i32 - ptile.x).abs() + (door.tile.1 as i32 - ptile.y).abs();
        if dt == 1 && door.center().distance(pos) < WALK_IN_REACH {
            begin_opening(&mut door, &mut level);
        }
    }

    if !use_pressed {
        return;
    }
    let dir = facing_dir(t);
    let target = ptile + dir;
    if target.x < 0 || target.y < 0 || target.x as usize >= level.width || target.y as usize >= level.height {
        return;
    }
    let (tx, ty) = (target.x as usize, target.y as usize);
    let tindex = level.index(tx, ty);

    // Use on a door: open it if it is unlocked for us, or keep it open.
    for mut door in &mut doors {
        if door.index != tindex {
            continue;
        }
        match door.phase {
            DoorPhase::Closed if door.unlocked_for(ps.keys) => begin_opening(&mut door, &mut level),
            DoorPhase::Closing => door.phase = DoorPhase::Opening,
            DoorPhase::Open => door.timer = DOOR_HOLD_TIME,
            _ => {}
        }
        return;
    }

    // Use on a pushwall: slide it one tile forward if the next tile is free.
    let code = level.wall(target.x, target.y);
    let is_pushwall = (1..=WALL_CODE_MAX).contains(&code)
        && level.objects.get(tindex).copied() == Some(PUSHWALL_INFO_CODE);
    if !is_pushwall || !moves.is_empty() {
        return;
    }
    let next = target + dir;
    if level.wall(next.x, next.y) != 0 {
        return;
    }
    let next_centre = Vec2::new(next.x as f32 + 0.5, next.y as f32 + 0.5);
    let occ = occupant_positions(&occupants);
    if occupied(next_centre, &occ) {
        return;
    }
    let nindex = level.index(next.x as usize, next.y as usize);
    level.walls[tindex] = 0;
    level.walls[nindex] = code;
    if let Some(o) = level.objects.get_mut(tindex) {
        *o = 0;
    }
    if let Some(o) = level.objects.get_mut(nindex) {
        *o = PUSHWALL_INFO_CODE;
    }
    commands.spawn(PushwallMove {
        code,
        from: (tx, ty),
        to: (next.x as usize, next.y as usize),
        elapsed: 0.0,
    });
}

/// Advances the door state machine. Doors stay open while something is in the way.
fn step_doors(
    time: Res<Time>,
    mut level: ResMut<Level>,
    mut doors: Query<&mut DoorState>,
    occupants: Query<&Transform, Or<(With<PlayerState>, With<Actor>)>>,
) {
    let dt = time.delta_secs();
    let occ = occupant_positions(&occupants);
    for mut door in &mut doors {
        let blocked = occupied(door.center(), &occ);
        match door.phase {
            DoorPhase::Closed => {}
            DoorPhase::Opening => {
                door.open = (door.open + dt / DOOR_SLIDE_TIME).min(1.0);
                if door.open >= 1.0 {
                    door.phase = DoorPhase::Open;
                    door.timer = DOOR_HOLD_TIME;
                }
            }
            DoorPhase::Open => {
                door.timer -= dt;
                if door.timer <= 0.0 {
                    if blocked {
                        door.timer = DOOR_RECHECK_TIME;
                    } else {
                        door.phase = DoorPhase::Closing;
                    }
                }
            }
            DoorPhase::Closing => {
                if blocked {
                    door.phase = DoorPhase::Opening;
                } else {
                    door.open = (door.open - dt / DOOR_SLIDE_TIME).max(0.0);
                    if door.open <= 0.0 {
                        door.phase = DoorPhase::Closed;
                        level.walls[door.index] = door.code;
                    }
                }
            }
        }
    }
}

fn step_pushwalls(
    time: Res<Time>,
    mut commands: Commands,
    mut moves: Query<(Entity, &mut PushwallMove)>,
) {
    let dt = time.delta_secs();
    for (e, mut m) in &mut moves {
        m.elapsed += dt;
        if m.elapsed >= PUSHWALL_TIME {
            commands.entity(e).despawn();
        }
    }
}

/// On leaving play: restore open doors' wall codes and drop door entities,
/// so the next level build starts clean.
fn cleanup(
    mut commands: Commands,
    mut built: ResMut<DoorsBuilt>,
    level: Option<ResMut<Level>>,
    doors: Query<(Entity, &DoorState)>,
    moves: Query<Entity, With<PushwallMove>>,
) {
    let mut level = level;
    for (e, d) in &doors {
        if d.phase != DoorPhase::Closed {
            if let Some(l) = level.as_mut() {
                if d.index < l.walls.len() {
                    l.walls[d.index] = d.code;
                }
            }
        }
        commands.entity(e).despawn();
    }
    for e in &moves {
        commands.entity(e).despawn();
    }
    built.0 = None;
}
