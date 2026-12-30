//! The pages between the floors and the control panel, from the game's own pictures and fonts. Places and colours are
//! those of the menu catalogue in WolfSharp's `WL6.xml` (GPL-3.0-or-later).
use wolf_core::vga::{Font, MenuArt, Picture, VgaGraph};

use crate::frontend::{self, Confirm, LINES, Line, SKILLS, SOUND_ROWS};
use crate::game::{Game, Stage};
use crate::overlay::{Canvas, HEIGHT, VIEW, WIDTH};
use crate::profile::{Characters, SAVE_SLOTS, Score};

const BLACK: u8 = 0;
const YELLOW: u8 = 14;
const WHITE: u8 = 15;
const PAGE: u8 = 17;
const HIGHLIGHT: u8 = 19;
const TEXT: u8 = 23;
const SHADOW: u8 = 35;
const RED: u8 = 41;
const DIM: u8 = 43;
const LINE: u8 = 44;
const WINDOW: u8 = 45;
const HEADING: u8 = 71;
const PAGE_NUMBER: u8 = 79;
const TEAL: u8 = 127;
const ADVISORY: u8 = 130;
const ROW: usize = 13;

const EPISODE_NAMES: [&str; 6] = [
    "Escape from Wolfenstein", "Operation: Eisenfaust", "Die, Fuhrer, Die!",
    "A Dark Secret", "Trail of the Madman", "Confrontation",
];

const TAUNTS: [&str; 9] = [
    "Dost thou wish to\nleave with such hasty\nabandon?",
    "Chickening out...\nalready?",
    "Press N for more carnage.\nPress Y to be a weenie.",
    "So, you think you can\nquit this easily, huh?",
    "Press N to save the world.\nPress Y to abandon it in\nits hour of need.",
    "Press N if you are brave.\nPress Y to cower in shame.",
    "Heroes, press N.\nWimps, press Y.",
    "You are at an intersection.\nA sign says, 'Press Y to quit.'\n>",
    "For guns and glory, press N.\nFor work and worry, press Y.",
];

struct Screen<'a> {
    canvas: &'a mut Canvas,
    graph: &'a VgaGraph,
    small: &'a Font,
    big: &'a Font,
    art: Option<MenuArt>,
}

impl<'a> Screen<'a> {
    fn pic(&self, id: Option<usize>) -> Option<&'a Picture> {
        self.graph.picture(id?)
    }

    fn numbered(&self, number: usize) -> Option<&'a Picture> {
        self.pic(self.art.map(|art| art.numbered(number)))
    }

    fn draw(&mut self, at: (usize, usize), picture: Option<&Picture>) {
        if let Some(picture) = picture {
            self.canvas.picture(at, picture);
        }
    }

    fn centred_picture(&mut self, y: usize, picture: Option<&Picture>) {
        if let Some(picture) = picture {
            self.canvas.picture((WIDTH.saturating_sub(picture.width) / 2, y), picture);
        }
    }

    /// Lines of the large font, one below the other.
    fn big(&mut self, (x, y): (usize, usize), text: &str, colour: u8) {
        for (i, line) in text.split('\n').enumerate() {
            self.canvas.text((x, y + i * ROW), line, self.big, colour);
        }
    }

    fn small(&mut self, at: (usize, usize), text: &str, colour: u8) {
        self.canvas.text(at, text, self.small, colour);
    }

    fn bevel(&mut self, (x, y): (usize, usize), (width, height): (usize, usize), fill: u8, lit: u8, shade: u8) {
        self.canvas.fill((x, y), (width, height), fill);
        self.canvas.fill((x, y), (width + 1, 1), lit);
        self.canvas.fill((x, y), (1, height + 1), lit);
        self.canvas.fill((x, y + height), (width + 1, 1), shade);
        self.canvas.fill((x + width, y), (1, height + 1), shade);
    }

    fn window(&mut self, at: (usize, usize), size: (usize, usize)) {
        self.bevel(at, size, WINDOW, DIM, SHADOW);
    }

    /// The red ground of the control panel, with the black stripe behind a heading.
    fn panel(&mut self) {
        self.canvas.fill((0, 0), (WIDTH, HEIGHT), RED);
    }

    fn stripe(&mut self) {
        self.canvas.fill((0, 10), (WIDTH, 22), BLACK);
        self.canvas.fill((0, 32), (WIDTH, 1), LINE);
        self.canvas.fill((0, 33), (WIDTH, 1), BLACK);
    }

    fn back_hint(&mut self) {
        self.centred_picture(184, self.numbered(15));
    }

    fn gun(&mut self, at: (usize, usize), elapsed: f64) {
        let frame = (elapsed * 4.0) as usize % 2;
        self.draw(at, self.pic(self.art.map(|art| art.cursor + frame)));
    }

    /// Text in the large letters of the pages between floors, which are pictures.
    fn letters(&mut self, (mut x, y): (usize, usize), text: &str) {
        for ch in text.chars() {
            match self.pic(self.art.and_then(|art| art.tally_glyph(ch))) {
                Some(picture) => {
                    self.canvas.picture((x, y), picture);
                    x += picture.width;
                }
                None if ch == ' ' => x += 16,
                // Without the pictures the small font still says it.
                None => {
                    let text = ch.to_string();
                    self.canvas.text((x, y + 3), &text, self.small, WHITE);
                    x += 16;
                }
            }
        }
    }

    fn letters_width(&self, text: &str) -> usize {
        text.chars().map(|ch| self.pic(self.art.and_then(|art| art.tally_glyph(ch))).map_or(16, |p| p.width)).sum()
    }

    fn letters_right(&mut self, right: usize, y: usize, text: &str) {
        self.letters((right.saturating_sub(self.letters_width(text)), y), text);
    }

    /// The ground of the pages between floors: teal above the status bar.
    fn floor_page(&mut self, game: &Game) {
        self.canvas.fill((0, 0), (WIDTH, HEIGHT), TEAL);
        super::status_bar(game, self.canvas);
    }
}

