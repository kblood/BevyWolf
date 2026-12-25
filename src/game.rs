//! The course of a game: menu, floors, death and the way from floor to floor. The rules themselves are `wolf_core::world`.
use std::sync::Arc;

use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;
use wolf_core::builtin::WEAPON_TICS;
use wolf_core::data::WolfData;
use wolf_core::definition::GameDefinition;
use wolf_core::rng::Rng;
use wolf_core::world::{Event, LevelStats, Point, Snapshot, TICS, World};

use crate::options::Options;

const WALK: f64 = 3.2;
const RUN: f64 = 6.4;
/// Radians per second.
const TURN: f64 = 2.4;
const MOUSE: f64 = 0.0022;
/// A picture that took longer counts as this long, so that nothing jumps through a wall.
const LONGEST_STEP: f64 = 0.2;
const DEATH_SECONDS: f64 = 2.5;
const MESSAGE_SECONDS: f64 = 2.5;

#[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Stage {
    #[default]
    Title,
    Menu,
    Playing,
    Dead,
    /// The floor is done; its counters are shown.
    Tally,
    Victory,
}

/// Lines of the menu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Line {
    Continue,
    New,
    Episode,
    Skill,
    Quit,
}
pub const LINES: [Line; 5] = [Line::Continue, Line::New, Line::Episode, Line::Skill, Line::Quit];

#[derive(Resource)]
pub struct Game {
    pub data: WolfData,
    pub rules: Option<Arc<GameDefinition>>,
    pub world: Option<World>,
    /// Counts the floors begun, so that the view knows when to build anew.
    pub floor: u32,
    pub at: Point,
    /// 0 looks north, a quarter turn more looks west.
    pub yaw: f64,
    pub skill: u8,
    pub episode: usize,
    pub line: usize,
    pub message: Option<(String, f64)>,
    /// Tics since the last shot, if its pictures still run.
    pub shot: Option<f64>,
    trigger: bool,
    /// 1 when just hurt, falling to 0.
    pub pain: f64,
    pub tally: Option<(LevelStats, Option<usize>)>,
    waited: f64,
    /// For the sounds; emptied by them.
    pub heard: Vec<Event>,
    start: Option<usize>,
    /// The same chances each time.
    scripted: bool,
}

impl Game {
    pub fn new(data: WolfData, options: &Options) -> Self {
        let rules = data.definition.clone().map(Arc::new);
        Self {
            data,
            rules,
            world: None,
            floor: 0,
            at: Point::default(),
            yaw: 0.0,
            skill: options.skill,
            episode: 0,
            line: 1,
            message: None,
            shot: None,
            trigger: false,
            pain: 0.0,
            tally: None,
            waited: 0.0,
            heard: Vec::new(),
            start: options.map,
            scripted: options.script.is_some(),
        }
    }

    pub fn episodes(&self) -> usize {
        self.data.maps.len().div_ceil(10).max(1)
    }

    pub fn begin(&mut self, map: usize, carried: Option<Snapshot>) {
        let Some(map) = self.data.maps.get(map).or(self.data.maps.first()) else { return };
        let chances = if self.scripted {
            Rng::seeded(1992)
        } else {
            #[cfg(not(target_arch = "wasm32"))]
            let chances = Rng::from_clock();
            #[cfg(target_arch = "wasm32")]
            let chances = Rng::seeded(js_sys::Date::now() as u64);
            chances
        };
        let mut world = World::new(map.clone(), self.skill, self.rules.clone(), chances);
        if let Some(carried) = carried {
            world.restore(carried);
        }
        (self.at, self.yaw) = (world.spawn.position, world.spawn.yaw);
        println!("floor {}: {} ({} enemies, {} items, {} doors, {} secrets)", map.number, map.name, world.enemies.len(), world.items.len(), world.doors.len(), world.pushwalls.len());
        self.world = Some(world);
        self.floor += 1;
        (self.shot, self.message, self.tally, self.pain, self.waited, self.trigger) = (None, None, None, 0.0, 0.0, true);
    }

    /// The page of the weapon in the player's hand right now.
    pub fn weapon_page(&self) -> Option<usize> {
        let weapon = self.world.as_ref()?.weapon();
        let frame = self.shot.and_then(|tics| weapon.fire_frames.get((tics / f64::from(WEAPON_TICS)) as usize));
        frame.map(|frame| frame.page).or(weapon.idle_page)
    }
}

