//! A headset that is not there, for testing: the script says where the head and the controllers are (`head`, `hand`, `stick`
//! and `pad`, see [`crate::script`]), and the window shows what the two eyes would see, side by side.

use bevy::camera::{ClearColorConfig, Viewport};
use bevy::prelude::*;
use bevy::transform::TransformSystems;
use bevy::window::PrimaryWindow;
use bevy_mod_xr::session::XrTrackingRoot;

use super::{Filled, Hand, LEFT, Place, RIGHT, VrPose};
use crate::script::{Script, Stepped};
use crate::view::Eye;
use crate::vr::rig::Pose;

/// Between the eyes, in metres.
const APART: f32 = 0.064;
/// Each eye sees a square of 90 degrees, much as headsets do.
const SIGHT: f32 = std::f32::consts::FRAC_PI_2;

/// The headset of this run is the script's.
#[derive(Resource)]
pub struct Scripted;

/// The player stands in the middle of his room and holds both controllers ahead.
fn standing() -> VrPose {
    let level = |position| Some(Pose { position, orientation: Quat::IDENTITY.to_array() });
    let hand = |x| Hand { aim: level([x, 1.3, -0.3]), ..default() };
    VrPose { head: level([0.0, 1.6, 0.0]), hands: [hand(-0.2), hand(0.2)], away: false }
}

pub fn plugin(app: &mut App) {
    // A runtime's plugins would have made the root of the tracked room.
    app.world_mut().spawn(XrTrackingRoot);
    app.insert_resource(Scripted)
        .insert_resource(standing())
        .add_systems(PostStartup, open_eyes)
        .add_systems(PreUpdate, obey.after(Stepped).in_set(Filled).run_if(resource_exists::<Script>))
        .add_systems(PostUpdate, look.after(Place).before(TransformSystems::Propagate));
}

#[derive(Component)]
pub struct FakeEye(usize);

fn open_eyes(mut commands: Commands, root: Single<Entity, With<XrTrackingRoot>>) {
    for eye in [LEFT, RIGHT] {
        // The second must not wipe away what the first drew.
        let clear_color = if eye == LEFT { ClearColorConfig::Default } else { ClearColorConfig::None };
        let camera = Camera { order: 1 + eye as isize, clear_color, ..default() };
        // Under a scaled root, near and far are in metres.
        let projection = Projection::Perspective(PerspectiveProjection { fov: SIGHT, near: 0.05, far: 1000.0, ..default() });
        commands.entity(*root).with_child((Camera3d::default(), camera, projection, FakeEye(eye)));
    }
}

/// Puts the two cameras where the eyes are, and each into its half of the window. Without a head the window shows the flat game,
/// as it would be shown on the screen beside a headset that is gone.
fn look(
    pose: Res<VrPose>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut eyes: Query<(&FakeEye, &mut Transform, &mut Camera)>,
    mut window_eye: Query<&mut Camera, (With<Eye>, Without<FakeEye>)>,
) {
    let size = window.physical_size();
    let side = (size.x / 2).min(size.y);
    let there = pose.head.is_some();
    window_eye.iter_mut().for_each(|mut camera| camera.is_active = !there);
    for (eye, mut place, mut camera) in &mut eyes {
        camera.is_active = there;
        if let Some(head) = pose.head {
            let turn = Quat::from_array(head.orientation);
            let aside = if eye.0 == LEFT { -APART / 2.0 } else { APART / 2.0 };
            *place = Transform::from_translation(Vec3::from(head.position) + turn * Vec3::X * aside).with_rotation(turn);
        }
        let corner = UVec2::new(size.x / 2 - side + side * eye.0 as u32, (size.y - side) / 2);
        if side > 0 && camera.viewport.as_ref().is_none_or(|old| old.physical_position != corner || old.physical_size.x != side) {
            camera.viewport = Some(Viewport { physical_position: corner, physical_size: UVec2::splat(side), ..default() });
        }
    }
}

/// Does what the script says of head and hands.
fn obey(mut script: ResMut<Script>, mut pose: ResMut<VrPose>, mut exit: MessageWriter<AppExit>) {
    for line in std::mem::take(&mut script.headset) {
        if carry_out(&line, &mut pose).is_none() {
            eprintln!("script: cannot do: {line}");
            exit.write(AppExit::error());
        }
    }
}

/// `head X Y Z [YAW PITCH ROLL]`, `head off`, `hand SIDE ...` likewise, `stick SIDE RIGHT FORWARD`, `pad SIDE BUTTONS` and
/// `release`. Metres in the room; degrees, a positive yaw to the left and a positive pitch up.
fn carry_out(line: &str, pose: &mut VrPose) -> Option<()> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let side = || match words.get(1).copied() {
        Some("left") => Some(LEFT),
        Some("right") => Some(RIGHT),
        _ => None,
    };
    let number = |index: usize| words.get(index).and_then(|word| word.parse::<f32>().ok());
    let place = |from: usize| {
        if words.get(from) == Some(&"off") {
            return Some(None);
        }
        let angle = |index: usize| number(from + 3 + index).unwrap_or(0.0).to_radians();
        let turn = Quat::from_euler(EulerRot::YXZ, angle(0), angle(1), angle(2));
        Some(Some(Pose { position: [number(from)?, number(from + 1)?, number(from + 2)?], orientation: turn.to_array() }))
    };
    match words.first().copied()? {
        "head" => pose.head = place(1)?,
        "hand" => pose.hands[side()?].aim = place(2)?,
        "stick" => pose.hands[side()?].stick = [number(2)?, number(3)?],
        "pad" => {
            let hand = &mut pose.hands[side()?];
            for button in words.get(2)?.split('+') {
                *match button {
                    "trigger" => &mut hand.trigger,
                    "grip" => &mut hand.grip,
                    "a" => &mut hand.lower,
                    "b" => &mut hand.upper,
                    "menu" => &mut hand.menu,
                    _ => return None,
                } = true;
            }
        }
        "release" => {
            for hand in &mut pose.hands {
                *hand = Hand { aim: hand.aim, stick: hand.stick, ..default() };
            }
        }
        _ => return None,
    }
    Some(())
}
