//! Playing in a headset. The game reads one thing, [`VrPose`]: where the head and the controllers are in the room and what is
//! pressed on them. [`runtime`] fills it from a real headset through OpenXR (`--vr`), [`fake`] from the steps of a script
//! (`--vr-fake`), and [`rig`] has the maths. While no head is tracked, the game is the flat one.
//!
//! What the flat game has on its screen is put into the room by `panel` (status bar, messages, menus, flashes) and `hand` (the
//! weapon), and `keys` has the controllers press keys in the menus. See `docs/VR.md` for how it is played.
//!
//! In a headset `game.yaw` is how the room is turned in the world, and `game.gaze` how far the head is turned in the room.

pub mod fake;
mod hand;
mod keys;
mod panel;
pub mod rig;
pub mod runtime;

use bevy::ecs::system::SystemParam;
use bevy::input::InputSystems;
use bevy::prelude::*;
use bevy::transform::TransformSystems;
use bevy_mod_xr::session::XrTrackingRoot;
use wolf_core::world::Point;

use crate::frontend;
use crate::game::{Course, Game, Stage};
use crate::view::Eye;
use rig::{HeadTracker, Pose, Root, SnapTurn};

const _: () = assert!(rig::TILE == crate::view::TILE);

pub const LEFT: usize = 0;
pub const RIGHT: usize = 1;
/// Tiles a second with the stick pushed all the way: 3 m/s at the usual scale. The flat game's walk would be 6.4 m/s.
pub const WALK: f64 = 1.5;

/// Which headset `--vr` or `--vr-fake` asks for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Headset {
    Real,
    Fake,
}

/// Where the player's head and controllers are in the room, in metres, and what he does with them.
#[derive(Resource, Default)]
pub struct VrPose {
    /// None without a headset.
    pub head: Option<Pose>,
    /// Left and right.
    pub hands: [Hand; 2],
    /// The player's attention is elsewhere: the headset is off his head, or a menu of the runtime is over the game.
    pub away: bool,
}

impl VrPose {
    /// The head, and where it faces in the room, while there is a head that can be used.
    fn tracked(&self) -> Option<(Pose, f64)> {
        self.head.and_then(|head| Some((head, rig::heading(head.orientation)?)))
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Hand {
    /// Where the controller points (OpenXR's aim pose). None while it is not tracked.
    pub aim: Option<Pose>,
    /// `[right, forward]`.
    pub stick: [f32; 2],
    pub trigger: bool,
    pub grip: bool,
    /// A or X, and B or Y.
    pub lower: bool,
    pub upper: bool,
    pub menu: bool,
}

/// What a headset adds to keys and mouse for one step of the game.
pub struct Controls {
    /// The player's own step since the last picture, in tiles along the map.
    pub step: (f64, f64),
    /// What the snap turn adds to the yaw.
    pub turn: f64,
    stick: [f32; 2],
    head: [f32; 4],
    /// How the armed controller is turned, when it last pointed somewhere on the floor.
    hand: Option<[f32; 4]>,
    pub fire: bool,
    pub operate: bool,
    pub next_weapon: bool,
}

impl Controls {
    /// The floor direction of the walking stick, from where the head faces; no longer than 1.
    pub fn walk(&self, yaw: f64) -> (f64, f64) {
        rig::walk(self.stick, self.head, yaw)
    }

    /// Where the armed controller points on the floor.
    pub fn aim(&self, yaw: f64) -> Option<Point> {
        rig::aim(self.hand?, yaw).map(|(x, z)| Point::new(x, z))
    }
}

/// The controls on their way to the game.
#[derive(Resource, Default)]
pub struct Pending(pub Option<Controls>);

/// What is remembered from one picture to the next.
#[derive(Resource)]
pub struct Rig {
    /// Drawing units in a real metre.
    scale: f32,
    /// How high in the world the zero of tracking space is: 0 when it is the floor of the room.
    floor: f32,
    tracker: HeadTracker,
    snap: SnapTurn,
    before: [Hand; 2],
    /// The hand that fired last: it aims.
    armed: usize,
    pointed: Option<[f32; 4]>,
    /// The headset had the player's attention a picture ago.
    attended: bool,
    /// He turned away where the game goes on without him, and is still away: it is to wait for him in the menu.
    owed: bool,
    /// Triggers that were down before there was play; they fire only after they were let go.
    spent: [bool; 2],
    /// The player could walk a picture ago.
    playing: bool,
    /// There was a head a picture ago.
    tracked: bool,
}

impl Rig {
    fn root(&self, game: &Game, head: [f32; 3]) -> Root {
        Root::new((game.at.x, game.at.z), game.yaw, self.tracker.anchor(head), self.scale, self.floor)
    }
}

/// For the view: where the head is, if there is one.
#[derive(SystemParam)]
pub struct Looker<'w> {
    pose: Option<Res<'w, VrPose>>,
    rig: Option<Res<'w, Rig>>,
}

impl Looker<'_> {
    /// The head's place on the map.
    pub fn head(&self, game: &Game) -> Option<Point> {
        let (head, _) = self.pose.as_ref()?.tracked()?;
        let [x, _, z] = self.rig.as_ref()?.root(game, head.position).point(head.position);
        Some(Point::new(f64::from(x / rig::TILE), f64::from(z / rig::TILE)))
    }
}

/// The room is put into the world here; what tracks the head must have done so before.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct Place;

/// [`VrPose`] is filled here.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct Filled;

pub struct VrPlugin {
    pub headset: Headset,
    /// Drawing units in a real metre.
    pub scale: f32,
}

