//! A run that plays by itself, to test the program: the same steps give the same pictures.
//!
//! `--script FILE` (or the steps themselves), one step a line or parted by `;`. Every picture then counts as 1/35 second.
//!
//! | | |
//! |---|---|
//! | `wait 20` | so many pictures |
//! | `real 3` | so many seconds by the clock, for a graphics card that is still preparing its programs |
//! | `hold KeyW 10` | keep a key down for so many pictures; several with `+` |
//! | `map 3` | begin that floor |
//! | `at 29.5 57.5 90` | stand there and look so many degrees to the left of north |
//! | `near enemy 3` | stand up to two tiles (or a third number) from it and look at it; also `boss` (who can take most), `item`, `door`, `secret`, `lift` |
//! | `give` | all weapons, keys and ammunition |
//! | `god` | nobody can hurt the player from here on |
//! | `characters voxels` | draw the characters so: `sprites`, `3d` or `voxels` (with models of them, see `--figures`) |
//! | `shot name.png` | keep the picture (PC only) |
//! | `state` | say where the game stands |
//! | `expect map=1 kills=2/` | end with an error unless `state` says all of this |
//! | `quit` | |
//!
//! With `--vr-fake` there is also a headset to move. Places are in metres of its room (x right, y up from the floor, -z ahead),
//! angles in degrees: to the left, then up, then tilted.
//!
//! | | |
//! |---|---|
//! | `head 0 1.6 -0.5 90 -20` | the head is there, turned so; `head off` loses it |
//! | `hand right 0.2 1.3 -0.3 90` | a controller likewise (`left` or `right`); `hand right off` |
//! | `stick left 0 1` | push a thumb stick so far to the right and forward; it stays there |
//! | `pad right trigger+a 10` | keep buttons down (`trigger`, `grip`, `a`, `b`, `menu`) for so many pictures |
#[cfg(feature = "pc")]
use bevy::{input::InputSystems, prelude::*, time::TimeUpdateStrategy};
#[cfg(not(feature = "pc"))]
use bevy_input::{ButtonInput, keyboard::KeyCode};
use std::collections::VecDeque;
use std::time::Duration;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
#[cfg(target_arch = "wasm32")]
use bevy::platform::time::Instant;
use wolf_core::world::{Key, Point, World};

use crate::game::{Game, Stage};

#[cfg_attr(feature = "pc", derive(Resource))]
#[derive(Default)]
pub struct Script {
    steps: VecDeque<String>,
    wait: u32,
    until: Option<Instant>,
    held: Vec<KeyCode>,
    god: bool,
    /// What the fake headset has still to hear.
    #[cfg(all(feature = "vr", not(target_arch = "wasm32")))]
    pub headset: Vec<String>,
    /// A button of the fake headset is down.
    #[cfg(all(feature = "vr", not(target_arch = "wasm32")))]
    pressing: bool,
}

impl Script {
    pub fn new(text: &str) -> Self {
        let steps = text.lines().flat_map(|line| line.split('#').next().unwrap_or_default().split(';')).map(|step| step.trim().to_owned()).filter(|step| !step.is_empty()).collect();
        Self { steps, ..Self::default() }
    }
}

pub const STEP: Duration = Duration::from_micros(1_000_000 / 35);

#[cfg(feature = "pc")]
pub fn install(app: &mut App, text: &str) {
    app.insert_resource(Script::new(text))
        .insert_resource(TimeUpdateStrategy::ManualDuration(STEP))
        .add_systems(PreUpdate, step.after(InputSystems).in_set(Stepped));
}

/// The script's turn in a picture.
#[cfg(feature = "pc")]
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct Stepped;

fn key(name: &str) -> Option<KeyCode> {
    use KeyCode::*;
    let all = [ArrowUp, ArrowDown, ArrowLeft, ArrowRight, KeyW, KeyA, KeyS, KeyD, KeyE, KeyY, KeyN, KeyB, KeyJ,
        Space, Enter, Escape, Backspace, ControlLeft, ShiftLeft, AltLeft, Digit1, Digit2, Digit3, Digit4, F1, F2, F3, F4, F5, F6, F7, F10];
    all.into_iter().find(|code| format!("{code:?}") == name)
}

pub enum Action {
    Wait,
    Play,
    #[cfg(feature = "pc")]
    Shot(String),
    Exit,
    Error,
}

