//! The status bar and the weapons in the player's hand, from the game's own pictures.
//!
//! The bar is 320 by 40 dots, which is the five character rows under the view: a high resolution bitmap with two
//! colours to a cell. The weapons are multicolour sprites stretched both ways, so one of their dots covers 4 by 2 of
//! the screen.

use std::error::Error;
use std::fmt::Write as _;

use wolf_core::data::WolfData;
use wolf_core::palette::wolf3d_palette;

use crate::{bytes, colour};

/// The colours of the video chip.
const C64: [[i32; 3]; 16] = [
    [0, 0, 0], [255, 255, 255], [104, 55, 43], [112, 164, 178], [111, 61, 134], [88, 141, 67], [53, 40, 121], [184, 199, 111],
    [111, 79, 37], [67, 57, 0], [154, 103, 89], [68, 68, 68], [108, 108, 108], [154, 210, 132], [108, 94, 181], [149, 149, 149],
];

fn apart(a: u8, b: u8) -> i32 {
    (0..3).map(|c| (C64[usize::from(a)][c] - C64[usize::from(b)][c]).pow(2)).sum()
}

/// A picture as C64 colours.
struct Canvas {
    width: usize,
    colours: Vec<u8>,
}

impl Canvas {
    fn of(game: &WolfData, number: usize) -> Result<Self, Box<dyn Error>> {
        let palette = wolf3d_palette();
        let picture = game.graphics.picture(number).ok_or("a picture of the status bar is missing")?;
        let colours = picture.pixels.iter().map(|&p| {
            let [r, g, b, _] = palette[usize::from(p)];
            colour([r.into(), g.into(), b.into()])
        });
        Ok(Self { width: picture.width, colours: colours.collect() })
    }

    fn put(&mut self, other: &Canvas, left: usize, top: usize) {
        for (i, &c) in other.colours.iter().enumerate() {
            self.colours[(top + i / other.width) * self.width + left + i % other.width] = c;
        }
    }

    fn cell(&self, column: usize, row: usize) -> [u8; 64] {
        std::array::from_fn(|i| self.colours[(row * 8 + i / 8) * self.width + column * 8 + i % 8])
    }
}

/// Eight bytes of bitmap for a cell with the two colours given; a set bit is the foreground.
pub fn dots(cell: &[u8; 64], fore: u8, back: u8) -> [u8; 8] {
    std::array::from_fn(|y| (0..8).fold(0, |byte, x| byte | u8::from(apart(cell[y * 8 + x], fore) < apart(cell[y * 8 + x], back)) << (7 - x)))
}

/// The two colours that lose the least of a cell, and its bitmap.
pub fn best(cell: &[u8; 64]) -> ([u8; 8], u8) {
    let mut chosen = (i32::MAX, 0, 0);
    for fore in 0..16 {
        for back in 0..fore + 1 {
            let lost = cell.iter().map(|&c| apart(c, fore).min(apart(c, back))).sum::<i32>();
            if lost < chosen.0 {
                chosen = (lost, fore, back);
            }
        }
    }
    let (_, fore, back) = chosen;
    (dots(cell, fore, back), fore << 4 | back)
}

/// Cells of a canvas, row by row: their bitmap and then their colours.
fn cells(canvas: &Canvas, columns: std::ops::Range<usize>, rows: std::ops::Range<usize>) -> (Vec<u8>, Vec<u8>) {
    let mut bitmap = Vec::new();
    let mut colours = Vec::new();
    for row in rows {
        for column in columns.clone() {
            let (eight, colour) = best(&canvas.cell(column, row));
            bitmap.extend(eight);
            colours.push(colour);
        }
    }
    (bitmap, colours)
}

/// The status bar's pictures: the parts that stay in memory are text for the assembler, the rest goes to the cartridge.
pub struct Bar {
    pub bitmap: Vec<u8>,
    /// Faces for seven bands of health and death: 3 by 5 cells, bitmap and then colours.
    pub faces: Vec<u8>,
    /// Knife, pistol, machine gun and chain gun: 6 by 3 cells.
    pub icons: Vec<u8>,
    /// The two places for keys, for none, gold, silver and both: 2 by 5 cells.
    pub keys: Vec<u8>,
    /// For the checks on the PC.
    pub check: Vec<u8>,
}

