//! Turns the user's own game files into what the C64 program holds. Into the program go the tables of the caster and
//! one unrolled painter for every wall height; into the data part of the cartridge every floor, its wall textures and
//! all pictures. All of it lands in `build/`, which Git ignores.
//!
//! wolf-c64-convert <game data folder> <build folder> [small] [own-colours] [title=<png>]

mod actors;
mod chip;
mod gamepal;
mod menus;
mod own;
mod floor;
mod hud;
mod look;
mod regions;
mod rom;
mod sound;
mod things;
mod title;

use std::error::Error;
use std::f64::consts::TAU;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use wolf_core::data::{self, Files};

/// BevyWolf's own choice when none is made: the third of the four.
pub const SKILL: u8 = 2;
const CEILING: u8 = 11;
const FLOOR: u8 = 12;
/// What the PC game paints them with, as the status bar's palette entries 0x1d and 0x19 show.
const CEILING_PC: [u8; 3] = [56, 56, 56];
const FLOOR_PC: [u8; 3] = [112, 112, 112];
pub const FLOOR_SIDE: usize = 64;
/// VSWAP's wall pages come before its sprites.
pub const WALL_PAGES: usize = 106;
/// Screen columns, and half character rows in the view.
const COLUMNS: usize = 40;
const HALVES: usize = 40;
/// Wall heights in half rows for which a painter is made.
pub const HEIGHTS: [usize; 32] = [2, 4, 6, 8, 10, 12, 14, 16, 18, 20, 22, 24, 26, 28, 30, 32, 34, 36, 38, 40, 44, 48, 52, 56, 64, 72, 80, 88, 100, 112, 136, 176];
/// The PC game's framing: a wall one tile away is 10/9 of the 160-line view high.
const SCALE: f64 = 160.0 * 10.0 / 9.0 / 4.0;
/// Half the view's width at distance one.
const TAN_HALF: f64 = 0.75;

/// The C64 colour for a wall dot. A nearest match turns the dark blues black and the teals green, so each
/// family of hues has its own steps from dark to light.
pub fn colour(rgb: [i32; 3]) -> u8 {
    let [r, g, b] = rgb;
    let (high, low) = (r.max(g).max(b), r.min(g).min(b));
    let light = (3 * r + 6 * g + b) / 10;
    let step = |value: i32, steps: &[(i32, u8)], top: u8| steps.iter().find(|s| value < s.0).map_or(top, |s| s.1);
    if high < 28 {
        return 0;
    }
    if (high - low) * 100 < high * 30 {
        return step(light, &[(36, 0), (84, 11), (128, 12), (200, 15)], 1);
    }
    let span = f64::from(high - low);
    let hue = if high == r {
        (60.0 * f64::from(g - b) / span).rem_euclid(360.0)
    } else if high == g {
        60.0 * f64::from(b - r) / span + 120.0
    } else {
        60.0 * f64::from(r - g) / span + 240.0
    };
    match hue as i32 {
        20..45 => step(high, &[(60, 0), (110, 9), (190, 8)], 10),
        45..75 => step(high, &[(60, 0), (140, 9), (200, 8)], 7),
        75..160 => step(high, &[(60, 0), (170, 5)], 13),
        160..205 => step(high, &[(50, 0), (128, 11)], 3),
        205..285 => step(high, &[(56, 0), (188, 6)], 14),
        285..330 => step(high, &[(60, 0)], 4),
        // strong red, as of flags and blood, is the chip's red; its light red is pink and for skin
        _ if low * 100 < high * 35 => step(high, &[(50, 0), (90, 9)], 2),
        _ => step(high, &[(50, 0), (90, 9), (175, 2)], 10),
    }
}

fn bytes(out: &mut String, label: &str, values: &[u8]) {
    let _ = writeln!(out, "{label}:");
    for row in values.chunks(16) {
        let list: Vec<String> = row.iter().map(|v| format!("${v:02x}")).collect();
        let _ = writeln!(out, "    .byte {}", list.join(","));
    }
}

