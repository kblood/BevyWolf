//! Platform-independent control panel and attract sequence.
#[cfg(feature = "pc")]
use bevy::prelude::{ButtonInput, KeyCode};
#[cfg(not(feature = "pc"))]
use bevy_input::{ButtonInput, keyboard::KeyCode};

use crate::game::{Change, Game, Stage};
use crate::profile::{Characters, SAVE_SLOTS, Score};
use wolf_core::world::{Cue, Event};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Line {
    Continue,
    New,
    Load,
    Save,
    Sound,
    Controls,
    View,
    Help,
    Scores,
    End,
    Quit,
}

/// The order of the control panel. "View Scores" gives its place to "End Game" during a run.
pub const LINES: [(Line, &str); 11] = [
    (Line::New, "New Game"), (Line::Sound, "Sound"), (Line::Controls, "Control"),
    (Line::Load, "Load Game"), (Line::Save, "Save Game"), (Line::View, "Change View"),
    (Line::Help, "Read This!"), (Line::Scores, "View Scores"), (Line::End, "End Game"),
    (Line::Continue, "Back to Game"), (Line::Quit, "Quit"),
];
pub const NEW_GAME: usize = 0;
pub const RESUME: usize = 9;

/// The rows of the sound screen: effects off, speaker, AdLib; digitised off, on; music off, on.
pub const SOUND_ROWS: [usize; 7] = [20, 33, 46, 85, 98, 150, 163];
const SPEAKER: usize = 1;

pub const SKILLS: [&str; 4] = ["Can I play, Daddy?", "Don't hurt me.", "Bring 'em on!", "I am Death incarnate!"];
pub const EPISODES: [&str; 6] = [
    "Escape from Wolfenstein", "Operation Eisenfaust", "Die, Fuhrer, Die!",
    "A Dark Secret", "Trail of the Madman", "Confrontation",
];

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confirm {
    #[default]
    Quit,
    End,
    Overwrite,
}

pub struct Front {
    stage: Stage,
    pub elapsed: f64,
    pub selection: usize,
    pub slot: usize,
    pub confirm: Confirm,
    confirm_back: Stage,
    pub return_to: Stage,
    pub notice: Option<String>,
    pub pending_score: Option<Score>,
    pub view_preview: usize,
    /// The choice on the Change View screen, not yet accepted.
    pub view_characters: Characters,
    pub scores_from_menu: bool,
    pub taunt: usize,
}

impl Default for Front {
    fn default() -> Self {
        Self {
            stage: Stage::SignOn, elapsed: 0.0, selection: 0, slot: 0, confirm: Confirm::Quit,
            return_to: Stage::Menu, confirm_back: Stage::Menu, notice: None, pending_score: None, view_preview: 320,
            view_characters: Characters::Sprites, scores_from_menu: false, taunt: 0,
        }
    }
}

/// What the Change View screen begins with: things as they are.
fn preview_view(game: &mut Game) {
    (game.front.view_preview, game.front.view_characters) = (game.profile.width, game.characters);
}

impl Front {
    pub fn tick(&mut self, stage: Stage, dt: f64) {
        if stage != self.stage {
            self.stage = stage;
            self.elapsed = 0.0;
        }
        self.elapsed += dt;
    }
}

pub fn sound(game: &mut Game, name: &'static str) {
    game.heard.push(Event::Sound { cue: Cue::Named(name.into()), at: None });
}

pub fn accept(keys: &ButtonInput<KeyCode>) -> bool {
    keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter, KeyCode::Space])
}

pub fn enabled(game: &Game, line: Line) -> bool {
    match line {
        Line::Save | Line::End => game.world.is_some(),
        Line::Load => game.profile.has_saves(),
        _ => true,
    }
}

pub fn shown(game: &Game, line: Line) -> bool {
    match line {
        Line::Scores => game.world.is_none(),
        Line::End => game.world.is_some(),
        _ => true,
    }
}

