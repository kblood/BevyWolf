//! Turns floor 1 of the user's own game files into what the C64 program holds: the map, sixteen small wall
//! textures, the tables of the caster and one unrolled painter for every wall height. All of it lands in
//! `build/`, which Git ignores.
//!
//! wolf-c64-convert <game data folder> <build folder>

mod actors;
mod hud;
mod regions;
mod things;

use std::collections::BTreeMap;
use std::error::Error;
use std::f64::consts::TAU;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

use wolf_core::data::{self, Files};
use wolf_core::rng::Rng;
use wolf_core::world::World;

/// BevyWolf's own choice when none is made: the third of the four.
const SKILL: u8 = 2;
const CEILING: u8 = 11;
const FIXTURE: u8 = 65;
const FLOOR: u8 = 12;
/// Screen columns, and half character rows in the view.
const COLUMNS: usize = 40;
const HALVES: usize = 40;
/// Wall heights in half rows for which a painter is made.
const HEIGHTS: [usize; 32] = [2, 4, 6, 8, 10, 12, 14, 16, 18, 20, 22, 24, 26, 28, 30, 32, 34, 36, 38, 40, 44, 48, 52, 56, 64, 72, 80, 88, 100, 112, 136, 176];
/// The PC game's framing: a wall one tile away is 10/9 of the 160-line view high.
const SCALE: f64 = 160.0 * 10.0 / 9.0 / 4.0;
/// Half the view's width at distance one.
const TAN_HALF: f64 = 0.75;

