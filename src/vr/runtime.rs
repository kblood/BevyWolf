//! A real headset, through OpenXR (`bevy_mod_openxr`): the plugins that draw for it, the controllers, and [`VrPose`].
//!
//! Without a runtime or a headset the XR plugins give up with an error in the log, and the game is played flat.

use std::ops::Deref;

use bevy::app::PluginGroupBuilder;
use bevy::prelude::*;
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::window::{PresentMode, PrimaryWindow};
use bevy::winit::WinitSettings;
use bevy_mod_openxr::action_binding::{OxrSendActionBindings, OxrSuggestActionBinding};
use bevy_mod_openxr::action_set_attaching::OxrAttachActionSet;
use bevy_mod_openxr::action_set_syncing::{OxrActionSetSyncSet, OxrSyncActionSet};
use bevy_mod_openxr::poll_events::{OxrEventHandlerExt, OxrEventIn};
use bevy_mod_openxr::render::update_views;
use bevy_mod_openxr::resources::{OxrInstance, OxrViews};
use bevy_mod_openxr::session::OxrSession;
use bevy_mod_openxr::{add_xr_plugins, openxr_session_available, openxr_session_running};
use bevy_mod_xr::session::{XrPreDestroySession, XrSessionCreated, XrState};
use bevy_mod_xr::spaces::{XrSpace, XrSpaceLocationFlags, XrSpaceSyncSet};
use openxr::{Action, ActionSet, Haptic, HapticVibration, Path, Posef, Vector2f};

use super::{Filled, Hand, LEFT, Place, RIGHT, Rig, VrPose};
use crate::game::{Game, Stage};
use crate::vr::rig::{Pose, floor_for};

/// Bevy's plugins with those for the headset. `window` replaces the one they would ask for, which is see-through.
pub fn plugins(base: PluginGroupBuilder, window: WindowPlugin) -> PluginGroupBuilder {
    // Without pipelined rendering, what a picture is drawn from is a frame younger.
    add_xr_plugins(base.disable::<PipelinedRenderingPlugin>()).set(window)
}

pub fn plugin(app: &mut App) {
    app.configure_sets(PostUpdate, Place.after(update_views))
        .add_systems(Startup, (create_actions.run_if(openxr_session_available), without_headset))
        .add_systems(Update, pace)
        .add_systems(OxrSendActionBindings, suggest_bindings)
        .add_systems(XrSessionCreated, (find_floor, attach_actions, spawn_hands))
        .add_systems(XrPreDestroySession, despawn_hands)
        .add_systems(PreUpdate, sync_actions.before(OxrActionSetSyncSet).run_if(openxr_session_running))
        .add_systems(PreUpdate, fill.in_set(Filled).after(XrSpaceSyncSet).after(OxrActionSetSyncSet))
        .add_systems(PostUpdate, rumble.run_if(openxr_session_running))
        .add_oxr_event_handler(notice_attention);
}

fn without_headset(state: Option<Res<XrState>>) {
    if state.is_some_and(|state| *state == XrState::Unavailable) {
        println!("vr: OpenXR cannot be used; playing in the window");
    }
}

/// While a session runs the headset sets the pace, and waiting for the screen too would halve it. Without one, before it begins
/// or after it has ended, nothing else holds the game back: it waits for the screen and rests behind other windows as usual.
fn pace(
    state: Option<Res<XrState>>,
    game: Option<Res<Game>>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    settings: Option<ResMut<WinitSettings>>,
) {
    let running = state.is_some_and(|state| *state == XrState::Running);
    let present = if running { PresentMode::AutoNoVsync } else { PresentMode::AutoVsync };
    for mut window in &mut windows {
        if window.present_mode != present {
            window.present_mode = present;
        }
    }
    // The other player of a duel must hear from this one also when the window is not in front.
    let duel = game.is_some_and(|game| game.duel.is_some());
    let wanted = if running || duel { WinitSettings::continuous() } else { WinitSettings::default() };
    if let Some(mut settings) = settings
        && (settings.focused_mode != wanted.focused_mode || settings.unfocused_mode != wanted.unfocused_mode)
    {
        *settings = wanted;
    }
}