pub fn status_bar(game: &WolfData, s: &mut String) -> Result<Bar, Box<dyn Error>> {
    let hud = game.graphics.hud.as_ref().ok_or("no status bar in the game files (VGAGRAPH)")?;
    let mut bar = Canvas::of(game, hud.status_bar)?;
    if (bar.width, bar.colours.len()) != (320, 320 * 40) {
        return Err("the status bar is not 320 by 40".into());
    }
    for place in 0..2 {
        bar.put(&Canvas::of(game, hud.keys)?, 240, 4 + 16 * place);
    }
    bar.put(&Canvas::of(game, hud.faces)?, 136, 4);
    bar.put(&Canvas::of(game, hud.weapons + 1)?, 256, 8);
    // The digits keep one pair of colours, so that any of them can stand anywhere.
    let digits: Vec<Canvas> = (0..11).map(|n| Canvas::of(game, hud.digits + n)).collect::<Result<_, _>>()?;
    let mut counts = [0; 16];
    for &c in &digits[0].colours {
        counts[usize::from(c)] += 1;
    }
    let back = (0..16).max_by_key(|&c| counts[c]).unwrap_or(0) as u8;
    let mut counts = [0; 16];
    for &c in digits[1..].iter().flat_map(|d| &d.colours).filter(|&&c| c != back) {
        counts[usize::from(c)] += 1;
    }
    let fore = (0..16).max_by_key(|&c| counts[c]).unwrap_or(1) as u8;
    let (bitmap, mut colours) = cells(&bar, 0..40, 0..5);
    for (right, places) in [(32, 3), (96, 7), (120, 2), (192, 3), (232, 3)] {
        for column in right / 8 - places..right / 8 {
            for row in 2..4 {
                colours[row * 40 + column] = fore << 4 | back;
            }
        }
    }
    s.push_str(".segment \"TABLES\"\n");
    bytes(s, "hud_colours", &colours);
    // Blank, then 0 to 9: sixteen bytes each.
    let mut glyphs = Vec::new();
    for digit in &digits {
        for row in 0..2 {
            glyphs.extend(dots(&digit.cell(0, row), fore, back));
        }
    }
    bytes(s, "hud_digits", &glyphs);
    let patch = |picture: usize, left: usize, top: usize, columns: std::ops::Range<usize>, rows: std::ops::Range<usize>| -> Result<Vec<u8>, Box<dyn Error>> {
        let mut canvas = Canvas { width: bar.width, colours: bar.colours.clone() };
        canvas.put(&Canvas::of(game, picture)?, left, top);
        let (mut bitmap, colours) = cells(&canvas, columns, rows);
        bitmap.extend(colours);
        Ok(bitmap)
    };
    let mut faces = Vec::new();
    for face in [0, 3, 6, 9, 12, 15, 18, 21] {
        faces.extend(patch(hud.faces + face, 136, 4, 17..20, 0..5)?);
    }
    let mut icons = Vec::new();
    for weapon in [0, 1, 2, 3] {
        icons.extend(patch(hud.weapons + weapon, 256, 8, 32..38, 1..4)?);
    }
    let mut keys = Vec::new();
    for held in 0..4 {
        let mut canvas = Canvas { width: bar.width, colours: bar.colours.clone() };
        canvas.put(&Canvas::of(game, hud.keys + usize::from(held & 1 != 0))?, 240, 4);
        canvas.put(&Canvas::of(game, hud.keys + 2 * usize::from(held & 2 != 0))?, 240, 20);
        let (bitmap, colours) = cells(&canvas, 30..32, 0..5);
        keys.extend(bitmap);
        keys.extend(colours);
    }
    let check = [bitmap.clone(), colours, glyphs].concat();
    Ok(Bar { bitmap, faces, icons, keys, check })
}

