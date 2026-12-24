//! Player weapon fire: ammo use, cooldowns, and a grid ray cast that hits the
//! first wall or actor in range.
//!
//! Coordinate convention (assumed, see report): tile (x, y) of the Wolf map maps to
//! world (x, z) with tile centres at integer + 0.5, so the grid cell of a world
//! position is `(floor(p.x), floor(p.z))`. The shooter's origin and aim come from the
//! first `Camera3d` entity's `GlobalTransform`; its forward vector is projected onto
//! the floor plane.
use bevy::prelude::*;

use crate::shared::{Actor, AppState, Level, PlayerState};

/// Player weapons, in Wolf order of increasing power.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Weapon {
    Knife,
    #[default]
    Pistol,
    MachineGun,
    ChainGun,
}

impl Weapon {
    /// Maximum reach in tiles.
    pub fn range(self) -> f32 {
        match self {
            Weapon::Knife => 1.2,
            _ => 32.0,
        }
    }

    /// Damage dealt to an actor per hit (approximate Wolf-like values).
    pub fn damage(self) -> i32 {
        match self {
            Weapon::Knife => 10,
            Weapon::Pistol => 15,
            Weapon::MachineGun => 20,
            Weapon::ChainGun => 25,
        }
    }

    /// Minimum seconds between shots.
    pub fn cooldown(self) -> f32 {
        match self {
            Weapon::Knife => 0.5,
            Weapon::Pistol => 0.3,
            Weapon::MachineGun => 0.12,
            Weapon::ChainGun => 0.07,
        }
    }

    /// Ammo consumed per shot (the knife uses none).
    pub fn ammo_cost(self) -> i32 {
        match self {
            Weapon::Knife => 0,
            _ => 1,
        }
    }

    /// Automatic weapons fire while the button is held; others need a fresh press.
    pub fn is_automatic(self) -> bool {
        matches!(self, Weapon::MachineGun | Weapon::ChainGun)
    }
}

/// The weapon currently in the player's hands.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct CurrentWeapon(pub Weapon);

/// Seconds until the player may fire again.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct FireCooldown(pub f32);

/// Sent after every shot that was actually fired (ammo was spent or knife swung).
#[derive(Message, Debug, Clone, Copy)]
pub struct Shot {
    pub weapon: Weapon,
    /// Distance travelled to the first hit, or the weapon range on a miss.
    pub distance: f32,
    /// The actor entity that was struck, if any.
    pub hit_actor: Option<Entity>,
    /// True when the ray ended on a wall rather than an actor.
    pub hit_wall: bool,
}

pub struct Combat;

impl Plugin for Combat {
    fn build(&self, app: &mut App) {
        app.init_resource::<CurrentWeapon>()
            .init_resource::<FireCooldown>()
            .add_message::<Shot>()
            .add_systems(
                Update,
                (select_weapon, fire_weapon)
                    .chain()
                    .run_if(in_state(AppState::Playing)),
            );
    }
}

/// Number keys 1-4 pick the weapon. Knife, pistol, machine gun, chain gun.
fn select_weapon(keys: Res<ButtonInput<KeyCode>>, mut current: ResMut<CurrentWeapon>) {
    let choice = if keys.just_pressed(KeyCode::Digit1) {
        Some(Weapon::Knife)
    } else if keys.just_pressed(KeyCode::Digit2) {
        Some(Weapon::Pistol)
    } else if keys.just_pressed(KeyCode::Digit3) {
        Some(Weapon::MachineGun)
    } else if keys.just_pressed(KeyCode::Digit4) {
        Some(Weapon::ChainGun)
    } else {
        None
    };
    if let Some(w) = choice {
        current.0 = w;
    }
}