#[derive(Resource)]
struct Actions {
    set: ActionSet,
    aim: [Action<Posef>; 2],
    stick: [Action<Vector2f>; 2],
    trigger: [Action<bool>; 2],
    grip: [Action<bool>; 2],
    lower: [Action<bool>; 2],
    upper: [Action<bool>; 2],
    menu: [Action<bool>; 2],
    /// For controllers without a stick.
    walk: Action<bool>,
    haptic: [Action<Haptic>; 2],
}

fn create_actions(instance: Res<OxrInstance>, mut commands: Commands) {
    fn both<T: openxr::ActionTy>(set: &ActionSet, name: &str, title: &str) -> openxr::Result<[Action<T>; 2]> {
        let one = |side: &str, title_side: &str| {
            set.create_action(&format!("{side}_{name}"), &format!("{title_side} {title}"), &[])
        };
        Ok([one("left", "Left")?, one("right", "Right")?])
    }
    let create = || -> openxr::Result<Actions> {
        let set = instance.create_action_set("play", "Play", 0)?;
        Ok(Actions {
            aim: both(&set, "aim", "hand")?,
            stick: both(&set, "stick", "stick")?,
            trigger: both(&set, "trigger", "trigger")?,
            grip: both(&set, "grip", "grip")?,
            lower: both(&set, "lower", "lower button")?,
            upper: both(&set, "upper", "upper button")?,
            menu: both(&set, "menu", "menu button")?,
            walk: set.create_action("walk", "Walk ahead", &[])?,
            haptic: both(&set, "haptic", "vibration")?,
            set,
        })
    };
    match create() {
        Ok(actions) => commands.insert_resource(actions),
        Err(error) => error!("The controllers cannot be used: {error}"),
    }
}

fn suggest_bindings(
    actions: Option<Res<Actions>>,
    mut suggestions: MessageWriter<OxrSuggestActionBinding>,
    mut done: Local<bool>,
) {
    // Once: a session that begins again finds its actions attached, and may not be told other bindings for them.
    let Some(actions) = actions.filter(|_| !*done) else { return };
    *done = true;
    // One path that a profile does not know spoils all of that profile, so each lists only its own.
    let mut suggest = |profile: &'static str, action: openxr::sys::Action, hand: usize, input: &str| {
        let binding = format!("/user/hand/{}/{input}", ["left", "right"][hand]);
        let bindings = vec![binding.into()];
        suggestions.write(OxrSuggestActionBinding { action, interaction_profile: profile.into(), bindings });
    };
    const TOUCH: &str = "/interaction_profiles/oculus/touch_controller";
    const INDEX: &str = "/interaction_profiles/valve/index_controller";
    const SIMPLE: &str = "/interaction_profiles/khr/simple_controller";
    for hand in [LEFT, RIGHT] {
        for profile in [TOUCH, INDEX] {
            // Touch has X and Y on the left; Index has A and B on both sides.
            let x_and_y = profile == TOUCH && hand == LEFT;
            let (lower, upper) = if x_and_y { ("input/x/click", "input/y/click") } else { ("input/a/click", "input/b/click") };
            suggest(profile, actions.aim[hand].as_raw(), hand, "input/aim/pose");
            suggest(profile, actions.stick[hand].as_raw(), hand, "input/thumbstick");
            suggest(profile, actions.trigger[hand].as_raw(), hand, "input/trigger/value");
            suggest(profile, actions.grip[hand].as_raw(), hand, "input/squeeze/value");
            suggest(profile, actions.lower[hand].as_raw(), hand, lower);
            suggest(profile, actions.upper[hand].as_raw(), hand, upper);
            suggest(profile, actions.haptic[hand].as_raw(), hand, "output/haptic");
        }
        suggest(SIMPLE, actions.aim[hand].as_raw(), hand, "input/aim/pose");
        suggest(SIMPLE, actions.haptic[hand].as_raw(), hand, "output/haptic");
    }
    // Touch has its menu button on the left only, and Index none that a program may have: there the left stick is pressed.
    suggest(TOUCH, actions.menu[LEFT].as_raw(), LEFT, "input/menu/click");
    suggest(INDEX, actions.menu[LEFT].as_raw(), LEFT, "input/thumbstick/click");
    // The simple controller has a select and a menu button in each hand and nothing else: the left select walks ahead, the
    // right menu button opens doors.
    suggest(SIMPLE, actions.trigger[RIGHT].as_raw(), RIGHT, "input/select/click");
    suggest(SIMPLE, actions.walk.as_raw(), LEFT, "input/select/click");
    suggest(SIMPLE, actions.menu[LEFT].as_raw(), LEFT, "input/menu/click");
    suggest(SIMPLE, actions.grip[RIGHT].as_raw(), RIGHT, "input/menu/click");
}

