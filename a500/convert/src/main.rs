//! Turns the user's own game files into what the A500 program holds: one floor, its wall textures and pictures in
//! the machine's colours, the status bar, the pistol as hardware sprites, sampled sounds and the caster's tables.
//! Writes `data.bin` (big-endian) and `data.h` with its offsets. Both hold game data and stay on this computer.
//!
//! wolf-a500-convert <game data folder> <build folder> [floor]

use std::collections::BTreeMap;
use std::error::Error;
use std::f64::consts::TAU;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use wolf_core::data::{self, Files, WolfData};
use wolf_core::palette::wolf3d_palette;
use wolf_core::rng::Rng;
use wolf_core::world::{EnemyKind, ItemKind, Key, Lock, World};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const SKILL: u8 = 2;
/// Screen geometry, shared with the program through data.h.
const COLUMNS: usize = 64;
const ROWS: usize = 72;
/// Wall height in rows (of two lines) one tile away.
const SCALE: f64 = 84.0;
const TAN_HALF: f64 = 0.75;
/// Texels a side of walls and pictures.
const TEX: usize = 32;
/// Where the view and the display window lie, in the chip's beam coordinates.
const DIW_X: usize = 0x81;
const DIW_Y: usize = 0x34;
const VIEW_BOTTOM: usize = 152;
const BORDER: u16 = 0x0133;

/// Wall heights in rows for which the program makes a scaler.
fn heights() -> Vec<usize> {
    let mut list: Vec<usize> = (1..=36).map(|i| i * 2).collect();
    list.extend([80, 88, 96, 108, 120, 136, 156, 180, 208, 244, 288, 340, 400]);
    list
}

type Rgb = [i32; 3];

fn rgb_of(index: u8) -> Rgb {
    let [r, g, b, _] = wolf3d_palette()[usize::from(index)];
    [r.into(), g.into(), b.into()]
}

/// The nearest of the OCS's 4096 colours.
fn to12(c: Rgb) -> u16 {
    let n = |v: i32| ((v + 8) / 17).clamp(0, 15) as u16;
    n(c[0]) << 8 | n(c[1]) << 4 | n(c[2])
}

fn from12(c: u16) -> Rgb {
    [i32::from(c >> 8) * 17, i32::from(c >> 4 & 15) * 17, i32::from(c & 15) * 17]
}

fn apart(a: Rgb, b: Rgb) -> i64 {
    let d = |i: usize| i64::from(a[i] - b[i]);
    3 * d(0) * d(0) + 6 * d(1) * d(1) + d(2) * d(2)
}

/// `count` colours of the OCS that serve the samples best (weighted k-means).
fn palette(samples: &[Rgb], count: usize) -> Vec<u16> {
    let mut weights: BTreeMap<u16, i64> = BTreeMap::new();
    for &s in samples {
        *weights.entry(to12(s)).or_default() += 1;
    }
    let colours: Vec<(Rgb, i64)> = weights.iter().map(|(&c, &w)| (from12(c), w)).collect();
    // Start: the commonest, then always the one that is worst served, with its weight tempered.
    let mut chosen: Vec<Rgb> = vec![colours.iter().max_by_key(|c| c.1).map_or([0; 3], |c| c.0)];
    while chosen.len() < count {
        let next = colours
            .iter()
            .max_by_key(|(c, w)| chosen.iter().map(|&k| apart(*c, k)).min().unwrap_or(0) * (*w as f64).sqrt() as i64)
            .map_or([0; 3], |c| c.0);
        chosen.push(next);
    }
    for _ in 0..24 {
        let mut sums = vec![[0i64; 4]; count];
        for &(c, w) in &colours {
            let k = nearest(&chosen, c);
            for i in 0..3 {
                sums[k][i] += i64::from(c[i]) * w;
            }
            sums[k][3] += w;
        }
        for (k, s) in sums.iter().enumerate() {
            if s[3] > 0 {
                chosen[k] = [(s[0] / s[3]) as i32, (s[1] / s[3]) as i32, (s[2] / s[3]) as i32];
            }
        }
    }
    chosen.into_iter().map(to12).collect()
}

fn nearest(colours: &[Rgb], c: Rgb) -> usize {
    (0..colours.len()).min_by_key(|&i| apart(colours[i], c)).unwrap_or(0)
}