fn fire_weapon(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    level: Option<Res<Level>>,
    current: Res<CurrentWeapon>,
    mut cooldown: ResMut<FireCooldown>,
    mut players: Query<&mut PlayerState>,
    cameras: Query<&GlobalTransform, With<Camera3d>>,
    mut actors: Query<(Entity, &mut Actor, &GlobalTransform)>,
    mut shots: MessageWriter<Shot>,
) {
    cooldown.0 = (cooldown.0 - time.delta_secs()).max(0.0);
    if cooldown.0 > 0.0 {
        return;
    }

    let weapon = current.0;
    let trigger_held = keys.pressed(KeyCode::Space)
        || keys.pressed(KeyCode::ControlLeft)
        || mouse.pressed(MouseButton::Left);
    let trigger_pressed = keys.just_pressed(KeyCode::Space)
        || keys.just_pressed(KeyCode::ControlLeft)
        || mouse.just_pressed(MouseButton::Left);
    let wants_fire = if weapon.is_automatic() { trigger_held } else { trigger_pressed };
    if !wants_fire {
        return;
    }

    let Some(level) = level else { return };
    let Ok(mut player) = players.single_mut() else { return };
    let Ok(camera) = cameras.single() else { return };

    if player.ammo < weapon.ammo_cost() {
        // Out of ammo: nothing fires and the trigger is ignored until a pickup.
        return;
    }

    // Spend ammo and start the cooldown before resolving the shot.
    player.ammo -= weapon.ammo_cost();
    cooldown.0 = weapon.cooldown();

    let origin = camera.translation();
    let forward = camera.forward();
    let dir = Vec2::new(forward.x, forward.z);
    if dir.length_squared() < 1e-6 {
        return;
    }
    let dir = dir.normalize();
    let ox = origin.x;
    let oz = origin.z;

    let range = weapon.range();
    let wall_dist = cast_grid(&level, ox, oz, dir, range);

    // Find the closest actor whose body the ray crosses before the wall.
    let mut best: Option<(Entity, f32)> = None;
    for (entity, actor, transform) in actors.iter() {
        if actor.hp <= 0 {
            continue;
        }
        let p = transform.translation();
        let rel = Vec2::new(p.x - ox, p.z - oz);
        let t = rel.dot(dir);
        if t <= 0.0 || t > range {
            continue;
        }
        let perp = (rel - dir * t).length();
        if perp > ACTOR_RADIUS {
            continue;
        }
        if t > wall_dist {
            continue;
        }
        if best.is_none_or(|(_, bt)| t < bt) {
            best = Some((entity, t));
        }
    }

    let (hit_actor, distance, hit_wall) = match best {
        Some((entity, t)) => {
            if let Ok((_, mut actor, _)) = actors.get_mut(entity) {
                actor.hp -= weapon.damage();
            }
            (Some(entity), t, false)
        }
        None => {
            let wall_hit = wall_dist < range;
            (None, if wall_hit { wall_dist } else { range }, wall_hit)
        }
    };

    shots.write(Shot { weapon, distance, hit_actor, hit_wall });
}

/// Radius of an actor's body in tiles, used for the ray test.
const ACTOR_RADIUS: f32 = 0.35;

/// Steps a ray through the grid and returns the distance to the first solid tile
/// (or `range` if none is hit). Uses a fixed sub-tile step; the step is small
/// enough that a tile is never skipped.
fn cast_grid(level: &Level, ox: f32, oz: f32, dir: Vec2, range: f32) -> f32 {
    const STEP: f32 = 0.02;
    let steps = (range / STEP) as i32;
    let mut t = 0.0_f32;
    for _ in 0..steps {
        t += STEP;
        let x = ox + dir.x * t;
        let z = oz + dir.y * t;
        let cx = x.floor() as i32;
        let cz = z.floor() as i32;
        if level.wall(cx, cz) != 0 {
            return (t - STEP).max(0.0).min(range);
        }
    }
    range
}

/// `main.rs` currently refers to the plugin as `CombatPlugin`; alias it so both names work.
pub type CombatPlugin = Combat;