pub(super) fn draw(game: &Game, stage: Stage, canvas: &mut Canvas) {
    let graph = &game.data.graphics;
    let Some(small) = graph.fonts.first() else {
        canvas.dots.fill(BLACK);
        return;
    };
    let mut screen = Screen { canvas, graph, small, big: graph.fonts.get(1).unwrap_or(small), art: graph.menu_art() };
    let art = screen.art;
    let select = game.front.selection;
    let elapsed = game.front.elapsed;
    match stage {
        Stage::SignOn => {
            screen.canvas.fill((0, 0), (WIDTH, HEIGHT), ADVISORY);
            let advisory = screen.pic(art.and_then(|a| a.advisory));
            screen.draw((216, 110), advisory);
        }
        Stage::Title => {
            screen.canvas.fill((0, 0), (WIDTH, HEIGHT), BLACK);
            match screen.pic(graph.hud.as_ref().and_then(|hud| hud.title)) {
                Some(title) => screen.canvas.picture((0, 0), title),
                None => screen.canvas.centred(94, &game.data.label, screen.big, WHITE),
            }
        }
        Stage::Credits => {
            screen.canvas.fill((0, 0), (WIDTH, HEIGHT), BLACK);
            match screen.pic(art.and_then(|a| a.credits)) {
                Some(credits) => screen.canvas.picture((0, 0), credits),
                None => screen.canvas.centred(94, "Wolfenstein 3-D by id Software", screen.small, WHITE),
            }
        }
        Stage::Menu => menu(&mut screen, game),
        Stage::Episode => {
            screen.panel();
            screen.canvas.centred(2, "Which episode to play?", screen.big, HEADING);
            screen.window((6, 19), (308, 162));
            for (n, &name) in EPISODE_NAMES.iter().enumerate() {
                let y = 23 + n * 26;
                screen.draw((42, y), screen.pic(art.map(|a| a.episodes + n)));
                let colour = if n >= game.episodes() { DIM } else if select == n { HIGHLIGHT } else { TEXT };
                screen.big((98, y), &format!("Episode {}\n{name}", n + 1), colour);
            }
            screen.gun((10, 21 + select * 26), elapsed);
            screen.back_hint();
        }
        Stage::Skill => {
            screen.panel();
            screen.big((70, 68), "How tough are you?", HEADING);
            screen.window((45, 90), (225, 67));
            for (n, &name) in SKILLS.iter().enumerate() {
                screen.big((74, 100 + n * ROW), name, if select == n { HIGHLIGHT } else { TEXT });
            }
            screen.gun((48, 98 + select * ROW), elapsed);
            screen.draw((235, 107), screen.pic(art.map(|a| a.skills + select)));
            screen.back_hint();
        }
        Stage::Sound => sound(&mut screen, game),
        Stage::Controls => controls(&mut screen, game),
        Stage::View => {
            screen.canvas.fill((0, 0), (WIDTH, HEIGHT), TEAL);
            let width = game.front.view_preview;
            let height = width / 2;
            screen.canvas.fill(((WIDTH - width) / 2, (VIEW - height) / 2), (width, height), BLACK);
            // With models of the characters there is one line more, the choice of how they are drawn.
            let (top, apart) = if game.models { (161, 10) } else { (162, 12) };
            for (i, line) in ["Use arrows to size", "ENTER to accept", "ESC to cancel"].into_iter().enumerate() {
                let row = i + usize::from(game.models && i > 0);
                screen.canvas.centred(top + row * apart, line, screen.small, WHITE);
            }
            if game.models {
                characters(&mut screen, game, top + apart);
            }
        }
        Stage::Save | Stage::Load => slots(&mut screen, game, stage == Stage::Save),
        Stage::Confirm => confirm(&mut screen, game),
        Stage::Help => help(&mut screen, game),
        Stage::Ready => {
            screen.floor_page(game);
            match screen.pic(art.and_then(|a| a.ready)) {
                Some(plaque) => screen.canvas.picture((48, 56), plaque),
                None => screen.canvas.centred(72, "Get psyched!", screen.big, HIGHLIGHT),
            }
            let done = (elapsed / 0.85 * 214.0).clamp(0.0, 214.0) as usize;
            screen.canvas.fill((53, 101), (done, 2), 0x37);
            screen.canvas.fill((53, 101), (done.saturating_sub(1), 1), 0x32);
        }
        Stage::Tally => tally(&mut screen, game),
        Stage::Victory => {
            screen.floor_page(game);
            screen.draw((8, 4), screen.numbered(82));
            screen.letters((144, 16), "YOU WIN!");
            screen.letters((144, 56), "SCORE");
            if let Some(world) = &game.world {
                screen.letters_right(288, 80, &world.player.score.to_string());
            }
            let name = EPISODE_NAMES.get(game.episode).copied().unwrap_or("Mission complete");
            screen.big((144, 120), name, HIGHLIGHT);
        }
        Stage::Scores | Stage::ScoreEntry => scores(&mut screen, game, stage),
        Stage::Playing | Stage::Dead => unreachable!(),
    }
    // Only trouble and "saved" have anything to add to the original pages.
    if let Some(notice) = &game.front.notice {
        screen.canvas.fill((0, 188), (WIDTH, 12), BLACK);
        screen.canvas.centred(189, notice, small, WHITE);
    }
}