impl Plugin for VrPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<VrPose>()
            .init_resource::<Pending>()
            .insert_resource(Rig {
                scale: self.scale,
                floor: 0.0,
                tracker: default(),
                snap: default(),
                before: default(),
                armed: RIGHT,
                pointed: None,
                tracked: false,
                attended: false,
                owed: false,
                spent: [false; 2],
                playing: false,
            })
            .add_systems(PostStartup, (panel::hang, hand::hang))
            .add_systems(PreUpdate, keys::press.after(InputSystems).after(Filled))
            .add_systems(Update, read.before(Course))
            .add_systems(PostUpdate, (place, panel::carry, panel::veil, hand::hold).chain().in_set(Place).before(TransformSystems::Propagate));
        app.add_plugins(match self.headset {
            Headset::Real => runtime::plugin,
            Headset::Fake => fake::plugin,
        });
    }
}

/// Turns what the headset says into what the game is to do.
fn read(
    pose: Res<VrPose>,
    stage: Res<State<Stage>>,
    mut game: ResMut<Game>,
    mut rig: ResMut<Rig>,
    mut controls: ResMut<Pending>,
    mut next: ResMut<NextState<Stage>>,
) {
    let rig = &mut *rig;
    let before = std::mem::replace(&mut rig.before, pose.hands);
    // A game that the player has turned away from waits for him in the menu. A duel does not wait. Get Psyched and death go on into
    // play by themselves, so there the wait is owed until the play begins.
    let attended = pose.tracked().is_some() && !pose.away;
    let left = std::mem::replace(&mut rig.attended, attended) && !attended;
    let goes_on = matches!(stage.get(), Stage::Playing | Stage::Ready | Stage::Dead);
    rig.owed = !attended && goes_on && (rig.owed || left);
    let playing = *stage.get() == Stage::Playing;
    if rig.owed && playing && game.duel.is_none() {
        game.line = frontend::RESUME;
        next.set(Stage::Menu);
    }
    // The trigger that chooses "Back to Game" is still down when play goes on, and is not to shoot there.
    for (spent, hand) in rig.spent.iter_mut().zip(&pose.hands) {
        *spent = hand.trigger && (*spent || !playing);
    }
    let Some((head, heading)) = pose.tracked() else {
        game.in_headset = false;
        // The headset is gone: the flat game looks on where the head did.
        if std::mem::take(&mut rig.tracked) {
            (game.yaw, game.gaze, game.placed) = (game.look(), 0.0, true);
        }
        rig.tracker.forget();
        controls.0 = None;
        return;
    };
    rig.tracked = true;
    (game.gaze, game.in_headset) = (heading, true);
    // The way the head went while a menu or a page was up, or the player lay dead, does not count, nor does it after he was put
    // elsewhere. Until then the room stays where it is and the head moves in it.
    // Get Psyched is the start of being somewhere: the room goes with the head there, so that play begins over the spawn.
    let ready = *stage.get() == Stage::Ready;
    if ready || playing && (game.placed || !rig.playing) {
        rig.tracker.forget();
    }
    rig.playing = playing;
    let step = if playing {
        rig.tracker.step(head.position, game.yaw, rig.scale)
    } else {
        // Also when the headset has been away and comes back to a menu: the world there is not to follow the head.
        if !ready {
            rig.tracker.hold(head.position);
        }
        (0.0, 0.0)
    };

    let pressed = |button: fn(&Hand) -> bool| [LEFT, RIGHT].map(|hand| button(&pose.hands[hand]) && !button(&before[hand]));
    let either = |hands: [bool; 2]| hands.contains(&true);
    let triggers = pressed(|hand| hand.trigger);
    if triggers[RIGHT] {
        rig.armed = RIGHT;
    } else if triggers[LEFT] {
        rig.armed = LEFT;
    }
    let armed = &pose.hands[rig.armed];
    match armed.aim {
        // Nearly straight up or down it aims nowhere; the last direction stays then.
        Some(aim) if rig::aim(aim.orientation, 0.0).is_some() => rig.pointed = Some(aim.orientation),
        Some(_) => {}
        None => rig.pointed = None,
    }
    let turn = if *stage.get() == Stage::Playing { rig.snap.turn(pose.hands[RIGHT].stick[0]) } else { 0.0 };
    controls.0 = Some(Controls {
        step,
        turn,
        stick: pose.hands[LEFT].stick,
        head: head.orientation,
        hand: rig.pointed,
        fire: armed.trigger && !rig.spent[rig.armed],
        operate: either(pressed(|hand| hand.grip)) || either(pressed(|hand| hand.lower)),
        next_weapon: either(pressed(|hand| hand.upper)),
    });
}

/// Puts the room into the world so that the head is over the player, and the camera of the window where the head is.
fn place(
    pose: Res<VrPose>,
    stage: Res<State<Stage>>,
    mut game: ResMut<Game>,
    rig: Res<Rig>,
    mut root: Query<&mut Transform, With<XrTrackingRoot>>,
    mut eye: Query<&mut Transform, (With<Eye>, Without<XrTrackingRoot>)>,
) {
    let Some((head, _)) = pose.tracked() else { return };
    // A new floor, a loaded save or a script put the player somewhere, looking some way: the room is turned so that he does.
    if game.placed && stage.get().scene() {
        game.yaw = rig::facing(game.yaw, head.orientation);
        game.placed = false;
    }
    let placed = rig.root(&game, head.position);
    let turn = Quat::from_array(placed.rotation());
    for mut root in &mut root {
        *root = Transform::from_translation(placed.position.into()).with_rotation(turn).with_scale(Vec3::splat(placed.scale));
    }
    // The window shows what the head sees, and what hangs before that camera comes along.
    let looking = turn * Quat::from_array(head.orientation);
    for mut eye in &mut eye {
        *eye = Transform::from_translation(placed.point(head.position).into()).with_rotation(looking);
    }
}
