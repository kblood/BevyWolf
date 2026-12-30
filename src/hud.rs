//! What is written on the canvas: status bar, messages, menu and the pages between the floors, from the game's own pictures and fonts.
#[cfg(feature = "pc")]
use bevy::prelude::*;
use wolf_core::world::Key;

#[cfg(feature = "pc")]
use crate::game::Course;
use crate::game::{Game, Stage};
use crate::overlay::{CLEAR, Canvas, HEIGHT, VIEW, WIDTH};

mod screens;

const RED: u8 = 41;
const WHITE: u8 = 15;

#[cfg(feature = "pc")]
pub fn plugin(app: &mut App) {
    app.add_systems(Update, paint.after(Course));
}

#[cfg(feature = "pc")]
fn paint(time: Res<Time>, game: Res<Game>, stage: Res<State<Stage>>, mut canvas: ResMut<Canvas>, mut hud: Local<Hud>) {
    hud.draw(&game, *stage.get(), time.elapsed_secs_f64(), &mut canvas);
}

type Bar = ([i32; 6], [bool; 2]);

fn bar_of(game: &Game) -> Option<Bar> {
    let world = game.world.as_ref()?;
    let player = &world.player;
    let floor = game.rules.as_ref().and_then(|rules| rules.maps.get(&world.map.number)?.level).unwrap_or(world.map.number % 10 + 1);
    let numbers = [floor as i32, player.score, player.lives, player.health, world.current_ammo(), i32::from(player.weapon)];
    Some((numbers, [Key::Gold, Key::Silver].map(|key| player.keys.contains(&key))))
}

fn face_of(bar: Option<Bar>, glance: usize) -> usize {
    bar.map_or(0, |(numbers, _)| if numbers[3] <= 0 { 21 } else { ((100 - numbers[3]).max(0) as usize / 16).min(6) * 3 + glance })
}

/// The whole status bar, for the pages that keep it below them.
fn status_bar(game: &Game, canvas: &mut Canvas) {
    let bar = bar_of(game);
    paint_bar(game, canvas, None, bar, face_of(bar, 0));
}

/// Draw what differs from `old`; everything when there is none.
fn paint_bar(game: &Game, canvas: &mut Canvas, old: Option<(Bar, usize)>, bar: Option<Bar>, face: usize) {
    let graphics = &game.data.graphics;
    let (Some(hud), Some(background), Some((numbers, keys))) = (
        &graphics.hud,
        graphics.hud.as_ref().and_then(|hud| graphics.picture(hud.status_bar)),
        bar,
    ) else {
        canvas.fill((0, VIEW), (WIDTH, HEIGHT - VIEW), RED);
        return;
    };
    if old.is_none() {
        canvas.fill((0, VIEW), (WIDTH, HEIGHT - VIEW), RED);
        canvas.picture((0, VIEW), background);
    }
    let last = old.map(|(bar, _)| bar);
    let mut patch = |x: usize, y: usize, width: usize, height: usize, picture: Option<usize>| {
        canvas.picture_region((x, VIEW + y), background, (x, y), (width, height));
        if let Some(picture) = picture.and_then(|picture| graphics.picture(picture)) {
            canvas.picture((x, VIEW + y), picture);
        }
    };
    for (i, (right, places)) in [(32, 3), (96, 7), (120, 2), (192, 3), (232, 3)].into_iter().enumerate() {
        if last.is_none_or(|(last, _)| last[i] != numbers[i]) {
            // Restore all digit positions so that shorter values erase older digits.
            let mut number = numbers[i].max(0) as usize;
            for place in 1..=places {
                let picture = if place == 1 || number != 0 { Some(hud.digits + 1 + number % 10) } else { None };
                patch(right - 8 * place, 16, 8, 16, picture);
                number /= 10;
            }
        }
    }
    if old.is_none_or(|(_, last)| last != face) {
        patch(136, 4, 24, 32, Some(hud.faces + face));
    }
    for i in 0..2 {
        if last.is_none_or(|(_, last)| last[i] != keys[i]) {
            patch(240, 4 + 16 * i, 16, 16, Some(hud.keys + if keys[i] { i + 1 } else { 0 }));
        }
    }
    if last.is_none_or(|(last, _)| last[5] != numbers[5]) {
        patch(256, 8, 48, 24, Some(hud.weapons + numbers[5].clamp(0, 3) as usize));
    }
}

#[derive(Default)]
pub struct Hud {
    stage: Option<Stage>,
    stamp: [usize; 8],
    notice: Option<String>,
    top: (usize, usize),
    bar: Option<Bar>,
    face: usize,
    message: Option<String>,
    #[cfg(not(feature = "pc"))]
    pub message_bounds: (usize, usize),
}