fn menu(screen: &mut Screen<'_>, game: &Game) {
    screen.panel();
    screen.stripe();
    screen.centred_picture(0, screen.pic(screen.art.map(|a| a.options)));
    screen.window((68, 52), (178, 136));
    screen.back_hint();
    let lines = LINES.iter().enumerate().filter(|(_, (line, _))| frontend::shown(game, *line));
    for (row, (i, &(line, label))) in lines.enumerate() {
        let y = 55 + row * ROW;
        let current = game.line == i;
        let label = if line == Line::Continue && game.world.is_none() { "Back to Demo" } else { label };
        let colour = if !frontend::enabled(game, line) { DIM } else if current { HIGHLIGHT } else { TEXT };
        screen.big((100, y), label, colour);
        if current {
            screen.gun((72, y - 2), game.front.elapsed);
        }
    }
}

fn sound(screen: &mut Screen<'_>, game: &Game) {
    screen.panel();
    for (y, height) in [(17, 45), (82, 45), (147, 32)] {
        screen.window((40, y), (250, height));
    }
    for (number, y) in [(12, 0), (13, 65), (14, 130)] {
        screen.draw((100, y), screen.numbered(number));
    }
    let profile = &game.profile;
    let chosen = [!profile.effects, false, profile.effects, !profile.digitized, profile.digitized, !profile.music, profile.music];
    let names = ["None", "PC Speaker", "AdLib/Sound Blaster", "None", "Sound Blaster", "None", "AdLib"];
    for (i, (name, y)) in names.into_iter().zip(SOUND_ROWS).enumerate() {
        screen.draw((72, y + 2), screen.numbered(if chosen[i] { 11 } else { 10 }));
        // There is no speaker to drive.
        let colour = if i == 1 { DIM } else if game.front.selection == i { HIGHLIGHT } else { TEXT };
        screen.big((100, y), name, colour);
    }
    screen.gun((46, SOUND_ROWS[game.front.selection.min(6)] - 2), game.front.elapsed);
}