pub fn plugin(app: &mut App) {
    app.init_state::<Stage>()
        .add_systems(Startup, |mut game: ResMut<Game>, mut next: ResMut<NextState<Stage>>| {
            if let Some(map) = game.start {
                game.begin(map, None);
                next.set(Stage::Playing);
            }
        })
        .add_systems(
            Update,
            (
                title.run_if(in_state(Stage::Title)),
                menu.run_if(in_state(Stage::Menu)),
                play.run_if(in_state(Stage::Playing)),
                dead.run_if(in_state(Stage::Dead)),
                tally.run_if(in_state(Stage::Tally)),
                victory.run_if(in_state(Stage::Victory)),
            )
                .in_set(Course),
        );
    #[cfg(all(feature = "pc", not(target_arch = "wasm32")))]
    app.add_systems(OnEnter(Stage::Playing), hold_mouse(true)).add_systems(OnExit(Stage::Playing), hold_mouse(false));
}

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct Course;

/// While playing the mouse turns the player; elsewhere it is free. A scripted run leaves it alone.
#[cfg(all(feature = "pc", not(target_arch = "wasm32")))]
fn hold_mouse(hold: bool) -> impl Fn(Query<&mut bevy::window::CursorOptions>, Option<Res<crate::script::Script>>) {
    use bevy::window::CursorGrabMode;
    move |mut cursors, script| {
        for mut cursor in cursors.iter_mut().filter(|_| script.is_none()) {
            cursor.visible = !hold;
            cursor.grab_mode = if hold { CursorGrabMode::Locked } else { CursorGrabMode::None };
        }
    }
}

type Keys<'w> = Res<'w, ButtonInput<KeyCode>>;

fn accepted(keys: &ButtonInput<KeyCode>) -> bool {
    keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter, KeyCode::Space])
}

fn title(keys: Keys, mut next: ResMut<NextState<Stage>>) {
    if accepted(&keys) || keys.just_pressed(KeyCode::Escape) {
        next.set(Stage::Menu);
    }
}

fn menu(keys: Keys, mut game: ResMut<Game>, mut next: ResMut<NextState<Stage>>, mut exit: MessageWriter<AppExit>) {
    let count = LINES.len();
    let first = usize::from(game.world.is_none());
    if keys.just_pressed(KeyCode::ArrowDown) {
        game.line = if game.line + 1 == count { first } else { game.line + 1 };
    }
    if keys.just_pressed(KeyCode::ArrowUp) {
        game.line = if game.line <= first { count - 1 } else { game.line - 1 };
    }
    game.line = game.line.max(first);
    let step = isize::from(keys.just_pressed(KeyCode::ArrowRight)) - isize::from(keys.just_pressed(KeyCode::ArrowLeft));
    let accept = accepted(&keys);
    match LINES[game.line] {
        Line::Continue if accept => next.set(Stage::Playing),
        Line::New if accept => {
            let map = game.episode * 10;
            game.begin(map, None);
            next.set(Stage::Playing);
        }
        Line::Episode => {
            let step = step + isize::from(accept);
            let episodes = game.episodes() as isize;
            if step != 0 {
                game.episode = (game.episode as isize + step).rem_euclid(episodes) as usize;
            }
        }
        Line::Skill => {
            let step = step + isize::from(accept);
            if step != 0 {
                game.skill = (game.skill as isize + step).rem_euclid(4) as u8;
            }
        }
        Line::Quit if accept => {
            exit.write(AppExit::Success);
        }
        _ => {}
    }
    if keys.just_pressed(KeyCode::Escape) && game.world.is_some() {
        next.set(Stage::Playing);
    }
}

