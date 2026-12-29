//! The course of a game: menu, floors, death and the way from floor to floor. The rules themselves are `wolf_core::world`.
use std::sync::Arc;

#[cfg(feature = "pc")]
use bevy::input::mouse::AccumulatedMouseMotion;
#[cfg(feature = "pc")]
use bevy::prelude::*;
#[cfg(not(feature = "pc"))]
use bevy_input::{ButtonInput, keyboard::KeyCode};
use wolf_core::builtin::WEAPON_TICS;
use wolf_core::data::WolfData;
use wolf_core::definition::GameDefinition;
use wolf_core::rng::Rng;
use wolf_core::world::{Event, LevelStats, Point, Snapshot, TICS, World};

use crate::options::Options;
use crate::frontend::{self, Front};
use crate::profile::{Profile, Save, Score};

const WALK: f64 = 3.2;
const RUN: f64 = 6.4;
/// Radians per second.
const TURN: f64 = 2.4;
const MOUSE: f64 = 0.0022;
/// A picture that took longer counts as this long, so that nothing jumps through a wall.
const LONGEST_STEP: f64 = 0.2;
const DEATH_SECONDS: f64 = 2.5;
const MESSAGE_SECONDS: f64 = 2.5;

#[cfg_attr(feature = "pc", derive(States))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Stage {
    #[default]
    SignOn,
    Title,
    Credits,
    Scores,
    Menu,
    Episode,
    Skill,
    Sound,
    Controls,
    Help,
    View,
    Save,
    Load,
    Confirm,
    Ready,
    Playing,
    Dead,
    /// The floor is done; its counters are shown.
    Tally,
    Victory,
    ScoreEntry,
}

impl Stage {
    pub fn scene(self) -> bool {
        matches!(self, Self::Playing | Self::Dead)
    }
}

#[cfg_attr(feature = "pc", derive(Resource))]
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
    pub front: Front,
    pub profile: Profile,
    pub message: Option<(String, f64)>,
    /// Tics since the last shot, if its pictures still run.
    pub shot: Option<f64>,
    trigger: bool,
    /// 1 when just hurt, falling to 0.
    pub pain: f64,
    pub bonus_flash: f64,
    pub tally: Option<Tally>,
    /// For the sounds; emptied by them.
    pub heard: Vec<Event>,
    #[cfg(target_arch = "m68k")]
    pub sim_timing: Option<[u64; 4]>,
    start: Option<usize>,
    /// The same chances each time.
    scripted: bool,
}

impl Game {
    pub fn new(data: WolfData, options: &Options) -> Self {
        let rules = data.definition.clone().map(Arc::new);
        let profile = if options.script.is_some() { Profile::default() } else { Profile::load(&data.id) };
        #[cfg(not(feature = "pc"))]
        let profile = {
            let mut profile = profile;
            if let Some(width) = options.native.view {
                profile.width = width.clamp(160, 320) / 16 * 16;
            }
            profile
        };
        Self {
            data,
            rules,
            world: None,
            floor: 0,
            at: Point::default(),
            yaw: 0.0,
            skill: options.skill,
            episode: 0,
            line: frontend::NEW_GAME,
            front: Front::default(),
            profile,
            message: None,
            shot: None,
            trigger: false,
            pain: 0.0,
            bonus_flash: 0.0,
            tally: None,
            heard: Vec::new(),
            #[cfg(target_arch = "m68k")]
            sim_timing: None,
            start: options.map,
            scripted: options.script.is_some(),
        }
    }

    pub fn episodes(&self) -> usize {
        self.data.maps.len().div_ceil(10).max(1)
    }

    pub fn begin(&mut self, map: usize, carried: Option<Snapshot>) {
        let map = if map < self.data.maps.len() { map } else { 0 };
        if let Some(world) = self.make_world(map, self.skill, carried) {
            self.enter_world(world);
        }
    }

    fn make_world(&self, map: usize, skill: u8, carried: Option<Snapshot>) -> Option<World> {
        let map = self.data.maps.get(map)?;
        let chances = if self.scripted {
            Rng::seeded(1992)
        } else {
            #[cfg(not(target_arch = "wasm32"))]
            let chances = Rng::from_clock();
            #[cfg(target_arch = "wasm32")]
            let chances = Rng::seeded(js_sys::Date::now() as u64);
            chances
        };
        let mut world = World::new(map, skill, self.rules.clone(), chances);
        if let Some(carried) = carried && !world.restore(carried) {
            return None;
        }
        Some(world)
    }

