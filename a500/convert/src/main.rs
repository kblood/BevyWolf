//! Turns the user's own game files into the `data` drawer of the A500 program: every floor with its walls and pictures
//! in 16 colours chosen for it, the status bar, the weapons as hardware sprites, sampled sounds, music and the caster's
//! tables. All big-endian. Everything written holds game data and stays on this computer.
//!
//! wolf-a500-convert [--a1200] <game data folder> <build folder>
//!
//! | file        | holds                                                                       |
//! |-------------|-----------------------------------------------------------------------------|
//! | common.dat  | tables, status bar, weapons' palettes, font, table of sounds                 |
//! | guns.dat    | the weapons as attached hardware sprites                                     |
//! | sounds.dat  | 8-bit signed samples, those every floor needs first                          |
//! | floorNN.dat | one floor with everything it shows                                           |
//! | title.dat   | the title in 4 interleaved bitplanes                                         |
//! | music.dat   | songs as notes for Paula, with a waveform for every instrument               |
//!
//! The rules' side of a floor is the same as the A1200 version's (`a1200.rs`).

use std::collections::BTreeMap;
use std::error::Error;
use std::f64::consts::TAU;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use wolf_core::data::{self, Files, WolfData};
use wolf_core::palette::wolf3d_palette;

mod a1200;
mod music;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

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

/// The longest samples kept, in bytes (chip memory is short): of enemies, and of what stays in memory.
const SOUND_LIMIT: usize = 16000;
const RESIDENT_LIMIT: usize = 8000;
/// The sounds of enemies, loaded only with a floor that has them; the others stay in memory.
const ENEMY_SOUNDS: std::ops::Range<usize> = 10..45;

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

fn words(values: impl IntoIterator<Item = u16>) -> Vec<u8> {
    values.into_iter().flat_map(u16::to_be_bytes).collect()
}

fn be16(file: &[u8], at: usize) -> usize {
    usize::from(u16::from_be_bytes([file[at], file[at + 1]]))
}

/// A picture cut to what is solid: first and past-the-last column, first and past-the-last row; for each column the
/// first and past-the-last solid row; then the colours column by column, 0 clear.
fn cut_picture(picture: &[Option<Rgb>], look: &[Rgb]) -> Vec<u8> {
    let solid = |u: usize, v: usize| picture[u * TEX + v].is_some();
    let columns: Vec<usize> = (0..TEX).filter(|&u| (0..TEX).any(|v| solid(u, v))).collect();
    let rows: Vec<usize> = (0..TEX).filter(|&v| (0..TEX).any(|u| solid(u, v))).collect();
    let (Some(&left), Some(&right), Some(&top), Some(&bottom)) = (columns.first(), columns.last(), rows.first(), rows.last()) else { return vec![0; 4] };
    let mut out = vec![left as u8, right as u8 + 1, top as u8, bottom as u8 + 1];
    for u in left..=right {
        out.push((0..TEX).find(|&v| solid(u, v)).unwrap_or(TEX) as u8);
        out.push((0..TEX).rfind(|&v| solid(u, v)).map_or(0, |v| v + 1) as u8);
    }
    for u in left..=right {
        out.extend((top..=bottom).map(|v| picture[u * TEX + v].map_or(0, |c| 1 + nearest(look, c) as u8)));
    }
    if out.len() % 2 != 0 {
        out.push(0);
    }
    out
}