#[cfg(feature = "pc")]
fn step(
    mut commands: Commands,
    mut script: ResMut<Script>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut game: ResMut<Game>,
    stage: Res<State<Stage>>,
    mut next: ResMut<NextState<Stage>>,
    mut exit: MessageWriter<AppExit>,
    #[cfg(all(feature = "vr", not(target_arch = "wasm32")))] fake: Option<Res<crate::vr::fake::Scripted>>,
) {
    match advance(&mut script, &mut game, &mut keys, *stage.get()) {
        Action::Wait => {}
        Action::Play => next.set(Stage::Playing),
        Action::Shot(path) => {
            use bevy::render::view::screenshot::{Screenshot, save_to_disk};
            commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
        }
        Action::Exit => { exit.write(AppExit::Success); }
        Action::Error => { exit.write(AppExit::error()); }
    }
    #[cfg(all(feature = "vr", not(target_arch = "wasm32")))]
    if fake.is_none() && !script.headset.is_empty() {
        eprintln!("script: head, hand, stick and pad need --vr-fake");
        exit.write(AppExit::error());
    }
}

pub fn advance(script: &mut Script, game: &mut Game, keys: &mut ButtonInput<KeyCode>, stage: Stage) -> Action {
    if script.god && let Some(world) = &mut game.world {
        world.invulnerable = true;
    }
    if script.until.is_some_and(|until| Instant::now() < until) {
        return Action::Wait;
    }
    if script.wait > 0 {
        script.wait -= 1;
        return Action::Wait;
    }
    for code in script.held.drain(..) {
        keys.release(code);
    }
    #[cfg(all(feature = "vr", not(target_arch = "wasm32")))]
    if std::mem::take(&mut script.pressing) {
        // A picture with nothing down, so that the next press is a new one.
        script.headset.push("release".into());
        return Action::Wait;
    }
    while let Some(line) = script.steps.pop_front() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let number = |index: usize| words.get(index).and_then(|word| word.parse::<f64>().ok());
        match words[0] {
            "wait" => {
                script.wait = number(1).unwrap_or(1.0) as u32;
                return Action::Wait;
            }
            "real" => {
                script.until = Some(Instant::now() + Duration::from_secs_f64(number(1).unwrap_or(1.0)));
                return Action::Wait;
            }
            "near" => {
                let found = game.world.as_ref().and_then(|world| near(world, words.get(1).copied().unwrap_or_default(), number(2).unwrap_or(0.0) as usize, number(3).unwrap_or(2.0) as i32));
                let Some((at, yaw)) = found else {
                    eprintln!("script: no place for: {line}");
                    return Action::Error;
                };
                (game.at, game.yaw) = (at, yaw);
                game.put();
            }
            "hold" => {
                script.held = words.get(1).into_iter().flat_map(|names| names.split('+')).filter_map(key).collect();
                script.held.iter().for_each(|code| keys.press(*code));
                script.wait = number(2).unwrap_or(1.0) as u32;
                return Action::Wait;
            }
            "map" => {
                game.begin(number(1).unwrap_or(0.0) as usize, None);
                script.wait = 1;
                return Action::Play;
            }
            "at" => {
                if let (Some(x), Some(z)) = (number(1), number(2)) {
                    game.at = Point::new(x, z);
                }
                game.yaw = number(3).map_or(game.yaw, f64::to_radians);
                game.put();
            }
            "give" => {
                if let Some(world) = &mut game.world {
                    world.player.weapons.extend(0..4);
                    world.player.keys.extend([Key::Gold, Key::Silver]);
                    world.player.add_ammo("", 99);
                }
            }
            "god" => script.god = true,
            #[cfg(all(feature = "figures", not(target_arch = "wasm32")))]
            "characters" => {
                let Some(style) = words.get(1).and_then(|name| crate::profile::Characters::named(name)) else {
                    eprintln!("script: characters sprites, 3d or voxels, not: {line}");
                    return Action::Error;
                };
                game.characters = style;
                // The picture that follows is to show them so.
                script.wait = 1;
                return Action::Wait;
            }
            "shot" => {
                // Bevy saves its screenshot on the side. Hold this scene until it does.
                script.wait = 3;
                #[cfg(feature = "pc")]
                return Action::Shot(words.get(1).copied().unwrap_or("shot.png").to_owned());
                #[cfg(not(feature = "pc"))]
                return Action::Wait;
            }
            "state" => println!("state: {}", state(game, stage)),
            "expect" => {
                let state = state(game, stage);
                if let Some(missing) = words[1..].iter().find(|word| !state.contains(*word)) {
                    eprintln!("script: expected {missing}, but: {state}");
                    return Action::Error;
                }
                println!("as expected: {}", words[1..].join(" "));
            }
            "quit" => return Action::Exit,
            #[cfg(all(feature = "vr", not(target_arch = "wasm32")))]
            "head" | "hand" | "stick" => script.headset.push(line),
            #[cfg(all(feature = "vr", not(target_arch = "wasm32")))]
            "pad" => {
                script.wait = number(3).unwrap_or(1.0) as u32;
                script.pressing = true;
                script.headset.push(line);
                return Action::Wait;
            }
            other => {
                eprintln!("script: unknown step {other}");
                return Action::Error;
            }
        }
    }
    Action::Wait
}

