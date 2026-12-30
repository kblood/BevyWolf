//! The screens of the front end (asm/front.s), drawn here from the game's own pictures and fonts as 320 by 200
//! bitmaps with two colours to a cell. The program unpacks them, gives the line the player stands on another colour,
//! and draws what changes: numbers, names, on and off.
//!
//! Which picture is which follows `src/hud/screens.rs`, and so WolfSharp's `WL6.xml` (GPL-3.0-or-later).

use std::error::Error;
use std::fmt::Write as _;

use wolf_core::data::WolfData;
use wolf_core::palette::wolf3d_palette;
use wolf_core::vga::{Font, MenuArt};

use crate::colour;
use crate::hud::{best, dots};
use crate::look::{self, Want};
use crate::own;
use crate::title::Title;
use crate::rom::{At, Rom};

const W: usize = 320;
const H: usize = 200;

const BLACK: u8 = 0;
const WHITE: u8 = 1;
const RED: u8 = 2;
const YELLOW: u8 = 7;
const BROWN: u8 = 9;
const TEAL: u8 = 11;
const LIGHT: u8 = 15;

/// Colours per cell that are given, not looked for: what is written in lines that can be chosen.
struct Page {
    dots: Vec<u8>,
    ink: Vec<Option<(u8, u8)>>,
    /// What the dots of painted pictures want to look like, and the colours their cells may have.
    seen: Vec<Option<(Want, &'static [u8])>>,
}

impl Page {
    fn new(ground: u8) -> Self {
        Self { dots: vec![ground; W * H], ink: vec![None; 1000], seen: vec![None; W * H] }
    }

    fn fill(&mut self, (x, y): (usize, usize), (w, h): (usize, usize), c: u8) {
        for row in y..(y + h).min(H) {
            for column in x..(x + w).min(W) {
                self.dots[row * W + column] = c;
                self.seen[row * W + column] = None;
            }
        }
    }

    fn picture(&mut self, game: &WolfData, (x, y): (usize, usize), number: Option<usize>) {
        let Some(picture) = number.and_then(|n| game.graphics.picture(n)) else { return };
        let palette = wolf3d_palette();
        for (i, &p) in picture.pixels.iter().enumerate() {
            let (column, row) = (x + i % picture.width, y + i / picture.width);
            if column < W && row < H {
                let [r, g, b, _] = palette[usize::from(p)];
                self.dots[row * W + column] = colour([r.into(), g.into(), b.into()]);
                self.seen[row * W + column] = None;
            }
        }
    }

    /// A painted picture (`face`: a head, with a face's colours), fitted from its own colours and not dot by dot.
    fn art(&mut self, game: &WolfData, (x, y): (usize, usize), number: Option<usize>, face: bool) {
        self.picture(game, (x, y), number);
        let Some(picture) = number.and_then(|n| game.graphics.picture(n)) else { return };
        let palette = wolf3d_palette();
        let rgb: Vec<[u8; 3]> = picture.pixels.iter().map(|&p| { let [r, g, b, _] = palette[usize::from(p)]; [r, g, b] }).collect();
        let wants = if face { look::face(&rgb, picture.width) } else { look::painted(&rgb, picture.width) };
        // A picture that stands on the PC's dark teal keeps the screen's own ground there, not a lightened teal.
        let on_teal = rgb.first() == Some(&[0, 64, 64]);
        for (i, want) in wants.into_iter().enumerate() {
            let (column, row) = (x + i % picture.width, y + i / picture.width);
            let [r, g, b] = rgb[i];
            if column < W && row < H && !(on_teal && r == 0 && g == b && g > 0) {
                // white and not light skin, which has more red than blue
                let white = r.min(g).min(b) >= 150 && r.max(g).max(b) - r.min(g).min(b) <= 16;
                let colours = match (face, white) {
                    (false, _) => look::ALL,
                    (true, false) => look::FACE,
                    (true, true) => look::FACE_AND_WHITE,
                };
                self.seen[row * W + column] = Some((want, colours));
            }
        }
    }

    /// Text in cells that have just these two colours. `column`, `row` in cells; the font is centred in `rows` of them.
    fn text(&mut self, font: &Font, (column, row): (usize, usize), rows: usize, text: &str, ink: u8, ground: u8) {
        let top = row * 8 + (rows * 8).saturating_sub(font.height) / 2;
        let skip = font.height.saturating_sub(rows * 8) / 2;
        let mut x = column * 8;
        for letter in text.chars() {
            let Some(glyph) = font.glyph(letter) else { continue };
            for (i, &set) in glyph.ink.iter().enumerate() {
                let (gx, gy) = (i % glyph.width, i / glyph.width);
                if set != 0 && gy >= skip && gy - skip < rows * 8 && x + gx < W && top + gy - skip < H {
                    self.dots[(top + gy - skip) * W + x + gx] = ink;
                    self.seen[(top + gy - skip) * W + x + gx] = None;
                }
            }
            x += glyph.width;
        }
        for r in row..row + rows {
            for c in column..x.div_ceil(8).min(40) {
                self.ink[r * 40 + c] = Some((ink, ground));
            }
        }
    }