fn attach_actions(actions: Option<Res<Actions>>, mut attach: MessageWriter<OxrAttachActionSet>) {
    if let Some(actions) = actions {
        attach.write(OxrAttachActionSet(actions.set.clone()));
    }
}

fn sync_actions(actions: Option<Res<Actions>>, mut sync: MessageWriter<OxrSyncActionSet>) {
    if let Some(actions) = actions {
        sync.write(OxrSyncActionSet(actions.set.clone()));
    }
}

/// Tracking space has its zero on the floor where the runtime has a STAGE space, which OpenXR does not promise. Without one
/// `bevy_mod_openxr` uses LOCAL, whose zero is near the head, and the head then goes where the flat game's eye is.
fn find_floor(session: Option<Res<OxrSession>>, mut rig: ResMut<Rig>) {
    let Some(session) = session else { return };
    let session: &openxr::Session<_> = session.deref().deref();
    // A session that cannot even say this is about to be replaced.
    let Ok(spaces) = session.enumerate_reference_spaces() else { return };
    let stage = spaces.contains(&openxr::ReferenceSpaceType::STAGE);
    rig.floor = if stage { 0.0 } else { floor_for(0.0, rig.scale) };
}

/// The space that follows a controller, under the tracking root.
#[derive(Component)]
struct HandSpace(usize);

fn spawn_hands(actions: Option<Res<Actions>>, session: Option<Res<OxrSession>>, mut commands: Commands) {
    let (Some(actions), Some(session)) = (actions, session) else { return };
    for hand in [LEFT, RIGHT] {
        match session.create_action_space(&actions.aim[hand], Path::NULL, Isometry3d::IDENTITY) {
            Ok(space) => {
                commands.spawn((space, HandSpace(hand)));
            }
            Err(error) => error!("A controller has no position: {error}"),
        }
    }
}

/// A space does not outlive its session.
fn despawn_hands(hands: Query<Entity, With<HandSpace>>, mut commands: Commands) {
    hands.iter().for_each(|hand| commands.entity(hand).despawn());
}

fn fill(
    state: Option<Res<XrState>>,
    session: Option<Res<OxrSession>>,
    views: Option<Res<OxrViews>>,
    actions: Option<Res<Actions>>,
    hands: Query<(&HandSpace, &Transform, &XrSpaceLocationFlags), With<XrSpace>>,
    mut pose: ResMut<VrPose>,
) {
    let running = state.is_some_and(|state| *state == XrState::Running);
    let Some(session) = session.filter(|_| running) else {
        (pose.head, pose.hands) = (None, default());
        return;
    };
    pose.head = views.and_then(|views| head(&views));
    let mut read = [Hand::default(); 2];
    if let Some(actions) = actions {
        let session: &openxr::Session<_> = session.deref().deref();
        let pressed = |action: &Action<bool>| {
            action.state(session, Path::NULL).is_ok_and(|state| state.is_active && state.current_state)
        };
        for (hand, read) in read.iter_mut().enumerate() {
            let stick = actions.stick[hand].state(session, Path::NULL).ok().filter(|state| state.is_active);
            *read = Hand {
                aim: None,
                stick: stick.map_or([0.0; 2], |state| [state.current_state.x, state.current_state.y]),
                trigger: pressed(&actions.trigger[hand]),
                grip: pressed(&actions.grip[hand]),
                lower: pressed(&actions.lower[hand]),
                upper: pressed(&actions.upper[hand]),
                menu: pressed(&actions.menu[hand]),
            };
        }
        if pressed(&actions.walk) {
            read[LEFT].stick = [0.0, 1.0];
        }
    }
    for (space, place, flags) in &hands {
        let (position, orientation) = (place.translation.to_array(), place.rotation.to_array());
        read[space.0].aim = flags.rotation_tracked.then_some(Pose { position, orientation });
    }
    pose.hands = read;
}