/// "Characters: Sprites / 3D / Voxels", the chosen one lit. Up and Down move along it.
fn characters(screen: &mut Screen<'_>, game: &Game, y: usize) {
    let mut words = vec![("Characters: ", WHITE)];
    for (i, (style, name)) in Characters::ALL.into_iter().enumerate() {
        if i > 0 {
            words.push((" / ", WHITE));
        }
        words.push((name, if style == game.front.view_characters { YELLOW } else { TEXT }));
    }
    let width: usize = words.iter().map(|(word, _)| screen.small.measure(word)).sum();
    let mut x = WIDTH.saturating_sub(width) / 2;
    for (word, colour) in words {
        screen.small((x, y), word, colour);
        x += screen.small.measure(word);
    }
}

fn controls(screen: &mut Screen<'_>, game: &Game) {
    screen.panel();
    screen.stripe();
    screen.centred_picture(0, screen.numbered(23));
    screen.window((24, 42), (272, 94));
    for (i, (keys, what)) in [
        ("Arrows", "move and turn"), ("Shift", "run"), ("Alt", "strafe"), ("Ctrl", "fire"),
        ("Space", "open and use"), ("1 - 4", "choose a weapon"), ("Mouse", "turn, move and fire"),
    ].into_iter().enumerate() {
        screen.small((48, 46 + i * 12), keys, HIGHLIGHT);
        screen.small((128, 46 + i * 12), what, TEXT);
    }
    screen.window((24, 142), (272, 38));
    screen.canvas.centred(145, "Mouse Sensitivity", screen.big, HEADING);
    screen.small((36, 164), "Slow", TEXT);
    screen.small((260, 164), "Fast", TEXT);
    screen.bevel((70, 163), (180, 10), TEXT, BLACK, HIGHLIGHT);
    let knob = 71 + usize::from(game.profile.mouse - 1) * 23;
    screen.bevel((knob, 163), (18, 10), RED, HIGHLIGHT, BLACK);
    screen.back_hint();
}

fn slots(screen: &mut Screen<'_>, game: &Game, save: bool) {
    screen.panel();
    screen.stripe();
    screen.centred_picture(0, screen.numbered(if save { 26 } else { 25 }));
    screen.window((68, 52), (178, 136));
    for i in 0..SAVE_SLOTS {
        let y = 55 + i * ROW;
        let name = game.profile.saves[i].as_ref().map_or_else(
            || "- empty -".to_owned(),
            |save| format!("E{} F{}  {}", save.map / 10 + 1, save.map % 10 + 1, save.state.player.score),
        );
        screen.big((100, y), &name, if i == game.front.slot { HIGHLIGHT } else { TEXT });
    }
    screen.gun((72, 53 + game.front.slot * ROW), game.front.elapsed);
    screen.back_hint();
}

fn confirm(screen: &mut Screen<'_>, game: &Game) {
    menu(screen, game);
    let message = match game.front.confirm {
        Confirm::Quit => TAUNTS[game.front.taunt % TAUNTS.len()],
        Confirm::End => "Are you sure you want\nto end the game you\nare in?",
        Confirm::Overwrite => "There's already a game\nsaved at this position.\nOverwrite?",
    };
    let lines = message.split('\n').count();
    let width = message.split('\n').map(|line| screen.big.measure(line)).max().unwrap_or(0).max(96) + 16;
    let height = lines * ROW + 30;
    let (left, top) = ((WIDTH.saturating_sub(width)) / 2, 100 - height / 2);
    screen.bevel((left, top), (width.min(WIDTH - 1), height), TEXT, HIGHLIGHT, BLACK);
    for (i, line) in message.split('\n').enumerate() {
        screen.canvas.centred(top + 5 + i * ROW, line, screen.big, BLACK);
    }
    for (i, label) in ["Yes", "No"].into_iter().enumerate() {
        let x = 116 + i * 52;
        let y = top + height - 20;
        let (lit, shade) = if game.front.selection == i { (BLACK, HIGHLIGHT) } else { (HIGHLIGHT, BLACK) };
        screen.bevel((x, y), (36, 15), TEXT, lit, shade);
        let at = x + 18 - screen.big.measure(label) / 2;
        screen.big((at, y + 2), label, if game.front.selection == i { WHITE } else { BLACK });
    }
}