fn axis(keys: &ButtonInput<KeyCode>, plus: KeyCode, minus: KeyCode) -> isize {
    isize::from(keys.just_pressed(plus)) - isize::from(keys.just_pressed(minus))
}

fn choose(selection: &mut usize, count: usize, delta: isize) -> bool {
    if delta == 0 || count == 0 {
        return false;
    }
    let next = (*selection as isize + delta).rem_euclid(count as isize) as usize;
    let changed = next != *selection;
    *selection = next;
    changed
}

fn enter(game: &mut Game, stage: Stage) -> Change {
    game.front.notice = None;
    game.front.selection = 0;
    game.front.return_to = Stage::Menu;
    Change::Stage(stage)
}

fn menu(game: &mut Game, keys: &ButtonInput<KeyCode>, accept: bool) -> Change {
    let scroll = axis(keys, KeyCode::ArrowDown, KeyCode::ArrowUp);
    if scroll != 0 {
        for _ in 0..LINES.len() {
            choose(&mut game.line, LINES.len(), scroll);
            if enabled(game, LINES[game.line].0) && shown(game, LINES[game.line].0) {
                sound(game, "MOVEGUN2SND");
                break;
            }
        }
    }
    if keys.just_pressed(KeyCode::Escape) {
        return if game.world.is_some() { Change::Stage(Stage::Playing) } else { Change::Stage(Stage::Title) };
    }
    let line = LINES[game.line].0;
    if !accept || !enabled(game, line) {
        return Change::Stay;
    }
    match line {
        Line::Continue => Change::Stage(if game.world.is_some() { Stage::Playing } else { Stage::Title }),
        Line::New => {
            let change = enter(game, Stage::Episode);
            game.front.selection = game.episode.min(game.episodes() - 1);
            change
        }
        Line::Load => enter(game, Stage::Load),
        Line::Save => enter(game, Stage::Save),
        Line::Sound => enter(game, Stage::Sound),
        Line::Controls => enter(game, Stage::Controls),
        Line::Help => enter(game, Stage::Help),
        Line::View => {
            preview_view(game);
            enter(game, Stage::View)
        }
        Line::Scores => {
            game.front.scores_from_menu = true;
            enter(game, Stage::Scores)
        }
        Line::End => confirm(game, Confirm::End, Stage::Menu),
        Line::Quit => confirm(game, Confirm::Quit, Stage::Menu),
    }
}

fn confirm(game: &mut Game, what: Confirm, return_to: Stage) -> Change {
    game.front.confirm = what;
    game.front.taunt = game.front.taunt.wrapping_add(1 + (game.front.elapsed * 10.0) as usize);
    game.front.confirm_back = return_to;
    game.front.selection = 1;
    Change::Stage(Stage::Confirm)
}

pub fn shortcut(game: &mut Game, keys: &ButtonInput<KeyCode>) -> Option<Change> {
    let stage = [Stage::Help, Stage::Save, Stage::Load, Stage::Sound, Stage::View, Stage::Controls];
    let shortcuts = [KeyCode::F1, KeyCode::F2, KeyCode::F3, KeyCode::F4, KeyCode::F5, KeyCode::F6];
    if let Some(i) = shortcuts.iter().position(|key| keys.just_pressed(*key)) {
        let result = enter(game, stage[i]);
        preview_view(game);
        game.front.return_to = Stage::Playing;
        return Some(result);
    }
    if keys.just_pressed(KeyCode::F7) {
        return Some(confirm(game, Confirm::End, Stage::Playing));
    }
    if keys.just_pressed(KeyCode::F10) {
        return Some(confirm(game, Confirm::Quit, Stage::Playing));
    }
    None
}