fn play(
    time: Res<Time>,
    keys: Keys,
    buttons: Res<ButtonInput<MouseButton>>,
    mouse: Res<AccumulatedMouseMotion>,
    mut game: ResMut<Game>,
    mut next: ResMut<NextState<Stage>>,
) {
    let game = &mut *game;
    if keys.just_pressed(KeyCode::Escape) {
        game.line = 0;
        next.set(Stage::Menu);
        return;
    }
    let Some(world) = &mut game.world else { return };
    let delta = time.delta_secs_f64().min(LONGEST_STEP);

    let axis = |plus: &[KeyCode], minus: &[KeyCode]| {
        let held = |codes: &[KeyCode]| f64::from(u8::from(codes.iter().any(|code| keys.pressed(*code))));
        held(plus) - held(minus)
    };
    let ahead = axis(&[KeyCode::ArrowUp, KeyCode::KeyW], &[KeyCode::ArrowDown, KeyCode::KeyS]);
    let sideways = axis(&[KeyCode::KeyD], &[KeyCode::KeyA]);
    let arrows = axis(&[KeyCode::ArrowRight], &[KeyCode::ArrowLeft]);
    let strafes = keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight]);
    let (turn, sideways) = if strafes { (0.0, (sideways + arrows).clamp(-1.0, 1.0)) } else { (arrows, sideways) };
    game.yaw = (game.yaw - turn * TURN * delta - f64::from(mouse.delta.x) * MOUSE).rem_euclid(std::f64::consts::TAU);

    let forward = Point::new(-game.yaw.sin(), -game.yaw.cos());
    let right = Point::new(-forward.z, forward.x);
    let speed = if keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]) { RUN } else { WALK };
    if let Some(way) = Point::default().along(forward, ahead).along(right, sideways).normalized() {
        let step = speed * delta;
        world.move_player(&mut game.at, way.x * step, way.z * step);
    }

    for (number, key) in [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4].into_iter().enumerate() {
        if keys.just_pressed(key) && world.player.weapon != number as u8 {
            world.select_weapon(number as u8);
            game.shot = None;
        }
    }
    if keys.any_just_pressed([KeyCode::Space, KeyCode::KeyE]) {
        world.use_at(game.at, forward);
    }

    // The shot falls with the pull of the trigger; the next one when its pictures are over, or, with a rapid weapon, from half on.
    let held = keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]) || buttons.pressed(MouseButton::Left);
    let weapon = world.weapon();
    let whole = f64::from(WEAPON_TICS * weapon.fire_frames.len().max(4) as u32);
    let again = if weapon.number == 3 { whole / 4.0 } else { whole / 2.0 };
    game.shot = game.shot.map(|tics| tics + delta * TICS);
    let ready = game.shot.is_none_or(|tics| tics >= if weapon.rapid_fire { again } else { whole });
    if held && ready && (weapon.rapid_fire || !game.trigger) {
        game.shot = world.fire(game.at, forward).then_some(0.0);
    }
    if game.shot.is_some_and(|tics| tics >= whole) {
        game.shot = None;
    }
    game.trigger = held;

    world.update(delta, game.at);
    game.pain = (game.pain - delta * 3.0).max(0.0);
    if let Some((_, left)) = &mut game.message {
        *left -= delta;
        if *left <= 0.0 {
            game.message = None;
        }
    }
    for event in std::mem::take(&mut world.events) {
        match &event {
            Event::Message(text) => game.message = Some((text.clone(), MESSAGE_SECONDS)),
            Event::PlayerHurt(damage) => game.pain = (f64::from(*damage) / 12.0).clamp(0.35, 1.0),
            Event::PlayerDied => {
                game.waited = 0.0;
                next.set(Stage::Dead);
            }
            Event::LevelComplete(onward) => {
                game.tally = Some((world.stats(), *onward));
                next.set(Stage::Tally);
            }
            // Only Noah's Ark asks questions, and it needs a definition file that this program does not come with.
            Event::Quiz => world.quiz = None,
            Event::Sound { .. } => {}
        }
        game.heard.push(event);
    }
}

fn dead(time: Res<Time>, mut game: ResMut<Game>, mut next: ResMut<NextState<Stage>>) {
    game.pain = 1.0;
    game.waited += time.delta_secs_f64();
    if game.waited < DEATH_SECONDS {
        return;
    }
    let again = game.world.as_ref().filter(|world| world.can_continue()).map(|world| (world.map.number, world.restart()));
    if let Some((map, carried)) = again {
        game.begin(map, Some(carried));
        next.set(Stage::Playing);
    } else {
        game.world = None;
        next.set(Stage::Menu);
    }
}

fn tally(keys: Keys, mut game: ResMut<Game>, mut next: ResMut<NextState<Stage>>) {
    if !accepted(&keys) {
        return;
    }
    let onward = game.tally.as_ref().and_then(|(_, onward)| *onward).filter(|map| *map < game.data.maps.len());
    if let (Some(map), Some(world)) = (onward, &game.world) {
        let carried = world.transition();
        game.begin(map, Some(carried));
        next.set(Stage::Playing);
    } else {
        next.set(Stage::Victory);
    }
}

fn victory(keys: Keys, mut game: ResMut<Game>, mut next: ResMut<NextState<Stage>>) {
    if accepted(&keys) {
        game.world = None;
        next.set(Stage::Menu);
    }
}