    fn enter_world(&mut self, world: World) {
        (self.at, self.yaw) = (world.spawn.position, world.spawn.yaw);
        println!("floor {}: {} ({} enemies, {} items, {} doors, {} secrets)", world.map.number, world.map.name, world.enemies.len(), world.items.len(), world.doors.len(), world.pushwalls.len());
        self.episode = world.map.number / 10;
        self.world = Some(world);
        self.floor += 1;
        (self.shot, self.message, self.tally, self.pain, self.bonus_flash, self.trigger) = (None, None, None, 0.0, 0.0, true);
    }

    pub fn store_profile(&mut self) -> Result<(), String> {
        if self.scripted { Ok(()) } else { self.profile.store(&self.data.id) }
    }

    pub fn save_slot(&mut self, slot: usize) -> Result<(), String> {
        let world = self.world.as_ref().ok_or("Start a game before saving")?;
        let save = Save { map: world.map.number, at: self.at, yaw: self.yaw, skill: self.skill, state: world.snapshot() };
        let previous = self.profile.saves.get_mut(slot).ok_or("Unknown save slot")?.replace(save);
        if let Err(error) = self.store_profile() {
            self.profile.saves[slot] = previous;
            return Err(error);
        }
        Ok(())
    }

    pub fn load_slot(&mut self, slot: usize) -> Result<(), String> {
        let save = self.profile.saves.get(slot).and_then(Option::as_ref).cloned().ok_or("The slot is empty")?;
        let skill = save.skill.min(3);
        let world = self.make_world(save.map, skill, Some(save.state)).ok_or("Save does not match this floor")?;
        let (x, z) = save.at.tile();
        if !save.yaw.is_finite() || world.tile_index(x, z).is_none() {
            return Err("Invalid saved position".into());
        }
        self.enter_world(world);
        self.skill = skill;
        (self.at, self.yaw) = (save.at, save.yaw);
        Ok(())
    }

    pub fn finish_run(&mut self) -> Change {
        self.front.pending_score = self.world.take().and_then(|world| self.profile.qualifies(world.player.score)
            .then_some(Score { name: String::new(), points: world.player.score, floor: world.map.number + 1 }));
        self.line = frontend::NEW_GAME;
        self.front.scores_from_menu = false;
        if self.front.pending_score.is_some() { Change::Stage(Stage::ScoreEntry) } else { Change::Stage(Stage::Scores) }
    }

    /// The page of the weapon in the player's hand right now.
    pub fn weapon_page(&self) -> Option<usize> {
        let weapon = self.world.as_ref()?.weapon_ref();
        let frame = self.shot.and_then(|tics| weapon.fire_frames.get((tics / f64::from(WEAPON_TICS)) as usize));
        frame.map(|frame| frame.page).or(weapon.idle_page)
    }
}

/// What the game asks its host to do after a simulation step.
#[derive(Default)]
pub enum Change {
    #[default]
    Stay,
    Stage(Stage),
    Quit,
}

pub fn boot(game: &mut Game) -> Stage {
    if let Some(map) = game.start {
        game.begin(map, None);
        Stage::Playing
    } else {
        Stage::SignOn
    }
}

#[derive(Default)]
pub struct Input {
    pub shooting: bool,
    pub strafing: bool,
    pub accept: bool,
    pub mouse_x: f64,
    pub mouse_y: f64,
}

pub fn advance(game: &mut Game, stage: Stage, keys: &ButtonInput<KeyCode>, input: Input, seconds: f64) -> Change {
    game.front.tick(stage, seconds);
    let accept = || input.accept || frontend::accept(keys);
    match stage {
        Stage::Playing => play(game, keys, input, seconds),
        Stage::Dead => dead(game),
        Stage::Tally => tally(game, accept()),
        Stage::Victory if accept() => game.finish_run(),
        Stage::Victory => Change::Stay,
        _ => frontend::advance(game, stage, keys, accept()),
    }
}

#[cfg(feature = "pc")]
pub fn plugin(app: &mut App) {
    app.init_state::<Stage>()
        .add_systems(Startup, |mut game: ResMut<Game>, mut next: ResMut<NextState<Stage>>| next.set(boot(&mut game)))
        .add_systems(Update, update.in_set(Course));
    #[cfg(not(target_arch = "wasm32"))]
    app.add_systems(OnEnter(Stage::Playing), hold_mouse(true)).add_systems(OnExit(Stage::Playing), hold_mouse(false));
}

#[cfg(feature = "pc")]
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct Course;

#[cfg(feature = "pc")]
fn update(
    time: Res<Time>,
    stage: Res<State<Stage>>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    mouse: Res<AccumulatedMouseMotion>,
    mut game: ResMut<Game>,
    mut next: ResMut<NextState<Stage>>,
    mut exit: MessageWriter<AppExit>,
) {
    let input = Input {
        shooting: buttons.pressed(MouseButton::Left),
        strafing: buttons.pressed(MouseButton::Right),
        accept: buttons.just_pressed(MouseButton::Left),
        mouse_x: f64::from(mouse.delta.x),
        mouse_y: f64::from(mouse.delta.y),
    };
    match advance(&mut game, *stage.get(), &keys, input, time.delta_secs_f64()) {
        Change::Stay => {}
        Change::Stage(stage) => next.set(stage),
        Change::Quit => { exit.write(AppExit::Success); }
    }
}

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

