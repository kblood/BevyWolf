//! What is written on the canvas: status bar, messages, menu and the pages between the floors, from the game's own pictures and fonts.
use bevy::prelude::*;
use wolf_core::world::Key;

use crate::game::{Course, Game, LINES, Line, Stage};
use crate::overlay::{CLEAR, Canvas, HEIGHT, VIEW, WIDTH};

const RED: u8 = 41;
const DARK_RED: u8 = 45;
const GREY: u8 = 23;
const WHITE: u8 = 15;
const YELLOW: u8 = 14;
const SKILLS: [&str; 4] = ["Easiest", "Easy", "Medium", "Hard"];

pub fn plugin(app: &mut App) {
    app.add_systems(Update, paint.after(Course));
}

/// Everything the canvas shows. It is painted anew when any of it changes.
#[derive(PartialEq, Clone)]
struct Shown {
    stage: Stage,
    /// Floor, score, lives, health, ammunition, weapon, keys.
    bar: Option<([i32; 6], [bool; 2])>,
    face: usize,
    message: Option<String>,
    menu: (usize, usize, u8, bool),
}

fn paint(time: Res<Time>, game: Res<Game>, stage: Res<State<Stage>>, mut canvas: ResMut<Canvas>, mut last: Local<Option<Shown>>) {
    let stage = *stage.get();
    let graphics = &game.data.graphics;
    let bar = game.world.as_ref().map(|world| {
        let player = &world.player;
        let floor = game.rules.as_ref().and_then(|rules| rules.maps.get(&world.map.number)?.level).unwrap_or(world.map.number % 10 + 1);
        let numbers = [floor as i32, player.score, player.lives, player.health, world.current_ammo(), i32::from(player.weapon)];
        (numbers, [Key::Gold, Key::Silver].map(|key| player.keys.contains(&key)))
    });
    // He looks around, a second or so at a time.
    let glance = [0, 0, 1, 0, 2, 0, 0, 2, 1][(time.elapsed_secs() / 0.9) as usize % 9];
    let face = bar.as_ref().map_or(0, |(numbers, _)| if numbers[3] <= 0 { 21 } else { ((100 - numbers[3]) as usize / 16).min(6) * 3 + glance });
    let shown = Shown { stage, bar, face, message: game.message.as_ref().map(|(text, _)| text.clone()), menu: (game.line, game.episode, game.skill, game.world.is_some()) };
    if last.as_ref() == Some(&shown) {
        return;
    }
    let hud = graphics.hud.as_ref();
    let (small, big) = (graphics.fonts.first(), graphics.fonts.last());
    let canvas = &mut *canvas;
    let whole = matches!(stage, Stage::Title | Stage::Menu | Stage::Tally | Stage::Victory);
    canvas.dots.fill(if whole { DARK_RED } else { CLEAR });
    match stage {
        Stage::Title => {
            if let Some(title) = hud.and_then(|hud| graphics.picture(hud.title?)) {
                canvas.picture((0, 0), title);
            } else if let Some(font) = big {
                canvas.centred(90, "Press Enter", font, WHITE);
            }
        }
        Stage::Menu => {
            if let Some(font) = big {
                canvas.fill((0, 24), (WIDTH, 24), 0);
                canvas.centred(29, "BevyWolf", font, YELLOW);
                for (index, line) in LINES.into_iter().enumerate() {
                    let text = match line {
                        Line::Continue => "Back to the game".to_owned(),
                        Line::New => "New game".to_owned(),
                        Line::Episode => format!("Episode  {}", game.episode + 1),
                        Line::Skill => format!("Skill  {}", SKILLS[usize::from(game.skill)]),
                        Line::Quit => "Quit".to_owned(),
                    };
                    let colour = if index == game.line { WHITE } else if line == Line::Continue && game.world.is_none() { RED } else { GREY };
                    canvas.text((96, 66 + index * 18), &text, font, colour);
                    if index == game.line {
                        canvas.text((78, 66 + index * 18), ">", font, WHITE);
                    }
                }
            }
            if let Some(font) = small {
                canvas.centred(180, "Arrows choose and change, Enter accepts", font, GREY);
            }
        }
        Stage::Tally => {
            if let (Some(font), Some((stats, _))) = (big, &game.tally) {
                canvas.fill((0, 24), (WIDTH, 24), 0);
                canvas.centred(29, "Floor completed", font, YELLOW);
                let rows = [("Kills", stats.kills, stats.total_kills), ("Secrets", stats.secrets, stats.total_secrets), ("Treasure", stats.treasure, stats.total_treasure)];
                for (index, (name, got, all)) in rows.into_iter().enumerate() {
                    canvas.text((80, 72 + index * 20), name, font, GREY);
                    let share = format!("{}%", (got * 100).checked_div(all).unwrap_or(100));
                    canvas.text((240 - font.measure(&share), 72 + index * 20), &share, font, WHITE);
                }
                canvas.centred(160, "Press Enter", font, GREY);
            }
        }
        Stage::Victory => {
            if let Some(font) = big {
                canvas.centred(80, "You have won this episode!", font, YELLOW);
                canvas.centred(120, "Press Enter", font, GREY);
            }
        }
        Stage::Playing | Stage::Dead => {}
    }
    if let (false, Some(hud), Some((numbers, keys))) = (whole, hud, &shown.bar) {
        let mut put = |x: usize, y: usize, picture: usize| {
            if let Some(picture) = graphics.picture(picture) {
                canvas.picture((x, VIEW + y), picture);
            }
        };
        put(0, 0, hud.status_bar);
        for (number, right) in numbers.iter().zip([32, 96, 120, 192, 232]) {
            for (place, digit) in number.max(&0).to_string().bytes().rev().enumerate() {
                put(right - 8 * (place + 1), 16, hud.digits + 1 + usize::from(digit - b'0'));
            }
        }
        put(136, 4, hud.faces + face);
        put(240, 4, hud.keys + usize::from(keys[0]));
        put(240, 20, hud.keys + if keys[1] { 2 } else { 0 });
        put(256, 8, hud.weapons + numbers[5].clamp(0, 3) as usize);
    } else if !whole {
        canvas.fill((0, VIEW), (WIDTH, HEIGHT - VIEW), RED);
    }
    if let (false, Some(font), Some(text)) = (whole, small, &shown.message) {
        canvas.text((5, 5), text, font, 0);
        canvas.text((4, 4), text, font, WHITE);
    }
    *last = Some(shown);
}