/// What a floor shows: 14 colours of its own, walls of 32 by 32 texels and cut pictures. The rules' part is taken over.
fn dress_floor(game: &WolfData, rules: &[u8], shrunk: &mut BTreeMap<usize, Vec<Option<Rgb>>>) -> Result<Vec<u8>> {
    let count = a1200::FLOOR_SECTIONS.len();
    let at = |i: usize| if i < count { u32::from_be_bytes(rules[i * 4..i * 4 + 4].try_into().unwrap()) as usize } else { rules.len() };
    let mut file = a1200::Sections { list: Vec::new() };
    for (i, name) in a1200::FLOOR_SECTIONS.iter().enumerate().take(count - 1) {
        file.add(name, rules[at(i)..at(i + 1)].to_vec());
    }
    let (head, list) = (at(0), at(count - 1));
    let (kinds, pages, walls) = (be16(rules, head + 6), be16(rules, head + 8), be16(rules, head + 10));
    let pages: Vec<usize> = (0..pages).map(|i| be16(rules, list + 2 * i)).collect();
    for &page in &pages {
        if !shrunk.contains_key(&page) {
            shrunk.insert(page, shrink(game, page)?);
        }
    }
    let mut samples: Vec<Rgb> = Vec::new();
    for page in &pages[..walls] {
        for c in shrunk[page].iter().flatten() {
            samples.extend([*c; 3]);
        }
    }
    samples.extend(pages[walls..].iter().flat_map(|p| &shrunk[p]).flatten().copied());
    let chosen = palette(&samples, 14);
    let look: Vec<Rgb> = chosen.iter().map(|&c| from12(c)).collect();
    let (ceiling, floor) = (to12(rgb_of(rules[head + 18])), to12(rgb_of(rules[head + 19])));
    let mut view = vec![ceiling];
    view.extend(&chosen);
    view.extend([BORDER, ceiling, floor]);
    file.add("LOOK", words(view));
    // Colours of walls four times over: an index into a table of longwords.
    file.add("WALLS", pages[..walls].iter().flat_map(|p| &shrunk[p]).map(|c| 4 * (1 + nearest(&look, c.unwrap_or([0; 3])) as u8)).collect());
    let mut table = a1200::Bytes::default();
    let mut body = Vec::new();
    for page in &pages[walls..] {
        table.u32((4 * (pages.len() - walls) + body.len()) as u32);
        body.extend(cut_picture(&shrunk[page], &look));
    }
    table.0.extend(body);
    file.add("PICS", table.0);
    // The sounds of those who are here: shot, alert and death of every kind.
    let facts = at(11);
    let mut sounds: Vec<u8> = (0..kinds).flat_map(|k| (13..16).map(move |i| facts + k * a1200::FACT_BYTES + i)).map(|i| rules[i]).collect();
    sounds.retain(|&s| ENEMY_SOUNDS.contains(&usize::from(s)));
    sounds.sort_unstable();
    sounds.dedup();
    sounds.push(255);
    file.add("SOUNDS", sounds);
    let mut out = a1200::Bytes::default();
    let mut place = file.list.len() * 4;
    for (_, bytes) in &file.list {
        out.u32(place as u32);
        place += bytes.len().next_multiple_of(4);
    }
    for (_, bytes) in &file.list {
        out.0.extend(bytes);
        out.0.resize(out.0.len().next_multiple_of(4), 0);
    }
    Ok(out.0)
}

/// One weapon: its frames as four pairs of attached sprites, 64 dots wide; colours, sprites and bytes of one sprite.
fn gun(game: &WolfData, pages: &[usize]) -> Result<(Vec<u16>, Vec<u8>, usize)> {
    let images: Vec<_> = pages.iter().map(|&p| game.vswap.page(p).ok_or("a picture of a weapon is missing")).collect::<std::result::Result<_, _>>()?;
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
    let half = (32.max(left) - left).max(right.max(32) - 32).max(1) as f64;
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
    let colours = palette(&samples, 15);
    let look: Vec<Rgb> = colours.iter().map(|&c| from12(c)).collect();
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
            let mut data = vec![pos, ctl];
            for y in 0..lines {
                let mut two = [0u16; 2];
                for x in 0..16 {
                    let colour = dot(image, pair * 16 + x, y).map_or(0, |c| 1 + nearest(&look, c));
                    for (i, word) in two.iter_mut().enumerate() {
                        *word |= ((colour >> (odd * 2 + i) & 1) as u16) << (15 - x);
                    }
                }
                data.extend(two);
            }
            data.extend([0, 0]);
            sprites.extend(words(data));
        }
    }
    Ok((colours, sprites, (lines * 2 + 4) * 2))
}