fn play(game: &mut Game, keys: &ButtonInput<KeyCode>, input: Input, seconds: f64) -> Change {
    if keys.just_pressed(KeyCode::Escape) {
        game.line = frontend::RESUME;
        return Change::Stage(Stage::Menu);
    }
    if let Some(change) = frontend::shortcut(game, keys) {
        return change;
    }
    let Some(world) = &mut game.world else { return Change::Stay };
    let delta = seconds.min(LONGEST_STEP);

    let axis = |plus: &[KeyCode], minus: &[KeyCode]| {
        let held = |codes: &[KeyCode]| f64::from(u8::from(codes.iter().any(|code| keys.pressed(*code))));
        held(plus) - held(minus)
    };
    let ahead = axis(&[KeyCode::ArrowUp, KeyCode::KeyW], &[KeyCode::ArrowDown, KeyCode::KeyS]);
    let sideways = axis(&[KeyCode::KeyD], &[KeyCode::KeyA]);
    let arrows = axis(&[KeyCode::ArrowRight], &[KeyCode::ArrowLeft]);
    let strafes = keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight]);
    let (turn, sideways) = if strafes { (0.0, (sideways + arrows).clamp(-1.0, 1.0)) } else { (arrows, sideways) };
    let running = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let turn_rate = if running { TURN * 1.5 } else { TURN };
    let sensitivity = f64::from(game.profile.mouse) / 4.0;
    let mouse_turn = if input.strafing { 0.0 } else { input.mouse_x * MOUSE * sensitivity };
    game.yaw -= turn * turn_rate * delta + mouse_turn;
    if !(0.0..std::f64::consts::TAU).contains(&game.yaw) {
        game.yaw = game.yaw.rem_euclid(std::f64::consts::TAU);
    }

    #[cfg(feature = "pc")]
    let forward = Point::new(-game.yaw.sin(), -game.yaw.cos());
    #[cfg(not(feature = "pc"))]
    let forward = wolf_core::retro::heading(game.yaw);
    let right = Point::new(-forward.z, forward.x);
    let speed = if running { RUN } else { WALK };
    if ahead != 0.0 || sideways != 0.0 {
        let way = Point::default().along(forward, ahead).along(right, sideways);
        let diagonal = if ahead != 0.0 && sideways != 0.0 { std::f64::consts::FRAC_1_SQRT_2 } else { 1.0 };
        let step = speed * delta * diagonal;
        world.move_player(&mut game.at, way.x * step, way.z * step);
    }

    let walking_with_keys = keys.any_pressed([KeyCode::ArrowUp, KeyCode::KeyW, KeyCode::ArrowDown, KeyCode::KeyS]);
    let mouse_y = if walking_with_keys { 0.0 } else { input.mouse_y };
    if input.mouse_x != 0.0 && input.strafing || mouse_y != 0.0 {
        let scale = 0.01 * sensitivity;
        let slide = if input.strafing { (input.mouse_x * scale).clamp(-0.5, 0.5) } else { 0.0 };
        let walk = (-mouse_y * scale).clamp(-0.5, 0.5);
        let move_by = Point::default().along(forward, walk).along(right, slide);
        world.move_player(&mut game.at, move_by.x, move_by.z);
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
    let held = keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]) || input.shooting;
    let weapon = world.weapon_ref();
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

    #[cfg(target_arch = "m68k")]
    if let Some(timing) = &mut game.sim_timing {
        for (total, sample) in timing.iter_mut().zip(world.measure_update(delta, game.at, crate::native::display_clock)) {
            *total += u64::from(sample);
        }
    } else {
        world.update(delta, game.at);
    }
    #[cfg(not(target_arch = "m68k"))]
    world.update(delta, game.at);
    game.pain = (game.pain - delta * 3.0).max(0.0);
    game.bonus_flash = (game.bonus_flash - delta * 3.5).max(0.0);
    if let Some((_, left)) = &mut game.message {
        *left -= delta;
        if *left <= 0.0 {
            game.message = None;
        }
    }
    let mut change = Change::Stay;
    let mut events = std::mem::take(&mut world.events);
    for event in events.drain(..) {
        match &event {
            Event::Message(text) => game.message = Some((text.clone(), MESSAGE_SECONDS)),
            Event::PlayerHurt(damage) => game.pain = (f64::from(*damage) / 12.0).clamp(0.35, 1.0),
            Event::PlayerDied => {
                change = Change::Stage(Stage::Dead);
            }
            Event::LevelComplete(onward) => {
                game.tally = Some(Tally::new(world, &game.data.extension, *onward));
                change = Change::Stage(Stage::Tally);
            }
            Event::PlayerPickedUp => game.bonus_flash = 0.9,
            // Only Noah's Ark asks questions, and it needs a definition file that this program does not come with.
            Event::Quiz => world.quiz = None,
            Event::Sound { .. } => {}
        }
        if matches!(event, Event::Sound { .. }) {
            game.heard.push(event);
        }
    }
    world.events = events;
    change
}

