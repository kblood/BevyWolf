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
//! | `shot name.png` | keep the picture (PC only) |
//! | `state` | say where the game stands |
//! | `expect map=1 kills=2/` | end with an error unless `state` says all of this |
//! | `quit` | |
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
        .add_systems(PreUpdate, step.after(InputSystems));
}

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
            }
            "give" => {
                if let Some(world) = &mut game.world {
                    world.player.weapons.extend(0..4);
                    world.player.keys.extend([Key::Gold, Key::Silver]);
                    world.player.add_ammo("", 99);
                }
            }
            "god" => script.god = true,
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
    format!("{stage:?} at={:.2},{:.2} yaw={:.0} {}", game.at.x, game.at.z, game.yaw.to_degrees(), world.unwrap_or_default())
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