/// A wall page or sprite at 32 by 32 texels, column by column; `None` where nothing is.
fn shrink(game: &WolfData, page: usize) -> Result<Vec<Option<Rgb>>> {
    let picture = game.vswap.page(page).ok_or_else(|| format!("page {page} is missing"))?;
    let size = picture.size;
    let mut out = Vec::with_capacity(TEX * TEX);
    for u in 0..TEX {
        for v in 0..TEX {
            let (mut sum, mut solid, mut dots) = ([0i32; 3], 0, 0);
            for y in v * size / TEX..(v + 1) * size / TEX {
                for x in u * size / TEX..(u + 1) * size / TEX {
                    let at = (y * size + x) * 4;
                    dots += 1;
                    if picture.rgba[at + 3] > 127 {
                        solid += 1;
                        for i in 0..3 {
                            sum[i] += i32::from(picture.rgba[at + i]);
                        }
                    }
                }
            }
            out.push((solid * 2 >= dots && solid > 0).then(|| sum.map(|s| s / solid)));
        }
    }
    Ok(out)
}

/// The four plane bytes of a dot of colour `index`, in the bits of `mask`.
fn planes(index: usize, mask: u8) -> [u8; 4] {
    std::array::from_fn(|p| if index >> p & 1 != 0 { mask } else { 0 })
}

/// An opaque picture as 4 interleaved bitplanes, `width` a multiple of 8.
fn planar(pixels: &[usize], width: usize) -> Vec<u8> {
    let mut out = Vec::new();
    for row in pixels.chunks(width) {
        for plane in 0..4 {
            for byte in row.chunks(8) {
                out.push(byte.iter().enumerate().fold(0, |b, (x, &c)| b | ((c >> plane & 1) as u8) << (7 - x)));
            }
        }
    }
    out
}

/// Two blocks: what goes to the slow memory beside the program, and what goes to chip memory.
struct Out {
    bytes: Vec<u8>,
    chip: Vec<u8>,
    header: String,
}

impl Out {
    fn add(&mut self, name: &str, bytes: &[u8]) {
        if self.bytes.len() % 2 != 0 {
            self.bytes.push(0);
        }
        let _ = writeln!(self.header, "#define D_{name} {}", self.bytes.len());
        self.bytes.extend_from_slice(bytes);
    }
    fn add_chip(&mut self, name: &str, bytes: &[u8]) {
        if self.chip.len() % 2 != 0 {
            self.chip.push(0);
        }
        let _ = writeln!(self.header, "#define C_{name} {}", self.chip.len());
        self.chip.extend_from_slice(bytes);
    }
    fn words(&mut self, name: &str, values: &[u16]) {
        let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_be_bytes()).collect();
        self.add(name, &bytes);
    }
    fn define(&mut self, name: &str, value: impl std::fmt::Display) {
        let _ = writeln!(self.header, "#define {name} {value}");
    }
}

fn gives(kind: &ItemKind) -> u8 {
    match kind {
        ItemKind::Health { amount: 4, .. } => 1,
        ItemKind::Health { amount: 10, .. } => 2,
        ItemKind::Health { amount: 25, .. } => 3,
        ItemKind::Ammo { amount: 8, .. } => 4,
        ItemKind::Ammo { amount: 4, .. } => 5,
        ItemKind::Weapon(2) => 6,
        ItemKind::Treasure(100) => 7,
        ItemKind::Treasure(500) => 8,
        ItemKind::Treasure(1000) => 9,
        ItemKind::Treasure(5000) => 10,
        ItemKind::Life { .. } => 11,
        ItemKind::Key(Key::Gold) => 12,
        ItemKind::Key(Key::Silver) => 13,
        ItemKind::Exit(_) => 14,
        ItemKind::Weapon(3) => 15,
        ItemKind::Health { amount: 1, .. } => 16,
        _ => 0,
    }
}