    fn centred(&mut self, font: &Font, row: usize, rows: usize, text: &str, ink: u8, ground: u8) {
        let column = 20usize.saturating_sub(font.measure(text).div_ceil(16));
        self.text(font, (column, row), rows, text, ink, ground);
    }

    fn cell(&self, column: usize, row: usize) -> ([u8; 8], u8) {
        let cell: [u8; 64] = std::array::from_fn(|i| self.dots[(row * 8 + i / 8) * W + column * 8 + i % 8]);
        let at = |i: usize| (row * 8 + i / 8) * W + column * 8 + i % 8;
        match self.ink[row * 40 + column] {
            Some((ink, ground)) => (dots(&cell, ink, ground), ink << 4 | ground),
            None if (0..64).any(|i| self.seen[at(i)].is_some()) => {
                let wants: [Want; 64] = std::array::from_fn(|i| self.seen[at(i)].map_or(Want::is(cell[i]), |s| s.0));
                // A face's colours only where the cell is nothing but face, and white with them only where a quarter of
                // the cell is white on the PC: the baby's bonnet and dummy, not a glint that would turn a cheek grey.
                let of = |colours: &[u8]| (0..64).filter(|&i| self.seen[at(i)].is_some_and(|s| s.1 == colours)).count();
                let white = of(look::FACE_AND_WHITE);
                if of(look::FACE) + white < 64 {
                    look::fit(&wants, look::ALL, look::HUE)
                } else if white < 16 {
                    look::fit(&wants, look::FACE, look::FACE_HUE)
                } else {
                    // there only what is white on the PC may come out white: the light skin beside it stays light red
                    let wants = std::array::from_fn(|i| if self.seen[at(i)].is_some_and(|s| s.1 == look::FACE) { wants[i].no_lighter_than(10) } else { wants[i] });
                    look::fit(&wants, look::FACE_AND_WHITE, look::FACE_HUE)
                }
            }
            // a cell of one colour is all ground, so that a list's ink, given to its whole line, does not show there
            None if cell.iter().all(|&c| c == cell[0]) => ([0; 8], cell[0] << 4 | cell[0]),
            None => best(&cell),
        }
    }

    /// Bitmap and screen memory.
    fn memory(&self) -> (Vec<u8>, Vec<u8>) {
        let (mut bitmap, mut colours) = (Vec::new(), Vec::new());
        for row in 0..25 {
            for column in 0..40 {
                let (eight, pair) = self.cell(column, row);
                bitmap.extend(eight);
                colours.push(pair);
            }
        }
        (bitmap, colours)
    }

    /// Cells for drawing later: eight bytes and the colours, row by row.
    fn patch(&self, (column, row): (usize, usize), (w, h): (usize, usize)) -> Vec<u8> {
        let mut out = Vec::new();
        for r in row..row + h {
            for c in column..column + w {
                let (eight, pair) = self.cell(c, r);
                out.extend(eight);
                out.push(pair);
            }
        }
        out
    }
}

/// Runs: a byte below 128 and that many bytes as they are, or 126 + how often the next one comes. Nought ends.
pub fn pack(bytes: &[u8]) -> Vec<u8> {
    let run = |at: usize| bytes[at..].iter().take(129).take_while(|&&b| b == bytes[at]).count();
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let same = run(at);
        if same >= 3 {
            out.extend([126 + same as u8, bytes[at]]);
            at += same;
        } else {
            let from = at;
            while at < bytes.len() && at - from < 127 && run(at) < 3 {
                at += 1;
            }
            out.push((at - from) as u8);
            out.extend(&bytes[from..at]);
        }
    }
    out.push(0);
    out
}

fn put(rom: &mut Rom, s: &mut String, name: &str, at: At) {
    let _ = rom;
    let _ = writeln!(s, "{name}_BANK = {}\n{name}_AT = ${:04x}", at.bank, at.address);
}