/// Without the focus of the runtime the player is not with the game: he has taken the headset off, or has a menu of the
/// runtime's before him.
fn notice_attention(event: OxrEventIn, mut pose: ResMut<VrPose>) {
    if let openxr::Event::SessionStateChanged(changed) = &*event {
        pose.away = changed.state() != openxr::SessionState::FOCUSED;
    }
}

/// A short shake in the hand that shot, and in both when the player is hurt.
fn rumble(
    actions: Option<Res<Actions>>,
    session: Option<Res<OxrSession>>,
    rig: Res<Rig>,
    stage: Res<State<Stage>>,
    game: Res<Game>,
    mut pain_before: Local<f64>,
) {
    let hurt = game.pain > std::mem::replace(&mut *pain_before, game.pain);
    let (Some(actions), Some(session)) = (actions, session) else { return };
    let session: &openxr::Session<_> = session.deref().deref();
    let pulse = |hand: usize, strength: f32, milliseconds: i64| {
        let long = openxr::Duration::from_nanos(milliseconds * 1_000_000);
        let shake = HapticVibration::new().amplitude(strength).duration(long).frequency(openxr::FREQUENCY_UNSPECIFIED);
        // A controller that cannot shake is no reason to stop.
        let _ = actions.haptic[hand].apply_feedback(session, Path::NULL, &shake);
    };
    if *stage.get() == Stage::Playing && game.shot == Some(0.0) {
        pulse(rig.armed, 0.3, 35);
    }
    if hurt {
        [LEFT, RIGHT].into_iter().for_each(|hand| pulse(hand, 0.5, 90));
    }
}

/// Between the eyes, turned half way from one view to the other. None until the runtime has said where they are.
fn head(views: &OxrViews) -> Option<Pose> {
    let [left, right] = [views.first()?, views.get(1)?];
    let turned = |view: &openxr::View| {
        let turn = view.pose.orientation;
        Quat::from_xyzw(turn.x, turn.y, turn.z, turn.w)
    };
    let at = |view: &openxr::View| Vec3::new(view.pose.position.x, view.pose.position.y, view.pose.position.z);
    let (first, second) = (turned(left), turned(right));
    (first.length_squared() > 0.5 && second.length_squared() > 0.5).then(|| Pose {
        position: at(left).midpoint(at(right)).to_array(),
        orientation: first.slerp(second, 0.5).to_array(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_waits_for_the_screen_unless_a_session_runs() {
        let mut app = App::new();
        app.insert_resource(WinitSettings::continuous()).add_systems(Update, pace);
        let window = app.world_mut().spawn((Window::default(), PrimaryWindow)).id();
        let mut at = |state: XrState| {
            app.insert_resource(state).update();
            let present = app.world().get::<Window>(window).unwrap().present_mode;
            (present, app.world().resource::<WinitSettings>().unfocused_mode == WinitSettings::continuous().unfocused_mode)
        };
        assert_eq!(at(XrState::Idle), (PresentMode::AutoVsync, false));
        assert_eq!(at(XrState::Running), (PresentMode::AutoNoVsync, true));
        assert_eq!(at(XrState::Exiting { should_restart: false }), (PresentMode::AutoVsync, false));
        assert_eq!(at(XrState::Available), (PresentMode::AutoVsync, false));
    }
}