fn help(screen: &mut Screen<'_>, game: &Game) {
    let Some(page) = screen.graph.help.get(game.front.selection) else {
        controls(screen, game);
        return;
    };
    screen.canvas.fill((0, 0), (WIDTH, HEIGHT), PAGE);
    // The frame of the window: top, both sides and the foot with the arrows.
    for (number, at) in [(3, (0, 0)), (4, (0, 8)), (5, (312, 8)), (6, (8, 176))] {
        screen.draw(at, screen.numbered(number));
    }
    for &(x, y, id) in &page.pictures {
        screen.draw((x, y), screen.graph.picture(id));
    }
    for word in &page.words {
        screen.small((word.x, word.y), &word.text, word.colour);
    }
    let counter = format!("pg {} of {}", game.front.selection + 1, screen.graph.help.len());
    screen.small((213, 183), &counter, PAGE_NUMBER);
}

fn tally(screen: &mut Screen<'_>, game: &Game) {
    screen.floor_page(game);
    let Some(tally) = &game.tally else { return };
    let elapsed = game.front.elapsed;
    // He breathes while the numbers count.
    let breath = (elapsed * 2.0) as usize % 2;
    screen.draw((0, 16), screen.numbered(if breath == 0 { 40 } else { 81 }));
    let floor = game.world.as_ref().map_or(1, |world| world.map.number % 10 + 1);
    let (ratios, bonus) = tally.shown(elapsed);
    if floor == 10 {
        screen.letters((112, 16), "SECRET FLOOR");
        screen.letters((128, 32), "COMPLETED!");
        screen.letters((80, 128), &format!("{bonus} BONUS!"));
        return;
    }
    screen.letters((112, 16), "FLOOR");
    screen.letters((208, 16), &floor.to_string());
    screen.letters((112, 32), "COMPLETED");
    screen.letters((112, 56), "BONUS");
    screen.letters_right(296, 56, &bonus.to_string());
    let clock = |seconds: u32| format!("{}:{:02}", seconds / 60, seconds % 60);
    screen.letters((128, 80), "TIME");
    screen.letters((208, 80), &clock(tally.time));
    if let Some(par) = tally.par {
        screen.letters((144, 96), "PAR");
        screen.letters((208, 96), &clock(par));
    }
    for (i, (label, x)) in [("KILL RATIO", 72), ("SECRET RATIO", 40), ("TREASURE RATIO", 8)].into_iter().enumerate() {
        let y = 112 + i * 16;
        screen.letters((x, y), label);
        screen.letters_right(296, y, &ratios[i].to_string());
        screen.letters((296, y), "%");
    }
}

fn scores(screen: &mut Screen<'_>, game: &Game, stage: Stage) {
    screen.panel();
    screen.stripe();
    screen.draw((48, 0), screen.pic(screen.art.and_then(|a| a.scores)));
    for (number, x) in [(36, 32), (35, 160), (37, 224)] {
        screen.draw((x, 68), screen.numbered(number));
    }
    let pending = game.front.pending_score.as_ref().filter(|_| stage == Stage::ScoreEntry);
    let mut rows: Vec<(&Score, bool)> = game.profile.scores.iter().map(|score| (score, false)).collect();
    if let Some(score) = pending {
        let at = rows.iter().position(|(other, _)| score.points > other.points).unwrap_or(rows.len());
        rows.insert(at.min(6), (score, true));
    }
    for (i, (score, entering)) in rows.into_iter().take(7).enumerate() {
        let y = 76 + i * 16;
        let name = if entering { format!("{}_", score.name) } else { score.name.clone() };
        let colour = if entering { HIGHLIGHT } else { WHITE };
        let done = score.floor.saturating_sub(1);
        screen.small((32, y), &name, colour);
        screen.small((160, y), &format!("E{}/L{}", done / 10 + 1, done % 10 + 1), colour);
        screen.small((224, y), &score.points.to_string(), colour);
    }
}