fn screen(rom: &mut Rom, s: &mut String, name: &str, page: &Page) -> usize {
    let (bitmap, colours) = page.memory();
    let (bitmap, colours) = (pack(&bitmap), pack(&colours));
    let at = rom.stream(&[bitmap.as_slice(), &colours].concat());
    put(rom, s, name, at);
    bitmap.len() + colours.len()
}

/// The title once more with sixteen colours of its own, and those colours.
fn own_title(game: &WolfData, rom: &mut Rom, s: &mut String, number: Option<usize>, title: Option<&Title>) -> Result<usize, Box<dyn Error>> {
    let dots: Vec<[u8; 3]> = match title {
        Some(title) => title.dots.clone(),
        None => {
            let picture = number.and_then(|n| game.graphics.picture(n)).filter(|p| p.width == W && p.pixels.len() == W * H).ok_or("no title picture of 320 by 200")?;
            let palette = wolf3d_palette();
            picture.pixels.iter().map(|&p| { let [r, g, b, _] = palette[usize::from(p)]; [r, g, b] }).collect()
        }
    };
    let fitted = own::fit(&dots);
    let packed = [pack(&fitted.bitmap), pack(&fitted.colours)].concat();
    let at = rom.stream(&packed);
    put(rom, s, "TITLEOWN", at);
    let at = rom.whole(&fitted.palette);
    put(rom, s, "TITLEPAL", at);
    Ok(packed.len() + fitted.palette.len())
}

pub const EPISODES: [&str; 6] = [
    "Escape from Wolfenstein", "Operation: Eisenfaust", "Die, Fuhrer, Die!",
    "A Dark Secret", "Trail of the Madman", "Confrontation",
];
const SKILLS: [&str; 4] = ["Can I play, Daddy?", "Don't hurt me.", "Bring 'em on!", "I am Death incarnate!"];

/// The panel: red ground, the black stripe, a heading's picture or its words.
fn panel(game: &WolfData, art: &MenuArt, fonts: (&Font, &Font), picture: Option<usize>, words: &str) -> Page {
    let mut page = Page::new(RED);
    page.fill((0, 8), (W, 24), BLACK);
    page.fill((0, 33), (W, 1), LIGHT);
    match picture {
        Some(number) => {
            let width = game.graphics.picture(art.numbered(number)).map_or(0, |p| p.width);
            page.art(game, ((W - width.min(W)) / 2, 0), Some(art.numbered(number)), false);
        }
        None => page.centred(fonts.1, 1, 2, words, YELLOW, BLACK),
    }
    page
}

fn window(page: &mut Page, (column, row): (usize, usize), (w, h): (usize, usize)) {
    page.fill((column * 8, row * 8), (w * 8, h * 8), BROWN);
}

