//! The weapon in the hand that fired last, as the picture of it that the flat game shows, and a faint line to where it shoots.
//!
//! A shot goes along the floor, from where the player stands in the way the controller points. The line is therefore not the
//! controller's own forward: it goes from the hand to the place on the wall that the shot would reach.

use bevy::prelude::*;
use bevy_mod_xr::session::XrTrackingRoot;

use super::{Rig, VrPose, rig};
use crate::game::{Game, Stage};
use crate::view::{Faces, Looks};

/// The picture of a weapon, in metres. Its dots are higher than wide, as all of the game's are; the weapon itself fills only a
/// small part of it, at the bottom.
const WIDE: f32 = 0.35;
const HIGH: f32 = WIDE * 1.2;
/// The middle of the picture from where the controller aims: its lower edge is a little below the hand.
const MIDDLE: Vec3 = Vec3::new(0.0, HIGH / 2.0 - 0.06, -0.02);
/// The line begins this far from the hand, past the weapon, and is this thick and at most this long, in metres.
const LINE_FROM: f32 = 0.1;
const LINE_THICK: f32 = 0.004;
const LINE_LONGEST: f32 = 8.0;

#[derive(Component)]
pub struct Weapon;

#[derive(Component)]
pub struct Line;

/// The picture, to be seen from both sides.
fn card() -> Mesh {
    let (x, y) = (WIDE / 2.0, HIGH / 2.0);
    let [low_left, low_right, high_right, high_left] = [(-x, -y), (x, -y), (x, y), (-x, y)].map(|(x, y)| Vec3::new(x, y, 0.0));
    let mut faces = Faces::default();
    faces.add([low_left, low_right, high_right, high_left], 1.0);
    faces.add([low_right, low_left, high_left, high_right], 1.0);
    faces.mesh()
}

pub(super) fn hang(
    mut commands: Commands,
    root: Query<Entity, With<XrTrackingRoot>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Ok(root) = root.single() else { return };
    let (base_color, alpha_mode) = (Color::srgba(1.0, 0.85, 0.4, 0.3), AlphaMode::Blend);
    let light = StandardMaterial { base_color, alpha_mode, unlit: true, fog_enabled: false, ..default() };
    let beam = Cuboid::new(LINE_THICK, LINE_THICK, 1.0);
    commands.entity(root).with_children(|room| {
        let none = MeshMaterial3d::<StandardMaterial>(Handle::default());
        room.spawn((Weapon, Mesh3d(meshes.add(card())), none, Transform::default(), Visibility::Hidden));
        room.spawn((Line, Mesh3d(meshes.add(beam)), MeshMaterial3d(materials.add(light)), Transform::default(), Visibility::Hidden));
    });
}

/// Puts the weapon into the armed hand, and the line before it.
pub(super) fn hold(
    pose: Res<VrPose>,
    stage: Res<State<Stage>>,
    game: Res<Game>,
    rig: Res<Rig>,
    mut looks: ResMut<Looks>,
    mut weapon: Query<(&mut Transform, &mut Visibility, &mut MeshMaterial3d<StandardMaterial>), With<Weapon>>,
    mut line: Query<(&mut Transform, &mut Visibility), (With<Line>, Without<Weapon>)>,
    (mut images, mut materials): (ResMut<Assets<Image>>, ResMut<Assets<StandardMaterial>>),
) {
    let (Ok((mut place, mut visible, mut material)), Ok((mut beam, mut beam_visible))) = (weapon.single_mut(), line.single_mut())
    else {
        return;
    };
    let held = pose.tracked().filter(|_| *stage.get() == Stage::Playing).and_then(|(head, _)| Some((head, pose.hands[rig.armed].aim?)));
    let page = held.and_then(|_| game.weapon_page());
    visible.set_if_neq(if page.is_some() { Visibility::Inherited } else { Visibility::Hidden });
    if let (Some(page), Some((_, hand))) = (page, held) {
        let turn = Quat::from_array(hand.orientation);
        *place = Transform::from_translation(Vec3::from(hand.position) + turn * MIDDLE).with_rotation(turn);
        let look = looks.page(page, &game, &mut images, &mut materials);
        if material.0 != look {
            material.0 = look;
        }
    }

    // As the shot: from below the head, in the controller's way laid on the floor, to the first wall.
    let shot = held.and_then(|(head, hand)| {
        let world = game.world.as_ref()?;
        let pointed = rig.pointed?;
        let (on_map, in_room) = (rig::aim(pointed, game.yaw)?, rig::aim(pointed, 0.0)?);
        let reach = rig::tiles(LINE_LONGEST, rig.scale);
        let far = rig::metres(rig::clearance((game.at.x, game.at.z), on_map, reach, |x, z| world.is_wall(x, z)), rig.scale);
        let from = Vec3::from(hand.position);
        let to = Vec3::new(head.position[0] + in_room.0 as f32 * far, from.y, head.position[2] + in_room.1 as f32 * far);
        // Nothing for a hand that is stuck into the wall.
        let ahead = (to - from).dot(Vec3::new(in_room.0 as f32, 0.0, in_room.1 as f32));
        (ahead > 2.0 * LINE_FROM).then_some((from, to))
    });
    beam_visible.set_if_neq(if shot.is_some() { Visibility::Inherited } else { Visibility::Hidden });
    if let Some((from, to)) = shot {
        let way = (to - from).normalize();
        let from = from + way * LINE_FROM;
        let long = Vec3::new(1.0, 1.0, from.distance(to));
        *beam = Transform::from_translation(from.midpoint(to)).looking_to(way, Vec3::Y).with_scale(long);
    }
}