/// The C64 colour for a wall dot. A nearest match turns the dark blues black and the teals green, so each
/// family of hues has its own steps from dark to light.
fn colour(rgb: [i32; 3]) -> u8 {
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

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1).map(PathBuf::from);
    let (Some(source), Some(build)) = (args.next(), args.next()) else { return Err("usage: wolf-c64-convert <game data folder> <build folder>".into()) };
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
    let map = game.maps.first().ok_or("no floor")?.clone();
    if (map.width, map.depth) != (64, 64) {
        return Err("floor 1 is not 64 by 64".into());
    }
    let world = World::new(map.clone(), SKILL, game.definition.clone().map(std::sync::Arc::new), Rng::seeded(1));

    // Which wall page each tile, door and door frame shows. A face crossed going east or west takes the next page.
    let mut pages: BTreeMap<usize, usize> = BTreeMap::new(); // page -> how many faces
    for &tile in map.walls.iter().filter(|&&t| world.is_wall_tile(t)) {
        for side in 0..2 {
            *pages.entry((usize::from(tile) - 1) * 2 + side).or_default() += 1;
        }
    }
    for door in &world.doors {
        *pages.entry(door.page + usize::from(door.vertical)).or_default() += 100;
    }
    for side in 0..2 {
        *pages.entry(100 + side).or_default() += 100;
    }
    let mut ranked: Vec<(usize, usize)> = pages.into_iter().collect();
    ranked.sort_by_key(|&(page, uses)| (std::cmp::Reverse(uses), page));

    // Sixteen places; a page without one borrows the one that looks most like it.
    let small = |page: usize| -> Option<[[i32; 3]; 256]> {
        let picture = game.vswap.page(page)?;
        let step = picture.size / 16;
        Some(std::array::from_fn(|i| {
            let (u, v) = (i % 16, i / 16);
            let mut sum = [0i32; 3];
            for y in 0..step {
                for x in 0..step {
                    let at = ((v * step + y) * picture.size + u * step + x) * 4;
                    for (channel, total) in sum.iter_mut().enumerate() {
                        *total += i32::from(picture.rgba[at + channel]);
                    }
                }
            }
            sum.map(|total| total / (step * step) as i32)
        }))
    };
    let looks: Vec<(usize, [[i32; 3]; 256])> = ranked.iter().filter_map(|&(page, _)| small(page).map(|look| (page, look))).collect();
    let kept = &looks[..looks.len().min(16)];
    let id_of = |page: usize| -> u8 {
        if let Some(id) = kept.iter().position(|k| k.0 == page) {
            return id as u8;
        }
        let Some((_, wanted)) = looks.iter().find(|k| k.0 == page) else { return 0 };
        let apart = |look: &[[i32; 3]; 256]| look.iter().zip(wanted).map(|(a, b)| (0..3).map(|c| i64::from(a[c] - b[c]).pow(2)).sum::<i64>()).sum::<i64>();
        (0..kept.len()).min_by_key(|&i| apart(&kept[i].1)).unwrap_or(0) as u8
    };
    let mut texlo = vec![0u8; 4096];
    for (id, (_, look)) in kept.iter().enumerate() {
        for (i, &rgb) in look.iter().enumerate() {
            let (u, v) = (i % 16, i / 16);
            let chosen = colour(rgb);
            texlo[v * 256 + id * 16 + u] = chosen;
        }
    }

    // Map: 0 is open, 1..=63 a wall, 128.. a door.
    let doors = &world.doors;
    if doors.len() > 64 {
        return Err("more than 64 doors".into());
    }
    let mut cells = vec![0u8; 4096];
    let mut walls: Vec<u16> = Vec::new();
    for (at, &tile) in map.walls.iter().enumerate() {
        let (x, z) = (at % 64, at / 64);
        let edge = x == 0 || z == 0 || x == 63 || z == 63;
        let tile = if edge && !world.is_wall_tile(tile) { 1 } else { tile };
        if world.is_wall_tile(tile) {
            let kind = walls.iter().position(|&t| t == tile).unwrap_or_else(|| {
                walls.push(tile);
                walls.len() - 1
            });
            cells[at] = kind as u8 + 1;
        } else if let Some(door) = doors.iter().position(|d| d.tile == (x as i32, z as i32)) {
            cells[at] = 128 + door as u8;
        }
    }
    if walls.len() > 63 {
        return Err("more than 63 kinds of wall".into());
    }
    // Per wall kind: the texture of its north/south faces and of its east/west faces.
    let mut wall_ns = vec![0u8; 64];
    let mut wall_ew = vec![0u8; 64];
    for (kind, &tile) in walls.iter().enumerate() {
        let page = (usize::from(tile) - 1) * 2;
        wall_ns[kind + 1] = id_of(page) * 16;
        wall_ew[kind + 1] = id_of(page + 1) * 16;
    }
    let door_tex: Vec<u8> = (0..64).map(|i| doors.get(i).map_or(0, |d| id_of(d.page + usize::from(d.vertical)) * 16)).collect();
    let door_vertical: Vec<u8> = (0..64).map(|i| doors.get(i).map_or(0, |d| u8::from(d.vertical))).collect();

    // The same by page, for the sets with all of them.
    let place_of = |page: usize| looks.iter().position(|l| l.0 == page).unwrap_or(0);
    let page_ns: Vec<usize> = (0..64).map(|k| if k == 0 || k > walls.len() { 0 } else { place_of((usize::from(walls[k - 1]) - 1) * 2) }).collect();
    let page_ew: Vec<usize> = (0..64).map(|k| if k == 0 || k > walls.len() { 0 } else { place_of((usize::from(walls[k - 1]) - 1) * 2 + 1) }).collect();
    let page_door: Vec<usize> = (0..64).map(|i| doors.get(i).map_or(0, |d| place_of(d.page + usize::from(d.vertical)))).collect();
    let jambs = [(place_of(100), usize::from(id_of(100))), (place_of(101), usize::from(id_of(101)))];
    let faces = regions::Faces { cells: &cells, ns: &page_ns, ew: &page_ew, doors: &page_door[..doors.len()], jambs };
    let unlike = |a: usize, b: usize| (0..256).map(|i| (0..3).map(|c| i64::from(looks[a].1[i][c] - looks[b].1[i][c]).pow(2)).sum::<i64>()).sum::<i64>() / 256;
    let regions = regions::choose(&faces, looks.len(), unlike);

    // Start: the program's angles are 1024 to the turn, 0 east, a quarter south.
    let yaw = world.spawn.yaw;
    let angle = ((-yaw.cos()).atan2(-yaw.sin()) / TAU * 1024.0).round() as i32 & 1023;
    let start_x = (world.spawn.position.x * 256.0) as u16;
    let start_z = (world.spawn.position.z * 256.0) as u16;

    let mut s = String::from("; Generated from the user's game data. Do not commit.\n");
    let _ = writeln!(s, "START_X = {start_x}\nSTART_Z = {start_z}\nSTART_ANGLE = {angle}\nDOORS = {}\nJAMB_NS = {}\nJAMB_EW = {}", doors.len(), id_of(100) * 16, id_of(101) * 16);
    let secrets: Vec<(i32, i32)> = world.pushwalls.iter().map(|w| w.origin).filter(|&(x, z)| (1..64).contains(&cells[z as usize * 64 + x as usize])).collect();
    let _ = writeln!(s, "SECRETS = {}", secrets.len());
    let floor = game.definition.as_ref().and_then(|d| d.maps.get(&map.number)?.level).unwrap_or(1);
    let _ = writeln!(s, "FLOOR_NUMBER = {floor}");
    let _ = writeln!(s, "CEILPAIR = ${:02x}", CEILING << 4 | CEILING);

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
    bytes(&mut s, "wall_ns", &wall_ns);
    bytes(&mut s, "wall_ew", &wall_ew);
    bytes(&mut s, "door_tex", &door_tex);
    bytes(&mut s, "door_vert", &door_vertical);
    bytes(&mut s, "door_x", &(0..64).map(|i| doors.get(i).map_or(0, |d| d.tile.0 as u8)).collect::<Vec<_>>());
    bytes(&mut s, "door_z", &(0..64).map(|i| doors.get(i).map_or(0, |d| d.tile.1 as u8)).collect::<Vec<_>>());
    bytes(&mut s, "secret_x", &secrets.iter().map(|d| d.0 as u8).collect::<Vec<_>>());
    bytes(&mut s, "secret_z", &secrets.iter().map(|d| d.1 as u8).collect::<Vec<_>>());
    // Quarter squares: a*b = sq(a+b) - sq(|a-b|).
    let square: Vec<u16> = (0..512u32).map(|n| (n * n / 4) as u16).collect();
    s.push_str(".align 256\n");
    bytes(&mut s, "sq_lo", &square.iter().map(|&q| q as u8).collect::<Vec<_>>());
    bytes(&mut s, "sq_hi", &square.iter().map(|&q| (q >> 8) as u8).collect::<Vec<_>>());
    // The same, centred: nsq[i] = sq(i - 255).
    let centred: Vec<u16> = (0..512i32).map(|i| ((i - 255).pow(2) / 4) as u16).collect();
    bytes(&mut s, "nsq_lo", &centred.iter().map(|&q| q as u8).collect::<Vec<_>>());
    bytes(&mut s, "nsq_hi", &centred.iter().map(|&q| (q >> 8) as u8).collect::<Vec<_>>());

    // Distance in 32nds of a tile to painter number.
    let height: Vec<u8> = (0..512)
        .map(|i| {
            let wanted = SCALE / (((i as f64) + 0.5) / 32.0).max(0.2);
            (0..HEIGHTS.len()).min_by(|&a, &b| (HEIGHTS[a] as f64 - wanted).abs().total_cmp(&(HEIGHTS[b] as f64 - wanted).abs())).unwrap_or(0) as u8
        })
        .collect();
    s.push_str(".segment \"HEIGHTS\"\n");
    bytes(&mut s, "height_tab", &height);
    // The upper nibbles are made from these when the program starts.
    s.push_str(".segment \"TEXTURES\"\n");
    bytes(&mut s, "texlo", &texlo);
    let hud_check = hud::status_bar(&game, &mut s)?;
    let _ = writeln!(s, "TEXELS = {}", things::TEXELS);
    let mut pictures = things::Pictures::new();
    let (blocking, thing_list) = things::write(&game, &world, &mut pictures, &mut s)?;
    let actor_list = actors::write(&game, &world, &mut pictures, &mut s)?;
    pictures.write(&mut s)?;
    // A blocking thing: rays pass it, nobody walks through it.
    for (x, z) in blocking {
        let at = z as usize * 64 + x as usize;
        if cells[at] == 0 {
            cells[at] = FIXTURE;
        }
    }
    s.push_str(".segment \"MAP\"\n");
    bytes(&mut s, "map", &cells);
    hud::weapons(&game, &mut s)?;

    // For the RAM expansion: the pages that have no place among the sixteen, two dots to a byte, and the sets.
    let mut extra = Vec::new();
    for (_, look) in looks.iter().skip(16) {
        for pair in look.chunks(2) {
            extra.push(colour(pair[0]) << 4 | colour(pair[1]));
        }
    }
    let _ = writeln!(s, "PAGES = {}\nSETS = {}", looks.len(), regions.sets.len());
    s.push_str(".segment \"TABLES\"\n");
    bytes(&mut s, "region_set", &regions.of_region);
    s.push_str(".segment \"REUINIT\"\n");
    bytes(&mut s, "extra_pages", &extra);
    let pages_of: Vec<u8> = regions.sets.iter().flat_map(|set| set.iter().map(|&p| p as u8)).collect();
    bytes(&mut s, "set_pages", &pages_of);
    for (number, slot) in regions.slot.iter().enumerate() {
        bytes(&mut s, &format!("set_slot{number}"), slot);
    }
    for (name, part) in [("lo", "<"), ("hi", ">")] {
        let list: Vec<String> = (0..regions.sets.len()).map(|i| format!("{part}set_slot{i}")).collect();
        let _ = writeln!(s, "set_slot_{name}:\n    .byte {}", list.join(","));
    }
    let as_bytes = |list: &[usize]| list.iter().map(|&p| p as u8).collect::<Vec<_>>();
    bytes(&mut s, "page_ns", &as_bytes(&page_ns));
    bytes(&mut s, "page_ew", &as_bytes(&page_ew));
    bytes(&mut s, "page_door", &as_bytes(&page_door));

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

    // Columns of screen for a tile across, 256 to the column, for every distance in 16ths of a tile.
    let zoom: Vec<u16> = (0..=192).map(|d| (109227.0 / f64::from(d.max(4))).round() as u16).collect();
    s.push_str(".segment \"TABLES\"\n");
    bytes(&mut s, "zoom_lo", &zoom.iter().map(|&z| z as u8).collect::<Vec<_>>());
    bytes(&mut s, "zoom_hi", &zoom.iter().map(|&z| (z >> 8) as u8).collect::<Vec<_>>());

    fs::create_dir_all(&build)?;
    fs::write(build.join("data.inc"), s)?;
    fs::write(build.join("painters.inc"), p)?;
    // For the checks on the PC.
    fs::write(build.join("map.bin"), &cells)?;
    fs::write(build.join("hud.bin"), &hud_check)?;
    fs::write(build.join("tex.bin"), &texlo)?;
    let meta: Vec<u8> = [wall_ns, wall_ew, door_tex, door_vertical].concat();
    fs::write(build.join("meta.bin"), meta)?;
    let list = |v: Vec<String>| v.join(", ");
    fs::write(
        build.join("meta.json"),
        format!(
            "{{\"start\": [{start_x}, {start_z}, {angle}], \"region_set\": {:?}, \"set_pages\": {:?}, \"set_slot\": {:?}, \"page_colours\": {:?}, \"page_ns\": {:?}, \"page_ew\": {:?}, \"page_door\": {:?}, \"jamb\": [{}, {}], \"heights\": [{}], \"doors\": [{}], \"secrets\": [{}], \"floor\": \"{}\", \"wall_pages\": {}, \"textures\": {}, \"things\": [{thing_list}], \"actors\": [{actor_list}], \"texels\": {}, \"pictures\": [{}]}}\n",
            regions.of_region,
            regions.sets.iter().map(|s| s.to_vec()).collect::<Vec<_>>(),
            regions.slot,
            looks.iter().map(|l| l.1.iter().map(|&rgb| colour(rgb)).collect::<Vec<u8>>()).collect::<Vec<_>>(),
            page_ns,
            page_ew,
            page_door,
            id_of(100) * 16,
            id_of(101) * 16,
            list(HEIGHTS.iter().map(ToString::to_string).collect()),
            list(doors.iter().map(|d| format!("[{}, {}, {}]", d.tile.0, d.tile.1, u8::from(d.vertical))).collect()),
            list(secrets.iter().map(|d| format!("[{}, {}]", d.0, d.1)).collect()),
            map.name,
            looks.len(),
            kept.len(),
            things::TEXELS,
            pictures.list(),
        ),
    )?;
    println!("{}: {} kinds of wall, {} doors, {} wall pages in {} textures", map.name, walls.len(), doors.len(), looks.len(), kept.len());
    Ok(())
}