/// Lines that paint one column of 20 character rows with a wall `height` half rows high.
fn painter(out: &mut String, label: &str, screen: u16, height: usize) {
    let top = HALVES as isize / 2 - height as isize / 2;
    let texel = |half: usize| -> Option<usize> {
        let at = half as isize - top;
        (at >= 0 && (at as usize) < height).then(|| (at as usize * 32 + 16) / (2 * height))
    };
    let _ = writeln!(out, "{label}:");
    let mut held = None;
    for row in 0..HALVES / 2 {
        let (upper, lower) = (texel(2 * row), texel(2 * row + 1));
        let flat = |half: usize| if half < HALVES / 2 { CEILING } else { FLOOR };
        match (upper, lower) {
            (None, None) => {
                let value = flat(2 * row) << 4 | flat(2 * row + 1);
                if held != Some(value) {
                    let _ = writeln!(out, "    lda #${value:02x}");
                    held = Some(value);
                }
            }
            (upper, lower) => {
                held = None;
                match upper {
                    Some(v) => _ = writeln!(out, "    lda texhi+{},y", v * 256),
                    None => _ = writeln!(out, "    lda #${:02x}", flat(2 * row) << 4),
                }
                match lower {
                    Some(v) => _ = writeln!(out, "    ora texlo+{},y", v * 256),
                    None => _ = writeln!(out, "    ora #${:02x}", flat(2 * row + 1)),
                }
            }
        }
        let _ = writeln!(out, "    sta ${:04x},x", screen + 40 * row as u16);
    }
    let _ = writeln!(out, "    rts");
}

/// The data of a 512 KB cartridge: the banks before it hold the program, and some room is kept for the front end.
const SMALL_DATA: usize = (64 - rom::FIRST_BANK) * rom::BANK - 4 * 1024;