fn change_saved(game: &mut Game, load: bool) -> Change {
    let slot = game.front.slot;
    let result = if load { game.load_slot(slot) } else { game.save_slot(slot) };
    match result {
        Ok(()) if load => Change::Stage(Stage::Playing),
        Ok(()) => {
            game.front.notice = Some(format!("Saved in slot {}", slot + 1));
            Change::Stage(game.front.return_to)
        }
        Err(error) => {
            game.front.notice = Some(error);
            Change::Stay
        }
    }
}

fn record(game: &mut Game, keys: &ButtonInput<KeyCode>) -> Change {
    let Some(score) = &mut game.front.pending_score else { return Change::Stage(Stage::Scores) };
    if keys.just_pressed(KeyCode::Escape) {
        game.front.pending_score = None;
        return Change::Stage(Stage::Scores);
    }
    if keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter]) {
        if score.name.is_empty() {
            score.name.push_str("PLAYER");
        }
        game.profile.add_score(game.front.pending_score.take().expect("score entry"));
        game.front.notice = game.store_profile().err();
        return Change::Stage(Stage::Scores);
    }
    if keys.just_pressed(KeyCode::Backspace) {
        score.name.pop();
    }
    for key in keys.get_just_pressed() {
        let text = format!("{key:?}");
        let letter = if *key == KeyCode::Space {
            Some(' ')
        } else {
            text.strip_prefix("Key").or_else(|| text.strip_prefix("Digit"))
                .filter(|value| value.len() == 1).and_then(|value| value.chars().next())
        };
        if let Some(letter) = letter && score.name.len() < 12 {
            score.name.push(letter);
        }
    }
    Change::Stay
}