fn convert(game: &WolfData, build: &Path) -> Result<()> {
    let data = build.join("data");
    fs::create_dir_all(&data)?;
    let mut header = String::from("/* Generated from the user's game data. Do not commit. */\n");
    let definition = game.definition.as_ref().ok_or("no game definition")?;
    let mut common = a1200::Sections { list: Vec::new() };

    // ---- sampled sounds: first those that stay in memory ----------------------------------------
    let clock = 3_546_895u32;
    let sample = |name: &str, limit: usize| -> (Vec<u8>, u32) {
        let (mut pcm, rate): (Vec<u8>, u32) = if let Some(sound) = game.vswap.digital_sound_by_name(name) {
            (sound.iter().map(|&s| s ^ 0x80).collect(), game.vswap.options.sample_rate)
        } else if let Some(effect) = game.audio.effects.get(&name.to_lowercase()) {
            let rendered = effect.render();
            let peak = rendered.iter().fold(0.01f32, |m, v| m.max(v.abs()));
            // A third of the rate is enough for the chip's effects.
            (crate::music::reduce(&rendered, rendered.len().div_ceil(3), false).iter().map(|v| (v / peak * 100.0).round() as i8 as u8).collect(), wolf_core::audio::RENDER_RATE / 3)
        } else {
            (Vec::new(), 8000)
        };
        // Keep the full duration in the same DMA allocation, including long door and speech samples.
        if pcm.len() > limit {
            let input: Vec<f32> = pcm.iter().map(|&v| f32::from(v as i8)).collect();
            let period = (f64::from(clock) * input.len() as f64 / (f64::from(rate) * limit as f64)).round();
            let short = music::reduce(&input, limit, false).iter().map(|v| v.round() as i8 as u8).collect();
            return (short, period as u32);
        }
        pcm.truncate(pcm.len() & !1);
        (pcm, (clock + rate / 2) / rate)
    };
    let mut samples: Vec<u8> = Vec::new();
    let mut places = vec![(0u32, 0u16, 0u16); a1200::SOUNDS.len()];
    let mut resident = 0;
    for enemies in [false, true] {
        for (i, name) in a1200::SOUNDS.iter().enumerate().filter(|(i, _)| ENEMY_SOUNDS.contains(i) == enemies) {
            let (pcm, period) = sample(name, if enemies { SOUND_LIMIT } else { RESIDENT_LIMIT });
            places[i] = (samples.len() as u32, (pcm.len() / 2) as u16, period as u16);
            samples.extend(pcm);
        }
        if !enemies {
            resident = samples.len();
        }
    }
    for (i, name) in a1200::SOUNDS.iter().enumerate() {
        let _ = writeln!(header, "#define SND_{} {i}", name.trim_end_matches("SND"));
    }
    let mut table = a1200::Bytes::default();
    for &(at, length, period) in &places {
        table.u32(at);
        table.u16(length);
        table.u16(period);
    }
    common.add("SOUNDTABLE", table.0);
    fs::write(data.join("sounds.dat"), &samples)?;

    // ---- floors ----------------------------------------------------------------------------------
    // Menus and the end of a floor have their own songs, at fixed places.
    let mut songs: Vec<String> = ["NAZI_NOR_MUS", "WONDERIN_MUS", "ENDLEVEL_MUS", "URAHERO_MUS"].map(str::to_owned).into();
    let mut shrunk = BTreeMap::new();
    let floors = game.maps.len().min(100);
    let (mut largest, mut most_sound, mut most_walls) = (0, 0, 0);
    for number in 0..floors {
        let rules = a1200::floor(game, number, &mut songs)?;
        let file = dress_floor(game, &rules.file, &mut shrunk)?;
        let section = |i: usize| u32::from_be_bytes(file[i * 4..i * 4 + 4].try_into().unwrap()) as usize;
        let (walls, pics, sounds) = (section(14), section(15), section(16));
        let noise: usize = file[sounds..].iter().take_while(|&&s| s != 255).map(|&s| 2 * usize::from(places[usize::from(s)].1)).sum();
        println!("{}; {} bytes: walls {}, pictures {}; sounds {noise}", rules.summary, file.len(), pics - walls, sounds - pics);
        largest = largest.max(file.len());
        most_sound = most_sound.max(noise);
        most_walls = most_walls.max((pics - walls) / (TEX * TEX));
        fs::write(data.join(format!("floor{number:02}.dat")), file)?;
    }
    for (i, name) in a1200::FLOOR_SECTIONS[..13].iter().chain(&["LOOK", "WALLS", "PICS", "SOUNDS"]).enumerate() {
        let _ = writeln!(header, "#define F_{name} {i}");
    }
    let mut define = |name: &str, value: usize| {
        let _ = writeln!(header, "#define {name} {value}");
    };
    define("FLOOR_COUNT", floors);
    define("FLOOR_ROOM", largest);
    define("WALLS_MAX", most_walls);
    define("SOUNDS_RESIDENT", resident);
    define("SOUNDS_FLOOR", most_sound);
    define("SOUND_COUNT", places.len());
    define("FACT_BYTES", a1200::FACT_BYTES);
    define("KIND_PICTURES", a1200::KIND_PICTURES);
    println!("the largest floor {largest} bytes; sounds: {resident} that stay, at most {most_sound} with a floor");

    // ---- tables ----------------------------------------------------------------------------------
    let turn = |i: usize| i as f64 / 2048.0 * TAU;
    common.add("SIN", words((0..2048).map(|i| (turn(i).sin() * 16384.0).round() as i16 as u16)));
    // Ray length in 256ths for one tile along x.
    common.add("DELTA", words((0..2048).map(|i| (256.0 / turn(i).cos().abs().max(1e-9)).round().min(16383.0) as u16)));
    let focal = COLUMNS as f64 / 2.0 / TAN_HALF;
    let offsets: Vec<f64> = (0..COLUMNS).map(|i| ((i as f64 + 0.5 - COLUMNS as f64 / 2.0) / focal).atan()).collect();
    common.add("COLANGLE", words(offsets.iter().map(|o| (o / TAU * 2048.0).round() as i16 as u16)));
    common.add("COLCOS", words(offsets.iter().map(|o| (o.cos() * 32767.0).round() as u16)));
    let heights = heights();
    common.add(
        "HEIGHTOF",
        (0..6144)
            .map(|i| {
                let wanted = SCALE / ((i as f64 * 4.0 + 2.0) / 256.0).max(0.15);
                (0..heights.len()).min_by(|&a, &b| (heights[a] as f64 - wanted).abs().total_cmp(&(heights[b] as f64 - wanted).abs())).unwrap_or(0) as u8
            })
            .collect(),
    );
    common.add("HEIGHTS", words(heights.iter().map(|&h| h as u16)));
    define("HEIGHT_COUNT", heights.len());
    define("COLUMNS", COLUMNS);
    define("ROWS", ROWS);
    define("HEIGHT_SCALE", SCALE as usize);
    define("FOCAL_X256", (focal * 256.0).round() as usize);

    // ---- status bar --------------------------------------------------------------------------------
    let graphics = &game.graphics;
    let hud = graphics.hud.as_ref().ok_or("no status bar in VGAGRAPH")?;
    let graphic = |number: usize| graphics.picture(number).ok_or_else(|| format!("picture {number} is missing"));
    let bar = graphic(hud.status_bar)?;
    if (bar.width, bar.height) != (320, 40) {
        return Err("the status bar is not 320 by 40".into());
    }
    let strips = [("DIGITS", hud.digits, 11, (8, 16)), ("FACES", hud.faces, 22, (24, 32)), ("KEYS", hud.keys, 3, (8, 16)), ("WEAPONICONS", hud.weapons, 4, (48, 24))];
    let mut colours: Vec<Rgb> = bar.pixels.iter().map(|&p| rgb_of(p)).collect();
    for (_, from, count, size) in strips {
        for n in from..from + count {
            let p = graphic(n)?;
            if (p.width, p.height) != size {
                return Err(format!("picture {n} has an unexpected size").into());
            }
            colours.extend(p.pixels.iter().map(|&p| rgb_of(p)));
        }
    }
    let mut bar_palette = palette(&colours, 16);
    // Colour 0 is also what shows beside the bar: make the darkest one black and put it there.
    black_first(&mut bar_palette);
    let mapped = |pixels: &[u8], colours: &[u16]| -> Vec<usize> {
        let look: Vec<Rgb> = colours.iter().map(|&c| from12(c)).collect();
        pixels.iter().map(|&p| nearest(&look, rgb_of(p))).collect()
    };
    common.add("BAR", planar(&mapped(&bar.pixels, &bar_palette), 320));
    for (name, from, count, (width, _)) in strips {
        let mut out = Vec::new();
        for n in from..from + count {
            out.extend(planar(&mapped(&graphic(n)?.pixels, &bar_palette), width));
        }
        common.add(name, out);
    }
    common.add("BARPAL", words(bar_palette));

    // ---- title and font ------------------------------------------------------------------------------
    let title = graphic(hud.title.ok_or("no title picture")?)?;
    if (title.width, title.height) != (320, 200) {
        return Err("the title is not 320 by 200".into());
    }
    let mut title_palette = palette(&title.pixels.iter().map(|&p| rgb_of(p)).collect::<Vec<_>>(), 16);
    black_first(&mut title_palette);
    fs::write(data.join("title.dat"), planar(&mapped(&title.pixels, &title_palette), 320))?;
    common.add("TITLEPAL", words(title_palette));
    // For each of the letters 32..127 a width and its rows as bits (16 wide).
    let font = graphics.fonts.get(1).or(graphics.fonts.first()).ok_or("no font")?;
    let mut letters = Vec::new();
    for code in 32u8..128 {
        let glyph = font.glyph(char::from(code));
        let width = glyph.map_or(0, |g| g.width.min(16));
        letters.push(width as u16);
        for y in 0..font.height {
            letters.push(glyph.map_or(0, |g| (0..width).filter(|x| g.ink.get(y * g.width + x).is_some_and(|&p| p != 0)).fold(0, |b, x| b | 0x8000 >> x)));
        }
    }
    define("FONT_HEIGHT", font.height);
    common.add("FONT", words(letters));

    // ---- weapons: for each its 15 colours, bytes of one sprite, and where its frames begin -------------
    let mut guns = Vec::new();
    let mut table = a1200::Bytes::default();
    for number in 0..4u8 {
        let w = definition.weapons.get(&number).ok_or("a weapon is missing")?;
        let pages: Vec<usize> = w.idle_page.into_iter().chain(w.fire_frames.iter().map(|f| f.page)).collect();
        if pages.len() != 5 {
            return Err("a weapon does not have five pictures".into());
        }
        let (colours, sprites, bytes) = gun(game, &pages)?;
        table.0.extend(words(colours));
        table.u16(bytes as u16);
        table.u32(guns.len() as u32);
        guns.extend(sprites);
    }
    common.add("GUNS", table.0);
    fs::write(data.join("guns.dat"), &guns)?;

    // ---- music -----------------------------------------------------------------------------------------
    let tracks: Vec<_> = songs.iter().map(|name| game.audio.songs.get(&name.to_lowercase()).map(Vec::as_slice).unwrap_or(&[])).collect();
    let music = music::convert(&tracks);
    let long = |i: usize| u32::from_be_bytes(music[4 + 4 * i..8 + 4 * i].try_into().unwrap()) as usize;
    let longest = (0..songs.len()).map(|i| long(i + 1) - long(i)).max().unwrap_or(0);
    // Different instruments in one song: only those of the song that plays are in memory.
    let players = (0..songs.len())
        .map(|i| {
            let records = music[long(i)..long(i + 1)].chunks_exact(8).filter(|r| r[2] != 255 && r[3] != 0);
            records.map(|r| be16(r, 6) & 1023).collect::<std::collections::BTreeSet<_>>().len()
        })
        .max()
        .unwrap_or(0);
    define("SONGS", songs.len());
    define("SONG_ROOM", longest);
    define("SONG_INSTRUMENTS", players);
    define("INSTRUMENT_BYTES", music::INSTRUMENT_BYTES);
    for (i, name) in ["SONG_TITLE", "SONG_MENU", "SONG_ENDLEVEL", "SONG_ENDGAME"].into_iter().enumerate() {
        define(name, i);
    }
    println!("guns {} bytes; music: {} songs, {} bytes, the longest {longest}, at most {players} instruments in one", guns.len(), songs.len(), music.len());
    fs::write(data.join("music.dat"), &music)?;
    common.write(&data.join("common.dat"), &mut header, "C")?;
    fs::write(build.join("data.h"), header)?;
    Ok(())
}

fn black_first(palette: &mut [u16]) {
    let darkest = (0..palette.len()).min_by_key(|&i| from12(palette[i]).iter().sum::<i32>()).unwrap_or(0);
    palette.swap(0, darkest);
    palette[0] = 0;
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1).peekable();
    let amiga1200 = args.next_if(|a| a == "--a1200").is_some();
    let (Some(source), Some(build)) = (args.next(), args.next()) else { return Err("usage: wolf-a500-convert [--a1200] <game data folder> <build folder>".into()) };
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
    if amiga1200 { a1200::convert(&game, &build) } else { convert(&game, &build) }
}
