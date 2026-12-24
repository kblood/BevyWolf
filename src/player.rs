//! Player: spawn on entering `AppState::Playing`, keyboard/mouse movement with
//! circular tile collision against `Level::wall`, and the death check.
//!
//! Coordinate convention (shared with the world mesh): tile `(tx, ty)` covers
//! world x in `[tx, tx+1)` and world z in `[ty, ty+1)`. Map `y` grows south,
//! which is world `+z`. The camera's eye sits at `EYE_HEIGHT` above the floor.
//!
//! Facing: `PlayerFacing::yaw` is 0 for north (-z), PI/2 for east (+x),
//! PI for south (+z), and 3*PI/2 for west (-x). Increasing yaw turns right.
use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;

use crate::shared::{AppState, Level, PlayerState, PLAYER_RADIUS};

/// Eye height above the floor, in world units (1 unit = 1 tile).
pub const EYE_HEIGHT: f32 = 0.5;
/// Walking speed in tiles per second.
pub const WALK_SPEED: f32 = 4.5;
/// Keyboard turn rate in radians per second.
pub const TURN_SPEED: f32 = 2.8;
/// Mouse-look sensitivity in radians per pixel (right mouse button held).
pub const MOUSE_SENSITIVITY: f32 = 0.0025;
/// Upper bound on one frame's delta so a hitch cannot push through walls.
const MAX_DT: f32 = 0.1;
/// Vertical field of view in radians (about 90 degrees horizontal at 4:3).
const FOV_Y: f32 = 1.287;

/// Heading of the player. Exactly one entity carries this while playing.
#[derive(Component, Clone, Copy, Debug)]
pub struct PlayerFacing {
    /// Radians. 0 = north (-z), PI/2 = east (+x), PI = south (+z), 3PI/2 = west (-x).
    pub yaw: f32,
}

impl PlayerFacing {
    /// Unit forward direction on the map plane, as (x, z).
    pub fn forward(&self) -> Vec2 {
        Vec2::new(self.yaw.sin(), -self.yaw.cos())
    }

    /// Unit right-hand direction on the map plane, as (x, z).
    pub fn right(&self) -> Vec2 {
        Vec2::new(self.yaw.cos(), self.yaw.sin())
    }

    /// Bevy rotation for the camera. Bevy's camera looks down -Z, so the
    /// rotation is the negative of the yaw.
    pub fn rotation(&self) -> Quat {
        Quat::from_rotation_y(-self.yaw)
    }
}

/// Player plugin. Add it with `app.add_plugins(Player)`.
pub struct Player;

impl Plugin for Player {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::Playing), spawn_player)
            .add_systems(
                Update,
                (move_player, check_death).run_if(in_state(AppState::Playing)),
            );
    }
}

/// Find the player start in `Level.objects`. Codes 19..=22 are north, east,
/// south and west. Returns the tile coordinates and yaw.
fn find_start(level: &Level) -> Option<(usize, usize, f32)> {
    if level.width == 0 {
        return None;
    }
    level.objects.iter().enumerate().find_map(|(i, &code)| {
        let yaw = match code {
            19 => 0.0,
            20 => FRAC_PI_2,
            21 => PI,
            22 => 3.0 * FRAC_PI_2,
            _ => return None,
        };
        Some((i % level.width, i / level.width, yaw))
    })
}

fn spawn_player(
    mut commands: Commands,
    level: Option<Res<Level>>,
    existing: Query<Entity, With<PlayerState>>,
) {
    // Re-entering Playing (for example after death) must not leave a second player behind.
    for entity in &existing {
        commands.entity(entity).despawn();
    }

    let (tx, ty, yaw) = match level.as_deref().and_then(find_start) {
        Some(start) => start,
        None => {
            wlog_warn!("no player start (codes 19-22) in level; spawning at tile (1,1) facing north");
            (1, 1, 0.0)
        }
    };

    let facing = PlayerFacing { yaw };
    let projection = Projection::Perspective(PerspectiveProjection {
        fov: FOV_Y,
        ..default()
    });

    commands.spawn((
        PlayerState::default(),
        facing,
        Camera3d::default(),
        projection,
        Transform::from_xyz(tx as f32 + 0.5, EYE_HEIGHT, ty as f32 + 0.5)
            .with_rotation(facing.rotation()),
    ));
}