/// Sixteen directions, 0 east and on through south.
fn sixteenth(x: f64, z: f64) -> u8 {
    ((z.atan2(x) / TAU * 16.0).round() as i32 & 15) as u8
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let (Some(source), Some(build)) = (args.next(), args.next()) else { return Err("usage: wolf-a500-convert <game data folder> <build folder> [floor]".into()) };
    let index: usize = args.next().map_or(Ok(1), |a| a.parse())?;
    let build = PathBuf::from(build);
    let mut files = Files::default();
    for entry in fs::read_dir(&source)? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            files.insert(&entry.file_name().to_string_lossy(), fs::read(entry.path())?);
        }
    }
    let sets = data::available_data_sets(&files);
    let set = sets.iter().find(|s| s.extension == "WL6").or(sets.iter().find(|s| s.extension == "WL1")).ok_or("no WL6 or WL1 files there")?;
    let game = data::load(&files, set)?;
    let map = game.maps.get(index.wrapping_sub(1)).ok_or("no such floor")?.clone();
    if (map.width, map.depth) != (64, 64) {
        return Err("a floor is not 64 by 64".into());
    }
    let definition = game.definition.as_ref().ok_or("no game definition")?;
    let world = World::new(map.clone(), SKILL, Some(Arc::new(definition.clone())), Rng::seeded(1));
    let mut out = Out { bytes: Vec::new(), chip: Vec::new(), header: String::from("/* Generated from the user's game data. Do not commit. */\n") };

    // ---- the map ----------------------------------------------------------------------------
    let doors = &world.doors;
    if doors.len() > 64 {
        return Err("more than 64 doors".into());
    }
    let mut pages: Vec<usize> = Vec::new();
    let mut texture = |page: usize| -> u8 {
        pages.iter().position(|&p| p == page).unwrap_or_else(|| {
            pages.push(page);
            pages.len() - 1
        }) as u8
    };
    let mut cells = vec![0u8; 4096];
    let mut kinds: Vec<u16> = Vec::new();
    for (at, &tile) in map.walls.iter().enumerate() {
        let (x, z) = (at % 64, at / 64);
        let edge = x == 0 || z == 0 || x == 63 || z == 63;
        let tile = if edge && !world.is_wall_tile(tile) { 1 } else { tile };
        if world.is_wall_tile(tile) {
            let kind = kinds.iter().position(|&t| t == tile).unwrap_or_else(|| {
                kinds.push(tile);
                kinds.len() - 1
            });
            cells[at] = kind as u8 + 1;
        } else if let Some(door) = doors.iter().position(|d| d.tile == (x as i32, z as i32)) {
            cells[at] = 128 + door as u8;
        }
    }
    if kinds.len() > 62 {
        return Err("more than 62 kinds of wall".into());
    }
    let mut wall_tex = vec![0u8; 128];
    for (kind, &tile) in kinds.iter().enumerate() {
        let page = (usize::from(tile) - 1) * 2;
        wall_tex[kind + 1] = texture(page); // faces crossed going north or south
        wall_tex[64 + kind + 1] = texture(page + 1); // and going east or west
    }
    let mut door_info = vec![0u8; 64 * 4];
    for (i, door) in doors.iter().enumerate() {
        let lock = match door.lock {
            Lock::Key(Key::Gold) => 1,
            Lock::Key(Key::Silver) => 2,
            Lock::Elevator => 3,
            Lock::None => 0,
        };
        door_info[i * 4..i * 4 + 4].copy_from_slice(&[door.tile.0 as u8, door.tile.1 as u8, u8::from(door.vertical), lock]);
    }
    let mut door_tex = vec![0u8; 64];
    for (i, door) in doors.iter().enumerate() {
        door_tex[i] = texture(door.page + usize::from(door.vertical));
    }
    let jambs = [texture(100), texture(101)];

    // ---- things and actors -------------------------------------------------------------------
    let mut picture_pages: Vec<usize> = Vec::new();
    let mut picture = |page: usize| -> u8 {
        picture_pages.iter().position(|&p| p == page).unwrap_or_else(|| {
            picture_pages.push(page);
            picture_pages.len() - 1
        }) as u8
    };
    let mut things: Vec<[u8; 4]> = Vec::new();
    for fixture in &world.fixtures {
        let (x, z) = fixture.position.tile();
        things.push([x as u8, z as u8, picture(fixture.page), 0]);
        if fixture.blocking && cells[z as usize * 64 + x as usize] == 0 {
            cells[z as usize * 64 + x as usize] = 65;
        }
    }
    for item in &world.items {
        let (x, z) = item.position.tile();
        if let Some(page) = item.page {
            things.push([x as u8, z as u8, picture(page), gives(&item.kind)]);
        }
    }
    let clip = picture(134);

    // Per kind: eight views standing, eight of each of two steps, hurt, three of attacking, three of dying, dead.
    let mut actor_kinds: Vec<String> = Vec::new();
    let mut frames: Vec<u8> = Vec::new();
    let mut facts: Vec<u8> = Vec::new();
    let mut actors: Vec<[u8; 6]> = Vec::new();
    for enemy in &world.enemies {
        let kind = match actor_kinds.iter().position(|k| *k == enemy.actor) {
            Some(kind) => kind,
            None => {
                let profile = &enemy.profile;
                let stand = profile.sprite_page.ok_or("an actor without pictures")?;
                let walk = |step: usize| profile.walk_frames.get(step).map_or(stand, |f| f.page);
                let mut list = Vec::new();
                for base in [stand, walk(0), walk(2)] {
                    list.extend((0..8).map(|view| base + if profile.rotates { view } else { 0 }));
                }
                list.push(profile.pain_frames.first().map_or(stand, |f| f.page));
                list.extend((0..3).map(|i| profile.attack_frames.get(i).or(profile.attack_frames.last()).map_or(stand, |f| f.page)));
                let dead = profile.death_frames.last().map_or(stand, |f| f.page);
                list.extend((0..3).map(|i| profile.death_frames.get(i).map_or(dead, |f| f.page)));
                list.push(dead);
                frames.extend(list.into_iter().map(&mut picture));
                let drop = u8::from(matches!(enemy.kind, EnemyKind::Guard | EnemyKind::Officer | EnemyKind::Mutant | EnemyKind::Ss));
                // health, bites, speed in 256ths of a tile a 50th, patrol speed, score in hundreds, drops
                let pace = |tiles: f64| (tiles * 256.0 / 50.0).round().clamp(1.0, 40.0) as u8;
                facts.extend([enemy.health.clamp(1, 255) as u8, u8::from(enemy.kind == EnemyKind::Dog), pace(enemy.movement_speed), pace(enemy.patrol_speed.unwrap_or(enemy.movement_speed)), (enemy.score() / 100) as u8, drop, 0, 0]);
                actor_kinds.push(enemy.actor.clone());
                actor_kinds.len() - 1
            }
        };
        let (x, z) = enemy.position.tile();
        let face = enemy.facing.map_or(4, |f| sixteenth(f.x, f.z));
        actors.push([x as u8, z as u8, kind as u8, face, u8::from(enemy.patrolling), 0]);
    }
    if actors.len() > 64 {
        actors.truncate(64);
    }
    // Where patrols turn: 0 nothing, else the direction in sixteenths plus one.
    let mut turns = vec![0u8; 4096];
    for (at, code) in map.objects.iter().enumerate() {
        turns[at] = match definition.turns.get(code).map(|n| n.to_uppercase()).as_deref() {
            Some("E") => 1,
            Some("S") => 5,
            Some("W") => 9,
            Some("N") => 13,
            _ => 0,
        };
    }

    // ---- colours of the view -----------------------------------------------------------------
    let walls: Vec<Vec<Option<Rgb>>> = pages.iter().map(|&p| shrink(&game, p)).collect::<Result<_>>()?;
    let pictures: Vec<Vec<Option<Rgb>>> = picture_pages.iter().map(|&p| shrink(&game, p)).collect::<Result<_>>()?;
    let mut samples: Vec<Rgb> = Vec::new();
    for wall in &walls {
        for c in wall.iter().flatten() {
            samples.extend([*c; 3]);
        }
    }
    samples.extend(pictures.iter().flatten().flatten().copied());
    let chosen = palette(&samples, 14);
    let look: Vec<Rgb> = chosen.iter().map(|&c| from12(c)).collect();
    let map_definition = definition.maps.get(&map.number);
    let ceiling = to12(rgb_of(map_definition.and_then(|d| d.ceiling).map_or(29, |c| c as u8)));
    let floor = to12(rgb_of(map_definition.and_then(|d| d.floor).map_or(25, |c| c as u8)));
    let mut view = vec![ceiling];
    view.extend(&chosen);
    view.push(BORDER);
    out.words("VIEWPAL", &view);
    out.define("CEILING_COLOUR", ceiling);
    out.define("FLOOR_COLOUR", floor);

    // Walls: 32 columns of 32 longwords (planes 0 to 3 of one row), three times: left half, right half, both.
    let mut textures = Vec::new();
    for wall in &walls {
        for mask in [0xf0u8, 0x0f, 0xff] {
            for c in wall {
                textures.extend(planes(1 + nearest(&look, c.unwrap_or([0; 3])), mask));
            }
        }
    }
    out.add("TEXTURES", &textures);
    // Pictures: first and past-the-last solid row of each column, then 32 columns of 32 colours, 0 clear.
    let mut stored = Vec::new();
    for picture in &pictures {
        for column in picture.chunks(TEX) {
            let first = column.iter().position(Option::is_some).unwrap_or(TEX);
            let last = column.iter().rposition(Option::is_some).map_or(0, |l| l + 1);
            stored.extend([first as u8, last as u8]);
        }
        stored.extend(picture.iter().map(|c| c.map_or(0, |c| 1 + nearest(&look, c) as u8)));
    }
    out.add_chip("PICTURES", &stored);

    out.add("MAP", &cells);
    out.add("TURNS", &turns);
    out.add("WALLTEX", &wall_tex);
    out.add("DOORS", &door_info);
    out.add("DOORTEX", &door_tex);
    out.add("THINGS", &things.concat());
    out.add("ACTORS", &actors.concat());
    out.add("KINDFRAMES", &frames);
    out.add("KINDFACTS", &facts);
    out.define("DOOR_COUNT", doors.len());
    out.define("THING_COUNT", things.len());
    out.define("ACTOR_COUNT", actors.len());
    out.define("JAMB_NS", jambs[0]);
    out.define("JAMB_EW", jambs[1]);
    out.define("CLIP_PICTURE", clip);
    let yaw = world.spawn.yaw;
    let angle = ((-yaw.cos()).atan2(-yaw.sin()) / TAU * 2048.0).round() as i32 & 2047;
    out.define("START_X", (world.spawn.position.x * 256.0) as u32);
    out.define("START_Z", (world.spawn.position.z * 256.0) as u32);
    out.define("START_ANGLE", angle);

    // ---- tables ------------------------------------------------------------------------------
    let turn = |i: usize| i as f64 / 2048.0 * TAU;
    out.words("SIN", &(0..2048).map(|i| (turn(i).sin() * 16384.0).round() as i16 as u16).collect::<Vec<_>>());
    // Ray length in 256ths for one tile along x.
    let delta: Vec<u16> = (0..2048).map(|i| (256.0 / turn(i).cos().abs().max(1e-9)).round().min(16383.0) as u16).collect();
    out.words("DELTA", &delta);
    let focal = COLUMNS as f64 / 2.0 / TAN_HALF;
    let offsets: Vec<f64> = (0..COLUMNS).map(|i| ((i as f64 + 0.5 - COLUMNS as f64 / 2.0) / focal).atan()).collect();
    out.words("COLANGLE", &offsets.iter().map(|o| (o / TAU * 2048.0).round() as i16 as u16).collect::<Vec<_>>());
    out.words("COLCOS", &offsets.iter().map(|o| (o.cos() * 32767.0).round() as u16).collect::<Vec<_>>());
    let heights = heights();
    let height_of: Vec<u8> = (0..6144)
        .map(|i| {
            let wanted = SCALE / ((i as f64 * 4.0 + 2.0) / 256.0).max(0.15);
            (0..heights.len()).min_by(|&a, &b| (heights[a] as f64 - wanted).abs().total_cmp(&(heights[b] as f64 - wanted).abs())).unwrap_or(0) as u8
        })
        .collect();
    out.add("HEIGHTOF", &height_of);
    out.words("HEIGHTS", &heights.iter().map(|&h| h as u16).collect::<Vec<_>>());
    out.define("HEIGHT_COUNT", heights.len());
    out.define("COLUMNS", COLUMNS);
    out.define("ROWS", ROWS);
    out.define("HEIGHT_SCALE", SCALE as u32);
    out.define("FOCAL_X256", (focal * 256.0).round() as u32);

    // ---- status bar ---------------------------------------------------------------------------
    let hud = game.graphics.hud.as_ref().ok_or("no status bar in VGAGRAPH")?;
    let graphic = |number: usize| game.graphics.picture(number).ok_or("a picture of the status bar is missing");
    let bar = graphic(hud.status_bar)?;
    if (bar.width, bar.height) != (320, 40) {
        return Err("the status bar is not 320 by 40".into());
    }
    let paste = |into: &mut Vec<u8>, width: usize, number: usize, left: usize, top: usize| -> Result<()> {
        let p = graphic(number)?;
        for y in 0..p.height {
            for x in 0..p.width {
                into[(top + y) * width + left + x] = p.pixels[y * p.width + x];
            }
        }
        Ok(())
    };
    let mut whole = bar.pixels.clone();
    paste(&mut whole, 320, hud.weapons + 1, 256, 8)?;
    paste(&mut whole, 320, hud.keys, 240, 4)?;
    paste(&mut whole, 320, hud.keys, 240, 20)?;
    let mut samples: Vec<Rgb> = whole.iter().map(|&p| rgb_of(p)).collect();
    for face in 0..22 {
        samples.extend(graphic(hud.faces + face)?.pixels.iter().map(|&p| rgb_of(p)));
    }
    let mut bar_palette = palette(&samples, 16);
    // Colour 0 is also what shows beside the bar: make the darkest one black and put it there.
    let darkest = (0..16).min_by_key(|&i| from12(bar_palette[i]).iter().map(|&v| v as u32).sum::<u32>()).unwrap();
    bar_palette.swap(0, darkest);
    bar_palette[0] = 0;
    let bar_look: Vec<Rgb> = bar_palette.iter().map(|&c| from12(c)).collect();
    let mapped = |pixels: &[u8]| -> Vec<usize> { pixels.iter().map(|&p| nearest(&bar_look, rgb_of(p))).collect() };
    out.words("BARPAL", &bar_palette);
    out.add("BAR", &planar(&mapped(&whole), 320));
    // Blank and the ten digits, 8 by 16.
    let mut digits = Vec::new();
    for n in 0..11 {
        let d = graphic(hud.digits + n)?;
        digits.extend(planar(&mapped(&d.pixels), d.width));
    }
    out.add("DIGITS", &digits);
    // Faces by health, best first, and the dead one; 24 by 32.
    let mut faces = Vec::new();
    for face in [0, 3, 6, 9, 12, 15, 18, 21] {
        let p = graphic(hud.faces + face)?;
        if (p.width, p.height) != (24, 32) {
            return Err("a face is not 24 by 32".into());
        }
        faces.extend(planar(&mapped(&p.pixels), 24));
    }
    out.add("FACES", &faces);
    out.add("WEAPONICON1", &planar(&mapped(&graphic(hud.weapons + 1)?.pixels), graphic(hud.weapons + 1)?.width));

    // ---- the pistol: four pairs of attached hardware sprites, 64 dots wide ---------------------
    let weapon = definition.weapons.get(&1).ok_or("no pistol")?;
    let shots: Vec<usize> = weapon.idle_page.into_iter().chain(weapon.fire_frames.iter().map(|f| f.page)).collect();
    let images: Vec<_> = shots.iter().map(|&p| game.vswap.page(p).ok_or("a picture of the pistol is missing")).collect::<std::result::Result<_, _>>()?;
    let (mut left, mut right, mut top) = (64usize, 0usize, 64usize);
    for image in &images {
        for y in 0..64 {
            for x in 0..64 {
                if image.rgba[(y * image.size / 64 * image.size + x * image.size / 64) * 4 + 3] > 127 {
                    (left, right, top) = (left.min(x), right.max(x + 1), top.min(y));
                }
            }
        }
    }
    // The picture is as high as the view (144 lines); narrower if the sprites' 64 dots ask for it.
    let half = (32.max(left) - left).max(right.max(32) - 32) as f64;
    let zoom = (32.0 / half).min(2.25);
    let lines = (((64 - top) as f64 * zoom) as usize).min(128);
    let dot = |image: &wolf_core::vswap::PixelPage, x: usize, y: usize| -> Option<Rgb> {
        let u = (x as f64 + 0.5 - 32.0) / zoom + 32.0;
        let v = 64.0 - (lines - y) as f64 / zoom + 0.5 / zoom;
        if !(0.0..64.0).contains(&u) || !(0.0..64.0).contains(&v) {
            return None;
        }
        let at = ((v * image.size as f64 / 64.0) as usize * image.size + (u * image.size as f64 / 64.0) as usize) * 4;
        (image.rgba[at + 3] > 127).then(|| [image.rgba[at].into(), image.rgba[at + 1].into(), image.rgba[at + 2].into()])
    };
    let mut samples = Vec::new();
    for image in &images {
        for y in 0..lines {
            for x in 0..64 {
                samples.extend(dot(image, x, y));
            }
        }
    }
    let gun_palette = palette(&samples, 15);
    let gun_look: Vec<Rgb> = gun_palette.iter().map(|&c| from12(c)).collect();
    out.words("GUNPAL", &gun_palette);
    let vstart = DIW_Y + VIEW_BOTTOM - lines;
    let vstop = DIW_Y + VIEW_BOTTOM;
    let mut sprites = Vec::new();
    for image in &images {
        for sprite in 0..8usize {
            let (pair, odd) = (sprite / 2, sprite % 2);
            let hstart = DIW_X + 160 - 32 + pair * 16;
            let pos = ((vstart & 0xff) << 8 | (hstart >> 1) & 0xff) as u16;
            let attach = if odd == 1 { 0x80 } else { 0 };
            let ctl = ((vstop & 0xff) << 8 | attach | (vstart >> 8 & 1) << 2 | (vstop >> 8 & 1) << 1 | hstart & 1) as u16;
            let mut words = vec![pos, ctl];
            for y in 0..lines {
                let mut two = [0u16; 2];
                for x in 0..16 {
                    let colour = dot(image, pair * 16 + x, y).map_or(0, |c| 1 + nearest(&gun_look, c));
                    for (i, word) in two.iter_mut().enumerate() {
                        *word |= ((colour >> (odd * 2 + i) & 1) as u16) << (15 - x);
                    }
                }
                words.extend(two);
            }
            words.extend([0, 0]);
            sprites.extend(words.iter().flat_map(|w| w.to_be_bytes()));
        }
    }
    out.define("GUN_SPRITE_BYTES", (lines * 2 + 4) * 2);
    out.define("GUN_FRAMES", images.len());
    out.add_chip("GUN", &sprites);

    // ---- sampled sounds ----------------------------------------------------------------------
    let names = ["atkpistolsnd", "opendoorsnd", "closedoorsnd", "haltsnd", "deathscream1snd", "nazifiresnd", "takedamagesnd", "dogbarksnd", "dogdeathsnd", "dogattacksnd"];
    let mut samples = Vec::new();
    let mut table = Vec::new();
    for name in names {
        let sound = game.vswap.digital_sound_by_name(name).unwrap_or(&[0x80, 0x80]);
        let mut pcm: Vec<u8> = sound.iter().map(|&s| s ^ 0x80).collect();
        pcm.truncate(16000);
        pcm.truncate(pcm.len() & !1);
        table.extend((samples.len() as u32).to_be_bytes());
        table.extend((pcm.len() as u32).to_be_bytes());
        samples.extend(pcm);
    }
    out.define("SOUND_BYTES", samples.len());
    out.define("SOUND_PERIOD", 3_546_895 / game.vswap.options.sample_rate);
    out.add("SOUNDTABLE", &table);
    out.add_chip("SOUNDS", &samples);

    fs::create_dir_all(&build)?;
    for block in [&mut out.bytes, &mut out.chip] {
        if block.len() % 2 != 0 {
            block.push(0);
        }
    }
    out.define("DATA_BYTES", out.bytes.len());
    out.define("CHIPDATA_BYTES", out.chip.len());
    fs::write(build.join("data.bin"), &out.bytes)?;
    fs::write(build.join("chip.bin"), &out.chip)?;
    fs::write(build.join("data.h"), &out.header)?;
    println!(
        "floor {index}: {} wall pages, {} pictures, {} things, {} actors of {} kinds, {} doors; {} bytes of data, {} for chip memory",
        pages.len(),
        picture_pages.len(),
        things.len(),
        actors.len(),
        actor_kinds.len(),
        doors.len(),
        out.bytes.len(),
        out.chip.len()
    );
    Ok(())
}