pub fn advance(game: &mut Game, stage: Stage, keys: &ButtonInput<KeyCode>, ok: bool) -> Change {
    let escape = keys.just_pressed(KeyCode::Escape);
    let dt = game.front.elapsed;
    let scroll = axis(keys, KeyCode::ArrowDown, KeyCode::ArrowUp);
    match stage {
        Stage::SignOn | Stage::Title | Stage::Credits | Stage::Scores => {
            if ok || keys.get_just_pressed().next().is_some() {
                game.front.scores_from_menu = false;
                return enter(game, Stage::Menu);
            }
            let next = match stage {
                Stage::SignOn if dt > 1.5 => Stage::Title,
                Stage::Title if dt > 9.0 => Stage::Credits,
                Stage::Credits if dt > 6.0 => Stage::Scores,
                Stage::Scores if !game.front.scores_from_menu && dt > 7.0 => Stage::Title,
                _ => return Change::Stay,
            };
            Change::Stage(next)
        }
        Stage::Menu => menu(game, keys, ok),
        Stage::Help => {
            if escape {
                return Change::Stage(game.front.return_to);
            }
            let horizontal = axis(keys, KeyCode::ArrowRight, KeyCode::ArrowLeft);
            let step = (scroll + horizontal + isize::from(ok)).signum();
            let pages = game.data.graphics.help.len().max(1);
            if choose(&mut game.front.selection, pages, step) {
                sound(game, "MOVEGUN2SND");
            }
            Change::Stay
        }
        Stage::Episode => {
            if escape {
                return Change::Stage(Stage::Menu);
            }
            let count = game.episodes().min(EPISODES.len());
            let step = (scroll + axis(keys, KeyCode::ArrowRight, KeyCode::ArrowLeft)).signum();
            if choose(&mut game.front.selection, count, step) {
                sound(game, "MOVEGUN2SND");
            }
            if ok {
                game.episode = game.front.selection;
                game.front.selection = usize::from(game.skill);
                return Change::Stage(Stage::Skill);
            }
            Change::Stay
        }
        Stage::Skill => {
            if escape {
                game.front.selection = game.episode;
                return Change::Stage(Stage::Episode);
            }
            let step = (scroll + axis(keys, KeyCode::ArrowRight, KeyCode::ArrowLeft)).signum();
            if choose(&mut game.front.selection, SKILLS.len(), step) {
                sound(game, "MOVEGUN2SND");
            }
            if ok {
                game.skill = game.front.selection as u8;
                game.begin(game.episode * 10, None);
                return Change::Stage(Stage::Ready);
            }
            Change::Stay
        }
        Stage::Sound => {
            if escape {
                return Change::Stage(game.front.return_to);
            }
            if scroll != 0 {
                choose(&mut game.front.selection, SOUND_ROWS.len(), scroll);
                if game.front.selection == SPEAKER {
                    choose(&mut game.front.selection, SOUND_ROWS.len(), scroll);
                }
                sound(game, "MOVEGUN2SND");
            }
            if ok {
                let profile = &mut game.profile;
                match game.front.selection {
                    0 => profile.effects = false,
                    2 => profile.effects = true,
                    3 => profile.digitized = false,
                    4 => profile.digitized = true,
                    5 => profile.music = false,
                    _ => profile.music = true,
                }
                sound(game, "SHOOTSND");
                game.front.notice = game.store_profile().err();
            }
            Change::Stay
        }
        Stage::Controls => {
            if escape {
                return Change::Stage(game.front.return_to);
            }
            let change = axis(keys, KeyCode::ArrowRight, KeyCode::ArrowLeft);
            let old = game.profile.mouse;
            game.profile.mouse = (old as isize + change).clamp(1, 8) as u8;
            if old != game.profile.mouse {
                game.front.notice = game.store_profile().err();
            }
            Change::Stay
        }
        Stage::View => {
            if escape {
                return Change::Stage(game.front.return_to);
            }
            let step = axis(keys, KeyCode::ArrowRight, KeyCode::ArrowLeft);
            game.front.view_preview = (game.front.view_preview as isize + step * 16).clamp(160, 320) as usize;
            game.front.view_characters = game.front.view_characters.step(if game.models { scroll } else { 0 });
            if ok {
                game.profile.width = game.front.view_preview;
                // Only a choice made here is kept: what `--characters` says is for one run.
                if game.models && game.front.view_characters != game.characters {
                    (game.characters, game.profile.characters) = (game.front.view_characters, game.front.view_characters);
                }
                game.front.notice = game.store_profile().err();
                return Change::Stage(game.front.return_to);
            }
            Change::Stay
        }
        Stage::Load | Stage::Save => {
            if escape {
                return Change::Stage(game.front.return_to);
            }
            let step = (scroll + axis(keys, KeyCode::ArrowRight, KeyCode::ArrowLeft)).signum();
            if choose(&mut game.front.slot, SAVE_SLOTS, step) {
                game.front.notice = None;
                sound(game, "MOVEGUN2SND");
            }
            let occupied = game.profile.saves[game.front.slot].is_some();
            if ok && stage == Stage::Save {
                if occupied {
                    return confirm(game, Confirm::Overwrite, Stage::Save);
                }
                return change_saved(game, false);
            }
            if ok && stage == Stage::Load {
                if occupied {
                    return change_saved(game, true);
                }
                game.front.notice = Some("This slot is empty".into());
            }
            Change::Stay
        }
        Stage::Confirm => {
            let move_choice = axis(keys, KeyCode::ArrowRight, KeyCode::ArrowLeft) + scroll;
            choose(&mut game.front.selection, 2, move_choice);
            let yes = keys.just_pressed(KeyCode::KeyY) || ok && game.front.selection == 0;
            if yes {
                return match game.front.confirm {
                    Confirm::Quit => Change::Quit,
                    Confirm::End => game.finish_run(),
                    Confirm::Overwrite => change_saved(game, false),
                };
            }
            if escape || keys.just_pressed(KeyCode::KeyN) || ok {
                return Change::Stage(game.front.confirm_back);
            }
            Change::Stay
        }
        Stage::Ready if dt >= 0.85 || ok => Change::Stage(Stage::Playing),
        Stage::Ready => Change::Stay,
        Stage::ScoreEntry => record(game, keys),
        _ => unreachable!("gameplay stage sent to control panel"),
    }
}
