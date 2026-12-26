//! What stands and lies on the floor: its places, what it gives, and its pictures.
//!
//! A picture is one of the game's 64 by 64 sprites at half the size, in the video chip's sixteen colours, cut down to
//! what is not transparent: four bytes (left, top, width, height) and then one column after another, two rows to a
//! byte with the upper one in the high nibble.

use std::error::Error;
use std::fmt::Write as _;

use wolf_core::data::WolfData;
use wolf_core::world::{ItemKind, World};

use crate::{bytes, colour};

/// The one colour of the chip that no picture may use: it stands for "nothing here".
pub const CLEAR: u8 = 4;
/// Where pictures may lie once the program has started, and the size of each place.
pub const PLACES: [(u16, usize); 3] = [(0x5200, 0x0600), (0xd000, 0x1000), (0xf500, 0x0af0)];
/// Texels of a picture for a tile. The sprites have 64; memory allows no more than this.
pub const TEXELS: usize = 24;

pub struct Pictures {
    /// The pages taken so far, and each one's bytes.
    taken: Vec<(usize, Vec<u8>)>,
}

impl Pictures {
    pub fn new() -> Self {
        Self { taken: Vec::new() }
    }

    /// The number of the picture of a sprite page.
    pub fn of(&mut self, game: &WolfData, page: usize) -> Result<u8, Box<dyn Error>> {
        if let Some(number) = self.taken.iter().position(|t| t.0 == page) {
            return Ok(number as u8);
        }
        self.taken.push((page, picture(game, page)?));
        Ok(u8::try_from(self.taken.len() - 1)?)
    }

    /// The pictures' bytes as lists of numbers, for the checks on the PC.
    pub fn list(&self) -> String {
        let each: Vec<String> = self.taken.iter().map(|t| format!("{:?}", t.1)).collect();
        each.join(", ")
    }

    /// The pictures spread over the places, and the table of where each begins.
    pub fn write(&self, s: &mut String) -> Result<(), Box<dyn Error>> {
        let mut free: Vec<usize> = PLACES.iter().map(|p| p.1).collect();
        let mut held: Vec<Vec<usize>> = vec![Vec::new(); PLACES.len()];
        let mut order: Vec<usize> = (0..self.taken.len()).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(self.taken[i].1.len()));
        let total: usize = self.taken.iter().map(|t| t.1.len()).sum();
        for i in order {
            let size = self.taken[i].1.len();
            let place = free.iter().position(|&f| f >= size).ok_or_else(|| format!("{total} bytes of pictures do not fit"))?;
            free[place] -= size;
            held[place].push(i);
        }
        println!("{} pictures, {total} bytes; free in their places: {free:?}", self.taken.len());
        for (place, list) in held.iter().enumerate() {
            let segment = place + 1;
            let _ = writeln!(s, ".segment \"PICS{segment}\"");
            if list.is_empty() {
                bytes(s, &format!("pics{segment}_none"), &[0]);
            }
            for &i in list {
                bytes(s, &format!("picture{i}"), &self.taken[i].1);
            }
        }
        let _ = writeln!(s, "PICTURES = {}", self.taken.len());
        s.push_str(".segment \"TABLES\"\n");
        // How far a column or row lies from the middle of a picture, 256 to the tile.
        let off: Vec<u8> = (0..=TEXELS).map(|n| ((n * 256 + TEXELS / 2) / TEXELS).min(255) as u8).collect();
        bytes(s, "texel_off", &off);
        for (name, part) in [("lo", "<"), ("hi", ">")] {
            let list: Vec<String> = (0..self.taken.len()).map(|i| format!("{part}picture{i}")).collect();
            let _ = writeln!(s, "picture_{name}:\n    .byte {}", list.join(","));
        }
        Ok(())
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
                let chosen = colour(sum.map(|total| total / solid as i32));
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
        other => return Err(format!("floor 1 holds a thing the program does not know: {other:?}").into()),
    })
}

/// The floor's things as tables, and the tiles the blocking ones stand on.
pub fn write(game: &WolfData, world: &World, pictures: &mut Pictures, s: &mut String) -> Result<(Vec<(i32, i32)>, String), Box<dyn Error>> {
    let mut things = Vec::new();
    let mut blocking = Vec::new();
    for fixture in &world.fixtures {
        let tile = fixture.position.tile();
        things.push((tile, pictures.of(game, fixture.page)?, 0));
        if fixture.blocking {
            blocking.push(tile);
        }
    }
    for item in &world.items {
        let Some(page) = item.page else { continue };
        things.push((item.position.tile(), pictures.of(game, page)?, gives(&item.kind)?));
    }
    // Row by row, so that those near the player lie together.
    things.sort_by_key(|&((x, z), ..)| (z, x));
    // Room for what the dead drop.
    const DROPS: usize = 24;
    if things.len() + DROPS > 255 {
        return Err("too many things".into());
    }
    println!("{} things, {} of them blocking", things.len(), blocking.len());
    let _ = writeln!(s, "THINGS = {}\nDROPS = {DROPS}", things.len());
    s.push_str(".segment \"TABLES\"\n");
    bytes(s, "thing_x0", &things.iter().map(|t| t.0.0 as u8).collect::<Vec<_>>());
    bytes(s, "thing_z0", &things.iter().map(|t| t.0.1 as u8).collect::<Vec<_>>());
    bytes(s, "thing_pic0", &things.iter().map(|t| t.1).collect::<Vec<_>>());
    bytes(s, "thing_give0", &things.iter().map(|t| t.2).collect::<Vec<_>>());
    let list: Vec<String> = things.iter().map(|&((x, z), picture, give)| format!("[{x}, {z}, {picture}, {give}]")).collect();
    Ok((blocking, list.join(", ")))
}