fn dead(game: &mut Game) -> Change {
    if game.front.elapsed < DEATH_SECONDS {
        return Change::Stay;
    }
    let again = game.world.as_ref().filter(|world| world.can_continue()).map(|world| (world.map.number, world.restart()));
    if let Some((map, carried)) = again {
        game.begin(map, Some(carried));
        Change::Stage(Stage::Ready)
    } else {
        game.finish_run()
    }
}

pub struct Tally {
    pub stats: LevelStats,
    pub time: u32,
    pub par: Option<u32>,
    pub bonus: i32,
    pub onward: Option<usize>,
    pub complete: bool,
    sound_tick: u32,
}

impl Tally {
    fn new(world: &World, extension: &str, onward: Option<usize>) -> Self {
        // Recorded par times in A. Williamson's FAQ, section 2.15, in half-minute units.
        const PAR: [[u32; 8]; 6] = [
            [3, 4, 4, 7, 6, 6, 5, 5], [3, 7, 6, 4, 8, 12, 2, 6],
            [3, 3, 5, 5, 7, 5, 4, 12], [4, 4, 3, 2, 9, 7, 4, 9],
            [5, 3, 5, 5, 8, 6, 9, 7], [13, 8, 9, 12, 10, 11, 11, 17],
        ];
        let stats = world.stats();
        let time = world.seconds.max(0.0) as u32;
        let floor = world.map.number % 10;
        let configured = world.definition.as_ref().and_then(|definition| definition.maps.get(&world.map.number)?.par_seconds);
        let par = configured.map(|seconds| seconds as u32).or_else(|| {
            matches!(extension, "WL1" | "WL6").then(|| PAR.get(world.map.number / 10)?.get(floor).map(|p| p * 30)).flatten()
        });
        let mut tally = Self { stats, time, par, onward, bonus: 0, complete: false, sound_tick: 0 };
        tally.bonus = if matches!(extension, "WL1" | "WL6") && floor == 9 { 15_000 } else {
            let time_bonus = par.unwrap_or(0).saturating_sub(time).min((i32::MAX as u32 - 30_000) / 500) as i32 * 500;
            let perfect = tally.ratios().into_iter().filter(|&value| value == 100).count() as i32;
            time_bonus + perfect * 10_000
        };
        tally
    }

    pub fn ratios(&self) -> [usize; 3] {
        let s = &self.stats;
        [(s.kills, s.total_kills), (s.secrets, s.total_secrets), (s.treasure, s.total_treasure)]
            .map(|(got, total)| (100 * got).checked_div(total).unwrap_or(0))
    }

    pub fn shown(&self, elapsed: f64) -> ([usize; 3], i32) {
        if self.complete {
            return (self.ratios(), self.bonus);
        }
        let ratios = std::array::from_fn(|i| self.ratios()[i].min(((elapsed - i as f64) * 112.0).max(0.0) as usize));
        let bonus = (self.bonus as f64 * ((elapsed - 2.9) * 1.5).clamp(0.0, 1.0)) as i32;
        (ratios, bonus)
    }
}

fn tally(game: &mut Game, accept: bool) -> Change {
    let Some(tally) = &mut game.tally else { return Change::Stay };
    let elapsed = game.front.elapsed;
    if !tally.complete {
        if accept || elapsed >= 3.6 {
            tally.complete = true;
            let extra = game.world.as_mut().is_some_and(|world| world.player.add_score(tally.bonus));
            frontend::sound(game, if extra { "BONUS1UPSND" } else { "BONUS2SND" });
        } else {
            let tick = (elapsed * 10.0) as u32;
            if tick > tally.sound_tick {
                tally.sound_tick = tick;
                frontend::sound(game, "MOVEGUN2SND");
            }
        }
        return Change::Stay;
    }
    if !accept {
        return Change::Stay;
    }
    let onward = tally.onward.filter(|map| *map < game.data.maps.len());
    if let (Some(map), Some(world)) = (onward, &game.world) {
        let carried = world.transition();
        game.begin(map, Some(carried));
        Change::Stage(Stage::Ready)
    } else {
        Change::Stage(Stage::Victory)
    }
}