/// True if a circle of `PLAYER_RADIUS` centred at `p` (map plane x, z) overlaps
/// any non-zero wall tile. Out-of-bounds tiles count as walls (see `Level::wall`).
fn blocked(level: &Level, p: Vec2) -> bool {
    let r = PLAYER_RADIUS;
    let x0 = (p.x - r).floor() as i32;
    let x1 = (p.x + r).floor() as i32;
    let y0 = (p.y - r).floor() as i32;
    let y1 = (p.y + r).floor() as i32;
    for ty in y0..=y1 {
        for tx in x0..=x1 {
            if level.wall(tx, ty) == 0 {
                continue;
            }
            // Closest point on the tile's square to the circle centre.
            let cx = p.x.clamp(tx as f32, tx as f32 + 1.0);
            let cy = p.y.clamp(ty as f32, ty as f32 + 1.0);
            let dx = p.x - cx;
            let dy = p.y - cy;
            if dx * dx + dy * dy < r * r {
                return true;
            }
        }
    }
    false
}

fn move_player(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    mouse: Res<AccumulatedMouseMotion>,
    level: Option<Res<Level>>,
    mut players: Query<(&mut Transform, &mut PlayerFacing), With<PlayerState>>,
) {
    let Some(level) = level else { return };
    let Ok((mut transform, mut facing)) = players.single_mut() else { return };

    let dt = time.delta_secs().min(MAX_DT);

    // Keyboard: arrows and WASD. Turn with Left/Right or A/D. Hold Alt to strafe
    // with the same keys. Forward/back use Up/W and Down/S.
    let pressed = |codes: &[KeyCode]| codes.iter().any(|&k| keys.pressed(k));
    let turn_left = pressed(&[KeyCode::ArrowLeft, KeyCode::KeyA]) as i32;
    let turn_right = pressed(&[KeyCode::ArrowRight, KeyCode::KeyD]) as i32;
    let alt = pressed(&[KeyCode::AltLeft, KeyCode::AltRight]);
    let walk = (pressed(&[KeyCode::ArrowUp, KeyCode::KeyW]) as i32
        - pressed(&[KeyCode::ArrowDown, KeyCode::KeyS]) as i32) as f32;
    let key_turn = (turn_right - turn_left) as f32;
    let (turn, strafe) = if alt { (0.0, key_turn) } else { (key_turn, 0.0) };

    // Mouse look: horizontal drag while the right button is held.
    let mouse_turn = if buttons.pressed(MouseButton::Right) {
        mouse.delta.x * MOUSE_SENSITIVITY
    } else {
        0.0
    };
    facing.yaw = (facing.yaw + mouse_turn + turn * TURN_SPEED * dt).rem_euclid(TAU);

    // Diagonal input is normalised so it is not faster than straight movement.
    let wish = facing.forward() * walk + facing.right() * strafe;
    let step = wish.normalize_or_zero() * WALK_SPEED * dt;

    // Slide: resolve x and z separately so the player can run along walls.
    let mut pos = Vec2::new(transform.translation.x, transform.translation.z);
    let try_x = Vec2::new(pos.x + step.x, pos.y);
    if !blocked(&level, try_x) {
        pos = try_x;
    }
    let try_z = Vec2::new(pos.x, pos.y + step.y);
    if !blocked(&level, try_z) {
        pos = try_z;
    }

    transform.translation.x = pos.x;
    transform.translation.z = pos.y;
    transform.rotation = facing.rotation();
}

fn check_death(players: Query<&PlayerState>, mut next: ResMut<NextState<AppState>>) {
    if players.iter().any(|p| p.health <= 0) {
        next.set(AppState::Dead);
    }
}
