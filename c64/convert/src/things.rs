//! What stands and lies on a floor: its places, what it gives, and its pictures.
//!
//! A picture is one of the game's 64 by 64 sprites at half the size, in the video chip's sixteen colours, cut down to
//! what is not transparent: four bytes (left, top, width, height) and then one column after another, two rows to a
//! byte with the upper one in the high nibble.

use std::collections::BTreeMap;
use std::error::Error;

use wolf_core::data::WolfData;
use wolf_core::world::{ItemKind, World};

use crate::colour;
use crate::rom::{At, Rom};

/// The one colour of the chip that no picture may use: it stands for "nothing here".
pub const CLEAR: u8 = 4;
/// Texels of a picture for a tile. The sprites have 64; a column of the C64 program holds this many.
pub const TEXELS: usize = 24;
/// The sprite page that stands for a thing without a picture.
pub const NOTHING: usize = usize::MAX;
/// The pages of what the dead drop, and of the machine gun and the gold key.
pub const CLIP_PAGE: usize = 134;
pub const GUN_PAGE: usize = 135;
pub const KEY_PAGE: usize = 128;

/// Every picture of the whole game, each once in the cartridge.
#[derive(Default)]
pub struct Library {
    placed: BTreeMap<usize, (At, Vec<u8>)>,
    pub bytes: usize,
}

impl Library {
    fn of(&mut self, game: &WolfData, rom: &mut Rom, page: usize) -> Result<&(At, Vec<u8>), Box<dyn Error>> {
        if !self.placed.contains_key(&page) {
            let bytes = if page == NOTHING { vec![0, 0, 1, 1, CLEAR << 4 | CLEAR] } else { picture(game, page)? };
            self.bytes += bytes.len();
            let at = rom.whole(&bytes);
            self.placed.insert(page, (at, bytes));
        }
        Ok(&self.placed[&page])
    }

    pub fn count(&self) -> usize {
        self.placed.len()
    }
}

/// The pictures one floor uses, numbered for it.
#[derive(Default)]
pub struct Pictures {
    pages: Vec<usize>,
    pub places: Vec<At>,
    pub bytes: Vec<Vec<u8>>,
}

impl Pictures {
    /// The number on this floor of the picture of a sprite page.
    pub fn of(&mut self, game: &WolfData, library: &mut Library, rom: &mut Rom, page: usize) -> Result<u8, Box<dyn Error>> {
        if let Some(number) = self.pages.iter().position(|&p| p == page) {
            return Ok(number as u8);
        }
        if self.pages.len() >= 255 {
            return Err("more than 255 pictures on a floor".into());
        }
        let (at, bytes) = library.of(game, rom, page)?;
        self.places.push(*at);
        self.bytes.push(bytes.clone());
        self.pages.push(page);
        Ok((self.pages.len() - 1) as u8)
    }
}

fn picture(game: &WolfData, page: usize) -> Result<Vec<u8>, Box<dyn Error>> {
    let sprite = game.vswap.page(page).ok_or("a sprite is missing")?;
    let size = sprite.size;
    let mut small = [[CLEAR; TEXELS]; TEXELS];
    for (y, row) in small.iter_mut().enumerate() {
        for (x, dot) in row.iter_mut().enumerate() {
            let (mut sum, mut solid) = ([0i32; 3], 0);
            let (rows, columns) = (y * size / TEXELS..(y + 1) * size / TEXELS, x * size / TEXELS..(x + 1) * size / TEXELS);
            let dots = rows.len() * columns.len();
            for v in rows {
                for u in columns.clone() {
                    let at = (v * size + u) * 4;
                    if sprite.rgba[at + 3] > 127 {
                        solid += 1;
                        for (c, total) in sum.iter_mut().enumerate() {
                            *total += i32::from(sprite.rgba[at + c]);
                        }
                    }
                }
            }
            if solid * 2 >= dots {
                let mean = sum.map(|total| total / solid as i32);
                let chosen = colour(mean);
                crate::gamepal::tally(chosen, mean.map(|c| c as u8), 0.25);
                *dot = if chosen == CLEAR { 2 } else { chosen };
            }
        }
    }
    let used_x: Vec<usize> = (0..TEXELS).filter(|&x| (0..TEXELS).any(|y| small[y][x] != CLEAR)).collect();
    let used_y: Vec<usize> = (0..TEXELS).filter(|&y| small[y].iter().any(|&c| c != CLEAR)).collect();
    let (Some(&left), Some(&right), Some(&top), Some(&bottom)) = (used_x.first(), used_x.last(), used_y.first(), used_y.last()) else {
        return Ok(vec![0, 0, 1, 1, CLEAR << 4 | CLEAR]);
    };
    let (width, height) = (right - left + 1, bottom - top + 1);
    let mut out = vec![left as u8, top as u8, width as u8, height as u8];
    for x in left..=right {
        for y in (top..=bottom).step_by(2) {
            let lower = if y < bottom { small[y + 1][x] } else { CLEAR };
            out.push(small[y][x] << 4 | lower);
        }
    }
    Ok(out)
}

/// What a thing gives: the numbers the program knows.
fn gives(kind: &ItemKind) -> Result<u8, Box<dyn Error>> {
    Ok(match kind {
        ItemKind::Health { amount: 4, below: 100 } => 1,
        ItemKind::Health { amount: 10, below: 100 } => 2,
        ItemKind::Health { amount: 25, below: 100 } => 3,
        ItemKind::Ammo { amount: 8, .. } => 4,
        ItemKind::Ammo { amount: 4, .. } => 5,
        ItemKind::Weapon(2) => 6,
        ItemKind::Treasure(100) => 7,
        ItemKind::Treasure(500) => 8,
        ItemKind::Treasure(1000) => 9,
        ItemKind::Treasure(5000) => 10,
        ItemKind::Life { .. } => 11,
        ItemKind::Key(wolf_core::world::Key::Gold) => 12,
        ItemKind::Key(wolf_core::world::Key::Silver) => 13,
        ItemKind::Exit(_) => 14,
        ItemKind::Weapon(3) => 15,
        ItemKind::Health { amount: 1, below: 12 } => 16,
        other => return Err(format!("a thing the program does not know: {other:?}").into()),
    })
}

pub struct Things {
    /// Column, row, picture, what it gives; row by row.
    pub list: Vec<[u8; 4]>,
    pub blocking: Vec<(i32, i32)>,
}

pub fn things(game: &WolfData, world: &World, library: &mut Library, pictures: &mut Pictures, rom: &mut Rom) -> Result<Things, Box<dyn Error>> {
    let mut list = Vec::new();
    let mut blocking = Vec::new();
    for fixture in &world.fixtures {
        let (x, z) = fixture.position.tile();
        list.push([x as u8, z as u8, pictures.of(game, library, rom, fixture.page)?, 0]);
        if fixture.blocking {
            blocking.push((x, z));
        }
    }
    for item in &world.items {
        let (x, z) = item.position.tile();
        list.push([x as u8, z as u8, pictures.of(game, library, rom, item.page.unwrap_or(NOTHING))?, gives(&item.kind)?]);
    }
    // Row by row, so that those near the player lie together.
    list.sort_by_key(|t| (t[1], t[0]));
    if list.len() > 512 {
        return Err("more than 512 things on a floor".into());
    }
    Ok(Things { list, blocking })
}