/// All the screens into the cartridge, and where they are into data.inc. Returns their size.
pub fn convert(game: &WolfData, rom: &mut Rom, s: &mut String, own_colours: bool, title: Option<&Title>) -> Result<usize, Box<dyn Error>> {
    let art = game.graphics.menu_art().ok_or("no menu pictures in the game files (VGAGRAPH)")?;
    let hud = game.graphics.hud.as_ref().ok_or("no status bar in the game files")?;
    let small = game.graphics.fonts.first().ok_or("no font in the game files")?;
    let big = game.graphics.fonts.get(1).unwrap_or(small);
    let fonts = (small, big);
    let mut size = 0;

    // Title.
    let mut page = Page::new(BLACK);
    match title {
        Some(title) => page.dots.copy_from_slice(&title.chip),
        None => page.art(game, (0, 0), hud.title, false),
    }
    size += screen(rom, s, "TITLE", &page);
    let _ = writeln!(s, "OWNTITLE = {}", u8::from(own_colours));
    if own_colours {
        size += own_title(game, rom, s, hud.title, title)?;
    }

    // The main menu. asm/front.s has its lines at rows 6, 8 and on.
    let mut page = panel(game, &art, fonts, Some(7), "Options");
    window(&mut page, (8, 5), (24, 18));
    let lines = ["New Game", "Sound", "Control", "Load Game", "Save Game", "View Scores", "End Game", "Back to Game"];
    for (i, line) in lines.iter().enumerate() {
        page.text(big, (13, 6 + 2 * i), 2, line, LIGHT, BROWN);
    }
    page.centred(small, 24, 1, "Fire or Return: choose   Run/Stop: back", BLACK, RED);
    size += screen(rom, s, "MAINMENU", &page);

    // Episodes: three rows each.
    let mut page = Page::new(RED);
    page.centred(big, 0, 2, "Which episode to play?", YELLOW, RED);
    window(&mut page, (1, 2), (38, 19));
    for (n, name) in EPISODES.iter().take((game.maps.len() / 10).max(1)).enumerate() {
        page.picture(game, (40, 24 + 24 * n), Some(art.episodes + n));
        page.text(small, (12, 3 + 3 * n), 1, &format!("Episode {}", n + 1), LIGHT, BROWN);
        page.text(small, (12, 4 + 3 * n), 1, name, LIGHT, BROWN);
    }
    size += screen(rom, s, "EPISODE", &page);

    // Skills: the face is drawn for the one stood on.
    let mut page = Page::new(RED);
    page.centred(big, 5, 2, "How tough are you?", YELLOW, RED);
    window(&mut page, (5, 9), (30, 11));
    for (n, name) in SKILLS.iter().enumerate() {
        page.text(big, (9, 10 + 2 * n), 2, name, LIGHT, BROWN);
    }
    size += screen(rom, s, "SKILL", &page);
    let mut faces = Vec::new();
    for n in 0..4 {
        let mut face = Page::new(BROWN);
        face.art(game, (0, 0), Some(art.skills + n), true);
        faces.extend(face.patch((0, 0), (3, 4)));
    }
    let at = rom.whole(&faces);
    put(rom, s, "SKILLFACES", at);

    // Options.
    let mut page = panel(game, &art, fonts, None, "Sound");
    window(&mut page, (5, 7), (30, 11));
    for (i, line) in ["Sound effects", "Music", "Back"].iter().enumerate() {
        page.text(big, (10, 8 + 3 * i), 2, line, LIGHT, BROWN);
    }
    size += screen(rom, s, "OPTIONS", &page);

    // Controls: nothing to choose.
    let mut page = panel(game, &art, fonts, Some(23), "Controls");
    window(&mut page, (1, 6), (38, 17));
    let help = [
        ("Joystick, port 2", ""), ("left, right", "turn"), ("up, down", "walk"), ("fire", "shoot, open, use"),
        ("Mouse, port 1", ""), ("moved", "turn and walk"), ("left, right button", "shoot, open"),
        ("Keyboard", ""), ("Space", "open and use"), ("1 2 3 4", "knife to chain gun"), ("Run/Stop", "this menu"),
    ];
    for (i, (keys, what)) in help.iter().enumerate() {
        let row = 7 + i + usize::from(i >= 4) + usize::from(i >= 7);
        if what.is_empty() {
            page.text(small, (3, row), 1, keys, YELLOW, BROWN);
        } else {
            page.text(small, (5, row), 1, keys, WHITE, BROWN);
            page.text(small, (22, row), 1, what, LIGHT, BROWN);
        }
    }
    page.centred(small, 23, 1, "Joystick alone: hold fire 3 seconds for the menu", BLACK, RED);
    size += screen(rom, s, "CONTROLS", &page);

    // Load and save.
    for (name, number, words) in [("LOAD", 25, "Load Game"), ("SAVE", 26, "Save Game")] {
        let mut page = panel(game, &art, fonts, Some(number), words);
        window(&mut page, (5, 8), (30, 9));
        size += screen(rom, s, name, &page);
    }

    // High scores: the names and numbers are drawn there.
    let mut page = panel(game, &art, fonts, None, "");
    page.fill((0, 0), (W, 56), BLACK);
    page.art(game, (48, 0), art.scores, false);
    for (column, label) in [(3, "Name"), (20, "Level"), (30, "Score")] {
        page.text(small, (column, 8), 1, label, YELLOW, RED);
    }
    size += screen(rom, s, "SCORES", &page);

    // Between floors. The numbers are cells of two by two, drawn there.
    let letters = |page: &mut Page, (column, row): (usize, usize), text: &str| {
        let mut x = column * 8;
        for ch in text.chars() {
            let glyph = art.tally_glyph(ch);
            page.picture(game, (x, row * 8), glyph);
            x += glyph.and_then(|g| game.graphics.picture(g)).map_or(16, |p| p.width);
        }
    };
    let mut page = Page::new(TEAL);
    page.art(game, (0, 16), Some(art.numbered(40)), false);
    letters(&mut page, (14, 2), "FLOOR");
    letters(&mut page, (14, 4), "COMPLETED");
    letters(&mut page, (14, 7), "BONUS");
    letters(&mut page, (16, 10), "TIME");
    letters(&mut page, (18, 12), "PAR");
    letters(&mut page, (9, 15), "KILL RATIO");
    letters(&mut page, (5, 17), "SECRET RATIO");
    letters(&mut page, (1, 19), "TREASURE RATIO");
    size += screen(rom, s, "TALLY", &page);

    let mut page = Page::new(TEAL);
    page.art(game, (0, 16), Some(art.numbered(40)), false);
    letters(&mut page, (14, 2), "SECRET FLOOR");
    letters(&mut page, (16, 4), "COMPLETED!");
    letters(&mut page, (8, 16), "15000 BONUS!");
    size += screen(rom, s, "SECRET", &page);

    let mut page = Page::new(TEAL);
    page.art(game, (8, 8), Some(art.numbered(82)), false);
    letters(&mut page, (18, 2), "YOU WIN!");
    letters(&mut page, (18, 7), "SCORE");
    size += screen(rom, s, "VICTORY", &page);

    // The big letters' digits: 0 to 9, a colon and a percent sign, two by two cells.
    let mut digits = Vec::new();
    for ch in "0123456789:%".chars() {
        let mut one = Page::new(TEAL);
        one.picture(game, (0, 0), art.tally_glyph(ch));
        digits.extend(one.patch((0, 0), (2, 2)));
    }
    let at = rom.whole(&digits);
    put(rom, s, "BIGDIGITS", at);

    // The easiest one's dummy has a yellow knob, in cells whose two colours are the dummy's white and the skin: it is a
    // sprite over the face, the yellow dots of the face's picture from row DUMMY_TOP down.
    const DUMMY_TOP: usize = 11;
    let mut dummy = [0u8; 64];
    if let Some(picture) = game.graphics.picture(art.skills) {
        let palette = wolf3d_palette();
        for (i, &p) in picture.pixels.iter().enumerate() {
            let (x, y) = (i % picture.width, i / picture.width);
            let [r, g, b, _] = palette[usize::from(p)];
            if x < 24 && (DUMMY_TOP..DUMMY_TOP + 21).contains(&y) && r > 150 && g >= r - r / 8 && b < r / 2 {
                dummy[(y - DUMMY_TOP) * 3 + x / 8] |= 0x80 >> (x % 8);
            }
        }
    }
    let _ = writeln!(s, "DUMMY_TOP = {DUMMY_TOP}");

    // The gun that points at a line, as one sprite of 24 by 21.
    let mut sprite = [0u8; 64];
    if let Some(picture) = game.graphics.picture(art.cursor) {
        let palette = wolf3d_palette();
        // Its ground is the menu's red.
        let ground = picture.pixels[0];
        for (i, &p) in picture.pixels.iter().enumerate() {
            let (x, y) = (i % picture.width, i / picture.width);
            let [r, g, b, _] = palette[usize::from(p)];
            if p != ground && p != 255 && x < 24 && y < 21 && colour([r.into(), g.into(), b.into()]) != BLACK {
                sprite[y * 3 + x / 8] |= 0x80 >> (x % 8);
            }
        }
    }
    let at = rom.whole(&[sprite, dummy].concat()); // the dummy's knob goes along: asm/front.s takes both
    put(rom, s, "CURSOR", at);

    // Letters for what is typed and counted: space to underscore, eight by eight.
    let mut letters = Vec::new();
    for code in 32u8..96 {
        let mut one = Page::new(BLACK);
        let ch = char::from(code);
        if let Some(glyph) = small.glyph(ch) {
            for (i, &set) in glyph.ink.iter().enumerate() {
                let (x, y) = (i % glyph.width, i / glyph.width);
                let skip = small.height.saturating_sub(8) / 2;
                if set != 0 && x < 8 && y >= skip && y - skip < 8 {
                    one.dots[(y - skip) * W + x] = WHITE;
                }
            }
        }
        let cell: [u8; 64] = std::array::from_fn(|i| one.dots[(i / 8) * W + i % 8]);
        letters.extend(dots(&cell, WHITE, BLACK));
    }
    let at = rom.whole(&letters);
    put(rom, s, "LETTERS", at);
    Ok(size + faces.len() + digits.len() + letters.len() + 128)
}

#[cfg(test)]
mod tests {
    use super::pack;

    #[test]
    fn packing_loses_nothing() {
        let mut bytes: Vec<u8> = (0..600).map(|i| (i % 7) as u8).collect();
        bytes.extend([5; 1000]);
        bytes.extend([1, 1, 2, 2, 3]);
        let packed = pack(&bytes);
        let (mut out, mut at) = (Vec::new(), 0);
        while packed[at] != 0 {
            let n = usize::from(packed[at]);
            if n < 128 {
                out.extend(&packed[at + 1..at + 1 + n]);
                at += 1 + n;
            } else {
                out.extend(std::iter::repeat_n(packed[at + 1], n - 126));
                at += 2;
            }
        }
        assert_eq!(out, bytes);
    }
}