/// The weapons' pictures as sprites: idle and four of firing for the knife, the pistol, the machine gun and the
/// chain gun. Returns the sprites of all twenty pictures and, as text, what stays in memory.
pub fn weapons(game: &WolfData, s: &mut String) -> Result<Vec<u8>, Box<dyn Error>> {
    let definition = game.definition.as_ref().ok_or("no game definition")?;
    // The view is 320 by 160 dots; a weapon picture of 64 texels is as high as the view and stands in its middle.
    const ZOOM: f64 = 2.5;
    let mut frames = Vec::new();
    for number in [0, 1, 2, 3] {
        let weapon = definition.weapons.get(&number).ok_or("weapon missing")?;
        let pages = weapon.idle_page.into_iter().chain(weapon.fire_frames.iter().map(|f| f.page));
        for page in pages {
            frames.push(game.vswap.page(page).ok_or("weapon picture missing")?);
        }
    }
    if frames.len() != 20 {
        return Err("a weapon should have one idle and four firing pictures".into());
    }
    // The texel under a dot of the view, as a C64 colour.
    let at = |frame: &wolf_core::vswap::PixelPage, x: f64, y: f64| -> Option<u8> {
        let (u, v) = ((x - 80.0) / ZOOM, y / ZOOM);
        let size = frame.size as f64;
        if !(0.0..64.0).contains(&u) || !(0.0..64.0).contains(&v) {
            return None;
        }
        let i = ((v * size / 64.0) as usize * frame.size + (u * size / 64.0) as usize) * 4;
        (frame.rgba[i + 3] > 127).then(|| colour([frame.rgba[i].into(), frame.rgba[i + 1].into(), frame.rgba[i + 2].into()]))
    };
    let (mut left, mut right, mut top) = (320usize, 0usize, 160usize);
    // The box the pistol and the machine gun need, so that no more sprites are fetched than they ask for: each costs
    // the processor time on every line it covers. Cut off is what the knife and the chain gun's flash have beyond it:
    // the whole flash would take nine sprites, and the chip has eight.
    for frame in &frames[5..15] {
        for y in (1..160).step_by(2) {
            for x in (2..320).step_by(4) {
                if at(frame, x as f64, y as f64).is_some() {
                    (left, right, top) = (left.min(x - 2), right.max(x + 2), top.min(y - 1));
                }
            }
        }
    }
    // Black for the outlines and dark grey for the metal are shared; every row of sprites of every picture has a
    // colour of its own, which the hand and the flash need.
    let cost = |counts: &[usize; 16], colours: &[u8]| (0..16u8).map(|c| counts[usize::from(c)] as i64 * colours.iter().map(|&k| i64::from(apart(c, k))).min().unwrap_or(0)).sum::<i64>();
    let shared = 11u8;
    let columns = (right - left).div_ceil(48);
    let rows = (160 - top).div_ceil(42);
    if columns * rows > 8 {
        return Err("the weapons need more than eight sprites".into());
    }
    let left = (left + right) / 2 - columns * 24;
    let top = 160 - rows * 42;
    let mut data = Vec::new();
    let mut own = Vec::new();
    for frame in &frames {
        for row in 0..rows {
            let mut counts = [0usize; 16];
            for y in (top + row * 42 + 1..top + row * 42 + 42).step_by(2) {
                for x in (left + 2..left + columns * 48).step_by(4) {
                    if let Some(c) = at(frame, x as f64, y as f64) {
                        counts[usize::from(c)] += 1;
                    }
                }
            }
            // A hand is a hand even where the sleeve beside it covers more.
            let third = if (counts[8] + counts[10]) * 10 > counts.iter().sum::<usize>() {
                10
            } else {
                (1..16u8).filter(|&c| c != shared).min_by_key(|&c| cost(&counts, &[0, shared, c])).unwrap_or(1)
            };
            for column in 0..columns {
                let dot = |x: usize, y: usize| at(frame, (left + column * 48 + x * 4 + 2) as f64, (top + row * 42 + y * 2 + 1) as f64);
                own.push(third);
                let chosen = [0, third, shared];
                let mut sprite = [0u8; 64];
                for y in 0..21 {
                    for x in 0..12 {
                        let Some(c) = dot(x, y) else { continue };
                        // %01 the first shared colour, %10 the sprite's own, %11 the second shared one.
                        // A grey sleeve must not turn pink for being as light as the hand.
                        let grey = |k: u8| matches!(k, 0 | 1 | 11 | 12 | 15);
                        let nearest = (0..3).min_by_key(|&i| apart(c, chosen[i]) + if grey(c) && !grey(chosen[i]) { 40_000 } else { 0 }).unwrap_or(0);
                        sprite[y * 3 + x / 4] |= [1u8, 2, 3][nearest] << (6 - 2 * (x % 4));
                    }
                }
                data.extend(sprite);
            }
        }
    }
    let _ = writeln!(s, "GUN_SPRITES = {}\nGUN_COLUMNS = {columns}\nGUN_X = {}\nGUN_Y = {}", columns * rows, 24 + left, 50 + top);
    let _ = writeln!(s, "GUN_SHARED1 = 0\nGUN_SHARED2 = {shared}");
    s.push_str(".segment \"TABLES\"\n");
    bytes(s, "gun_own", &own);
    Ok(data)
}
