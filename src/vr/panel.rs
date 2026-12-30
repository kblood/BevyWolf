//! What the flat game has on its screen, as a headset has it: the canvas with the status bar, the messages and the menus on a
//! panel in the room, and over the whole view the flashes of pain and pickups and the darkness of death.
//!
//! The panel is a child of the tracking root, so it lives in the room's metres and goes along with walking and snap turns. It
//! stays put while the head looks about, comes after it when the head has turned well aside, and comes nearer than a wall that is
//! in its place (see [`rig::Panel`]). Without a head the canvas goes back before the camera of the window.

use bevy::prelude::*;
use wolf_core::world::World;

use super::{Rig, VrPose, rig};
use crate::game::{Game, Stage};
use crate::overlay::{SHEET_AWAY, SHEET_DROP, SHEET_WIDE, Sheet, flash};
use crate::view::Eye;

/// In play it is small and low, with the status bar where one glances down to it and the messages a little up and aside.
const PLAY: rig::Shape = rig::Shape { width: 1.2, drop: rig::PANEL_DROP };
/// The menus and pages are all there is to look at, so they are larger and nearly ahead.
const MENU: rig::Shape = rig::Shape { width: 1.5, drop: 0.12 };
/// How long it takes, in seconds, for the eyes of the dead to darken.
const FADE_SECONDS: f64 = 1.5;
/// Before the eyes, in metres: nearer than the panel ever comes.
const VEIL_AWAY: f32 = 0.2;

#[derive(Component)]
pub struct Panel;

/// On the panel, where the canvas hangs: it takes the canvas from where it was before the eye to the panel itself.
#[derive(Component)]
pub struct Board;

/// A pane right before the eyes, where the flat game colours its screen.
#[derive(Component)]
pub struct Veil;

pub(super) fn hang(
    mut commands: Commands,
    root: Query<Entity, With<bevy_mod_xr::session::XrTrackingRoot>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Ok(root) = root.single() else { return };
    // So that the middle of the canvas is at the middle of the panel.
    let board = (Board, Transform::from_xyz(0.0, SHEET_DROP, SHEET_AWAY), Visibility::Inherited);
    commands.entity(root).with_children(|room| {
        room.spawn((Panel, Transform::default(), Visibility::Inherited)).with_child(board);
        let (base_color, alpha_mode) = (Color::NONE, AlphaMode::Blend);
        let tint = StandardMaterial { base_color, alpha_mode, unlit: true, fog_enabled: false, ..default() };
        // Two metres wide, a fifth of a metre before the eyes: farther to the sides than any headset sees.
        room.spawn((Veil, Mesh3d(meshes.add(Rectangle::new(2.0, 2.0))), MeshMaterial3d(materials.add(tint)), Visibility::Hidden));
    });
}

/// Where a wall, a closed door or something that stands in the way is. A shot passes the last of these, the panel should not.
fn solid(world: &World, x: i32, z: i32) -> bool {
    world.is_wall(x, z) || world.fixtures.iter().any(|fixture| fixture.blocking && fixture.position.tile() == (x, z))
}

/// Hangs the canvas on the panel while there is a head, and puts the panel where it is to be seen.
pub(super) fn carry(
    mut commands: Commands,
    pose: Res<VrPose>,
    stage: Res<State<Stage>>,
    game: Res<Game>,
    rig: Res<Rig>,
    time: Res<Time>,
    board: Query<Entity, With<Board>>,
    eye: Query<Entity, With<Eye>>,
    sheets: Query<(Entity, &ChildOf), With<Sheet>>,
    mut panel: Query<&mut Transform, With<Panel>>,
    (mut follower, mut was_scene): (Local<rig::Panel>, Local<Option<bool>>),
) {
    let (Ok(board), Ok(eye), Ok(mut panel)) = (board.single(), eye.single(), panel.single_mut()) else { return };
    let tracked = pose.tracked();
    let home = if tracked.is_some() { board } else { eye };
    for (sheet, on) in &sheets {
        if on.parent() != home {
            commands.entity(sheet).insert(ChildOf(home));
        }
    }
    let Some((head, _)) = tracked else {
        *was_scene = None;
        return;
    };
    let scene = stage.get().scene();
    // A menu that opens is straight ahead, and so is the status bar when it closes.
    if was_scene.replace(scene) != Some(scene) {
        follower.forget();
    }
    let shape = if scene { PLAY } else { MENU };
    // Far enough for the longest of the feelers, in the open.
    let reach = rig::tiles(2.0 * rig::PANEL_DISTANCE, rig.scale);
    let room = |yaw: f64| {
        game.world.as_ref().map_or(f32::INFINITY, |world| {
            let way = rig::direction(game.yaw + yaw);
            let free = rig::clearance((game.at.x, game.at.z), way, reach, |x, z| solid(world, x, z));
            rig::metres(free, rig.scale)
        })
    };
    let (place, factor) = follower.follow(head, time.delta_secs(), shape, room);
    *panel = Transform::from_translation(place.position.into())
        .with_rotation(Quat::from_array(place.orientation))
        .with_scale(Vec3::splat(factor * shape.width / SHEET_WIDE));
}

/// Colours the whole view: red for pain, yellow for what is picked up, and dark for death. A head that is made to fall does not
/// feel like dying, only like being ill.
pub(super) fn veil(
    pose: Res<VrPose>,
    stage: Res<State<Stage>>,
    game: Res<Game>,
    mut pane: Query<(&mut Transform, &mut Visibility, &MeshMaterial3d<StandardMaterial>), With<Veil>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Ok((mut place, mut visible, material)) = pane.single_mut() else { return };
    let colour = match stage.get() {
        Stage::Playing => flash(&game),
        Stage::Dead => {
            let dark = Color::srgba(0.15, 0.0, 0.0, 0.9);
            let share = (game.front.elapsed / FADE_SECONDS).min(1.0) as f32;
            Some(flash(&game).unwrap_or_else(|| dark.with_alpha(0.0)).mix(&dark, share))
        }
        _ => None,
    };
    let seen = pose.head.zip(colour);
    visible.set_if_neq(if seen.is_some() { Visibility::Inherited } else { Visibility::Hidden });
    let Some((head, colour)) = seen else { return };
    let turn = Quat::from_array(head.orientation);
    *place = Transform::from_translation(Vec3::from(head.position) + turn * Vec3::NEG_Z * VEIL_AWAY).with_rotation(turn);
    if materials.get(&material.0).is_some_and(|material| material.base_color != colour)
        && let Some(mut material) = materials.get_mut(&material.0)
    {
        material.base_color = colour;
    }
}