/// The tracks, the most wanted first: title and menu, the floors in their order, then the rest.
fn song_order(game: &data::WolfData) -> Vec<usize> {
    let mut order = vec![7, 14];
    let floors = (0..game.maps.len()).map(|i| usize::from(floor::music_of(game, i)));
    for n in floors.chain([16, 23, 13]).chain(0..sound::SONGS) {
        if !order.contains(&n) {
            order.push(n);
        }
    }
    order
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1).map(PathBuf::from);
    let (Some(source), Some(build)) = (args.next(), args.next()) else { return Err("usage: wolf-c64-convert <game data folder> <build folder> [small] [own-colours] [title=<png>]".into()) };
    // A cartridge of 512 KB, with as much of the music as there is room for.
    let options: Vec<PathBuf> = args.collect();
    let small = options.iter().any(|o| o.as_os_str() == "small");
    // A title picture with sixteen colours of its own besides the usual one (own.rs).
    let own_colours = options.iter().any(|o| o.as_os_str() == "own-colours");
    // A title picture of one's own instead of the game's, already drawn for two colours to a cell (title.rs).
    let title = options.iter().find_map(|o| o.to_str()?.strip_prefix("title=")).map(|file| title::load(Path::new(file))).transpose()?;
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
    if game.maps.is_empty() {
        return Err("no floor".into());
    }

    let mut s = String::from("; Generated from the user's game data. Do not commit.\n");
    let _ = writeln!(s, "CEILPAIR = ${:02x}", CEILING << 4 | CEILING);
    let _ = writeln!(s, "TEXELS = {}", things::TEXELS);
    let _ = writeln!(s, "FLOORS = {}", game.maps.len());
    let _ = writeln!(s, "DATA_BANK = {}", rom::FIRST_BANK);

    s.push_str(".segment \"TABLES\"\n");
    let quad: Vec<f64> = (0..=256).map(|r| (r as f64 / 1024.0 * TAU).cos()).collect();
    let delta: Vec<u16> = quad.iter().map(|&c| if c < 256.0 / 32512.0 { 0x7f00 } else { (256.0 / c).round() as u16 }).collect();
    bytes(&mut s, "delta_lo", &delta.iter().map(|&d| d as u8).collect::<Vec<_>>());
    bytes(&mut s, "delta_hi", &delta.iter().map(|&d| (d >> 8) as u8).collect::<Vec<_>>());
    bytes(&mut s, "cosine", &quad.iter().map(|&c| (c * 256.0).round().clamp(0.0, 255.0) as u8).collect::<Vec<_>>());
    let offsets: Vec<f64> = (0..COLUMNS).map(|i| ((i as f64 + 0.5 - 20.0) / 20.0 * TAN_HALF).atan()).collect();
    let steps: Vec<i32> = offsets.iter().map(|o| (o / TAU * 1024.0).round() as i32).collect();
    bytes(&mut s, "col_lo", &steps.iter().map(|&o| (o & 1023) as u8).collect::<Vec<_>>());
    bytes(&mut s, "col_hi", &steps.iter().map(|&o| ((o & 1023) >> 8) as u8).collect::<Vec<_>>());
    bytes(&mut s, "col_cos", &offsets.iter().map(|o| (o.cos() * 256.0).round().clamp(0.0, 255.0) as u8).collect::<Vec<_>>());
    // Distance in 32nds of a tile to painter number.
    let height: Vec<u8> = (0..512)
        .map(|i| {
            let wanted = SCALE / (((i as f64) + 0.5) / 32.0).max(0.2);
            (0..HEIGHTS.len()).min_by(|&a, &b| (HEIGHTS[a] as f64 - wanted).abs().total_cmp(&(HEIGHTS[b] as f64 - wanted).abs())).unwrap_or(0) as u8
        })
        .collect();
    s.push_str(".segment \"HEIGHTS\"\n");
    bytes(&mut s, "height_tab", &height);
    s.push_str(".segment \"TABLES\"\n");
    // How far a column or row lies from the middle of a picture, 256 to the tile.
    let off: Vec<u8> = (0..=things::TEXELS).map(|n| ((n * 256 + things::TEXELS / 2) / things::TEXELS).min(255) as u8).collect();
    bytes(&mut s, "texel_off", &off);
    // Columns of screen for a tile across, 256 to the column, for every distance in 16ths of a tile.
    let zoom: Vec<u16> = (0..=192).map(|d| (109227.0 / f64::from(d.max(4))).round() as u16).collect();
    bytes(&mut s, "zoom_lo", &zoom.iter().map(|&z| z as u8).collect::<Vec<_>>());
    bytes(&mut s, "zoom_hi", &zoom.iter().map(|&z| (z >> 8) as u8).collect::<Vec<_>>());

    // The cartridge's data: first the table of where each floor begins.
    let mut cart = rom::Rom::new(game.maps.len() * 3);
    let bar = hud::status_bar(&game, &mut s)?;
    let guns = hud::weapons(&game, &mut s)?;
    let constant = |name: &str, at: rom::At, s: &mut String| {
        let _ = writeln!(s, "{name}_BANK = {}\n{name}_AT = ${:04x}", at.bank, at.address);
    };
    constant("BARMAP", cart.stream(&bar.bitmap), &mut s);
    constant("FACES", cart.whole(&bar.faces), &mut s);
    // The sprites over the faces lie behind the program, where build.py puts them (FACE_SPRITES_* there).
    let _ = writeln!(s, "FACESPR_BANK = 5\nFACESPR_AT = $8a00");
    let [a, b, c, d] = hud::FACE_SPRITES;
    let _ = writeln!(s, "FACE_X = {}\nFACE_HURT = {}\nFACE_BLOOD = {}", 24 + hud::FACE_LEFT, hud::FACE_HURT, hud::FACE_BLOOD);
    let _ = writeln!(s, "FACE_COLOUR0 = {a}\nFACE_COLOUR1 = {b}\nFACE_COLOUR2 = {c}\nFACE_COLOUR3 = {d}");
    constant("ICONS", cart.whole(&bar.icons), &mut s);
    constant("KEYS", cart.whole(&bar.keys), &mut s);
    constant("GUNS", cart.whole(&guns), &mut s);

    cart.align();
    let walls_at = cart.data.len();
    let mut floors = floor::Floors::new(&game, &mut cart)?;
    let _ = writeln!(s, "WALLS_BANK = {}", rom::FIRST_BANK + walls_at / rom::BANK);
    fs::create_dir_all(build.join("floors"))?;
    for index in 0..game.maps.len() {
        let out = floors.floor(index, &mut cart).map_err(|e| format!("floor {}: {e}", index + 1))?;
        cart.data[index * 3..index * 3 + 3].copy_from_slice(&[out.at.bank, out.at.address as u8, (out.at.address >> 8) as u8]);
        for (name, contents) in [("json", out.meta.as_bytes()), ("map", &out.cells), ("tex", &out.texlo), ("meta", &out.kinds_of_wall)] {
            fs::write(build.join(format!("floors/{index:02}.{name}")), contents)?;
            // For the checks on the PC: floor 1 as it has always been.
            if index == 0 {
                fs::write(build.join(if name == "json" { "meta.json".to_string() } else { format!("{name}.bin") }), contents)?;
            }
        }
    }
    let near = floors.most_near + 8;
    if near > 250 || floors.most_drops > 96 {
        return Err(format!("too much stands close together ({near}) or can be dropped ({})", floors.most_drops).into());
    }
    let _ = writeln!(s, "MAXNEAR = {}\nMAXACTORS = {}", near.max(96), actors::MAXACTORS);

    let mut p = String::from("; Generated painters: one per wall height and screen.\n.segment \"PAINT\"\n");
    for (buffer, screen) in [0x4000u16, 0x4400].into_iter().enumerate() {
        for (i, &h) in HEIGHTS.iter().enumerate() {
            painter(&mut p, &format!("paint{buffer}_{i}"), screen, h);
        }
    }
    p.push_str(".segment \"TABLES\"\n");
    for buffer in 0..2 {
        for (name, part) in [("lo", "<"), ("hi", ">")] {
            let list: Vec<String> = (0..HEIGHTS.len()).map(|i| format!("{part}paint{buffer}_{i}")).collect();
            let _ = writeln!(p, "paint{buffer}_{name}:\n    .byte {}", list.join(","));
        }
    }

    let screens = menus::convert(&game, &mut cart, &mut s, own_colours, title.as_ref())?;
    println!("front end: {screens} bytes of screens");

    // The game's sixteen colours on a C64 Ultimate, now that everything has said what it shows with each.
    if own_colours {
        gamepal::tally(CEILING, CEILING_PC, 8000.0);
        gamepal::tally(FLOOR, FLOOR_PC, 8000.0);
        let at = cart.whole(&gamepal::palette());
        let _ = writeln!(s, "GAMEPAL_BANK = {}\nGAMEPAL_AT = ${:04x}", at.bank, at.address);
        fs::write(build.join("game.pal"), gamepal::palette())?;
    }

    // Sound and music go last, so that everything else keeps its place without them.
    let audio = game.definition.as_ref().and_then(|d| d.audio.as_ref());
    let (head, data) = audio.map_or((None, None), |a| (files.get(&a.audio_head), files.get(&a.audio_t)));
    let sounds = sound::convert(head, data, &mut cart, &song_order(&game), if small { SMALL_DATA } else { usize::MAX })?;
    let at = cart.whole(&[sounds.songs.clone(), sounds.effects.clone()].concat());
    let _ = writeln!(s, "SOUNDS_BANK = {}\nSOUNDS_AT = ${:04x}", at.bank, at.address);
    println!("sound effects: {} bytes, {} tracks of music: {} bytes", sounds.effect_bytes, sounds.kept, sounds.song_bytes);

    fs::write(build.join("data.inc"), s)?;
    fs::write(build.join("painters.inc"), p)?;
    fs::write(build.join("hud.bin"), &bar.check)?;
    fs::write(build.join("faces.spr"), &bar.face_sprites)?;
    fs::write(build.join("cart.bin"), &cart.data)?;
    println!(
        "{} floors; {} pictures, {} bytes; {} wall pages, {} bytes; the floors themselves {} bytes",
        game.maps.len(),
        floors.library.count(),
        floors.library.bytes,
        floors.wall_pages(),
        floors.wall_pages() * 128,
        floors.floor_bytes
    );
    println!(
        "at most on a floor: {} things, {} near one place, {} actors, {} doors, {} secret walls, {} turning places, {} pictures, {} wall pages",
        floors.most_things, floors.most_near, floors.most_actors, floors.most_doors, floors.most_secrets, floors.most_turns, floors.most_pictures, floors.most_pages
    );
    println!("cartridge data: {} bytes", cart.data.len());
    Ok(())
}