impl Hud {
    /// Returns whether any pixels on the canvas changed.
    pub fn draw(&mut self, game: &Game, stage: Stage, seconds: f64, canvas: &mut Canvas) -> bool {
        let entered = self.stage != Some(stage);
        let was_scene = self.stage.is_some_and(Stage::scene);
        self.stage = Some(stage);
        if !stage.scene() {
            let time = game.front.elapsed;
            let blink = (time * 4.0) as usize % 2;
            let profile = &game.profile;
            let custom = match stage {
                Stage::Ready => (time * 24.0) as usize,
                Stage::Tally => game.tally.as_ref().map_or(0, |tally| {
                    let (r, _) = tally.shown(time);
                    r[0] + r[1] * 101 + r[2] * 10_201 + 1_100_000 * (time * 2.0) as usize % 2 + 2_200_000 * usize::from(tally.complete)
                }),
                Stage::ScoreEntry => game.front.pending_score.as_ref().map_or(0, |score| score.name.len()),
                Stage::Menu | Stage::Episode | Stage::Skill | Stage::Load | Stage::Save => blink,
                Stage::Sound => blink + 2 * usize::from(profile.effects) + 4 * usize::from(profile.music) + 8 * usize::from(profile.digitized),
                Stage::Controls => usize::from(profile.mouse),
                Stage::View => game.front.view_preview * 4 + game.front.view_characters as usize,
                Stage::Confirm => game.front.taunt,
                _ => 0,
            };
            let bonus = if stage == Stage::Tally { game.tally.as_ref().map_or(0, |tally| tally.shown(time).1 as usize) } else { 0 };
            let stamp = [
                game.line, game.episode, game.front.selection, custom, usize::from(game.world.is_some()),
                game.front.slot, game.front.confirm as usize, bonus,
            ];
            let changed = entered || stamp != self.stamp || self.notice != game.front.notice;
            if changed {
                self.stamp = stamp;
                self.notice.clone_from(&game.front.notice);
                screens::draw(game, stage, canvas);
            }
            return changed;
        }

        let graphics = &game.data.graphics;
        let bar = bar_of(game);
        let glance = if game.pain > 0.25 { 2 } else if game.bonus_flash > 0.3 { 0 }
            else { [0, 0, 1, 0, 2, 0, 0, 2, 1][(seconds / 0.9) as usize % 9] };
        let face = face_of(bar, glance);
        let changed = !was_scene || self.bar != bar || self.face != face;
        if changed {
            let old = if was_scene { self.bar.map(|bar| (bar, self.face)) } else { None };
            paint_bar(game, canvas, old, bar, face);
            (self.bar, self.face) = (bar, face);
        }

        let message = game.message.as_ref().map(|(text, _)| text.as_str());
        // In a headset the dead see their whole view darken instead, and a smaller view is no use there.
        let worn = game.in_headset();
        let fizzle = if stage == Stage::Dead && !worn { (game.front.elapsed * 24.0).min(20.0) as usize } else { 0 };
        let width = if worn { WIDTH } else { game.profile.width };
        let top = (width, fizzle);
        let layout_changed = entered || top != self.top;
        let message_changed = layout_changed || self.message.as_deref() != message;
        if message_changed {
            let font = graphics.fonts.first();
            let height = font.map_or(0, |font| font.height + 5).min(VIEW);
            let erase = if layout_changed { VIEW } else { height };
            canvas.dots[..erase * WIDTH].fill(CLEAR);
            self.top = top;
            #[cfg(feature = "pc")]
            if width < WIDTH {
                let left = (WIDTH - width) / 2;
                let top = (VIEW - width / 2) / 2;
                canvas.fill((0, 0), (WIDTH, top), 0);
                canvas.fill((0, VIEW - top), (WIDTH, top), 0);
                canvas.fill((0, top), (left, VIEW - top * 2), 0);
                canvas.fill((WIDTH - left, top), (left, VIEW - top * 2), 0);
            }
            #[cfg(not(feature = "pc"))]
            { self.message_bounds = (0, 0); }
            if fizzle != 0 {
                canvas.dissolve(fizzle);
                #[cfg(not(feature = "pc"))]
                { self.message_bounds = (WIDTH, VIEW); }
            }
            if let (Some(text), Some(font)) = (message, font) {
                canvas.text((5, 5), text, font, 0);
                canvas.text((4, 4), text, font, WHITE);
                #[cfg(not(feature = "pc"))]
                if fizzle == 0 { self.message_bounds = ((font.measure(text) + 5).min(WIDTH), height); }
            }
            self.message = message.map(str::to_owned);
        }
        changed || message_changed
    }
}