fn state(game: &Game, stage: Stage) -> String {
    let world = game.world.as_ref().map(|world| {
        let (player, stats) = (&world.player, world.stats());
        let open = world.doors.iter().filter(|door| door.openness > 0.5).count();
        format!(
            "map={} health={} ammo={} score={} lives={} weapon={} kills={}/{} secrets={}/{} alerted={} open={open} items={}",
            world.map.number, player.health, world.current_ammo(), player.score, player.lives, player.weapon, stats.kills, stats.total_kills, stats.secrets, stats.total_secrets,
            world.enemies.iter().filter(|enemy| enemy.alive && enemy.alerted).count(), world.items.iter().filter(|item| !item.collected).count(),
        )
    });
    // In a headset, when the head is turned away from where the room is.
    #[cfg(all(feature = "vr", not(target_arch = "wasm32")))]
    let look = if game.gaze == 0.0 { String::new() } else { format!(" look={:.0}", game.look().to_degrees()) };
    #[cfg(not(all(feature = "vr", not(target_arch = "wasm32"))))]
    let look = "";
    // Only where there are models: the style chosen, and how many characters stand as figures.
    let figures = if game.models { format!(" characters={:?} figures={}", game.characters, game.figures) } else { String::new() };
    format!("{stage:?} at={:.2},{:.2} yaw={:.0} {}{look}{figures}", game.at.x, game.at.z, game.yaw.to_degrees(), world.unwrap_or_default())
}

/// A free place in line with something, and the way to look from there.
fn near(world: &World, kind: &str, index: usize, far: i32) -> Option<(Point, f64)> {
    let middle = |tile: (i32, i32)| Point::new(f64::from(tile.0) + 0.5, f64::from(tile.1) + 0.5);
    let wall = |tile: (i32, i32)| world.tile_index(tile.0, tile.1).is_none_or(|at| world.is_wall_tile(world.map.walls[at]));
    let free = |tile| !wall(tile) && !world.doors.iter().any(|door| door.tile == tile) && !world.fixtures.iter().any(|fixture| fixture.position.tile() == tile);
    let target = match kind {
        "enemy" => world.enemies.get(index)?.position,
        // Whoever alive can take most.
        "boss" => world.enemies.iter().filter(|enemy| enemy.alive).max_by_key(|enemy| enemy.health)?.position,
        "item" => world.items.get(index)?.position,
        "door" => world.doors.get(index)?.center(),
        "secret" => world.pushwalls.get(index)?.position,
        // The switch is on the east and west sides of its wall.
        "lift" => {
            let places = world.map.walls.iter().enumerate().filter(|(_, tile)| **tile == 21).map(|(at, _)| ((at % world.map.width) as i32, (at / world.map.width) as i32));
            middle(places.filter(|(x, z)| free((x - 1, *z)) || free((x + 1, *z))).nth(index)?)
        }
        _ => return None,
    };
    let tile = target.tile();
    let ways = [(0, 1), (0, -1), (1, 0), (-1, 0)];
    let steps = |(x, z): (i32, i32)| (1..=far).take_while(|step| free((tile.0 + x * step, tile.1 + z * step))).count() as i32;
    let way = ways.into_iter().max_by_key(|way| steps(*way)).filter(|way| steps(*way) > 0)?;
    let at = middle((tile.0 + way.0 * steps(way), tile.1 + way.1 * steps(way)));
    let look = at.towards(target);
    Some((at, (-look.x).atan2(-look.z).rem_euclid(std::f64::consts::TAU)))
}
