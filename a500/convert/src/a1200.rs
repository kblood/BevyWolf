//! The data of the Amiga 1200 version (`a1200/`): every floor of the user's own game files, the pages they show in the
//! game's own 256 colours at full size, the status bar, the menu pictures, sounds, music and the tables of the caster.
//! All big-endian. Everything written holds game data and stays on this computer.
//!
//! wolf-a500-convert --a1200 <game data folder> <output folder>
//!
//! | file        | holds                                                                        |
//! |-------------|------------------------------------------------------------------------------|
//! | common.dat  | tables, palette, status bar, weapons, font, table of sounds                  |
//! | sounds.dat  | 8-bit signed samples                                                         |
//! | pages.dat   | wall pages (64x64, column by column) and pictures as runs                    |
//! | floorNN.dat | one floor                                                                    |
//! | pics.dat    | whole screens in 8 interleaved bitplanes                                     |
//! | music.dat   | songs as notes for Paula, with a waveform for every instrument               |

use std::collections::{BTreeMap, HashMap};
use std::error::Error;
use std::f64::consts::TAU;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use wolf_core::data::WolfData;
use wolf_core::palette::wolf3d_palette;
use wolf_core::rng::Rng;
use wolf_core::world::{EnemyKind, ItemKind, Key, Lock, World};

use crate::music;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// Columns of the view; each is shown two dots wide.
pub const COLUMNS: usize = 160;
/// Angles in a full turn of the caster.
const ANGLES: usize = 4096;
/// The tangent of half the angle of view.
const TAN_HALF: f64 = 0.75;

/// Sounds the program names, in its order (`SND_...` in data.h): the name in the data, and the channel it plays on.
pub const SOUNDS: [&str; 62] = [
    "ATKPISTOLSND", "ATKMACHINEGUNSND", "ATKGATLINGSND", "ATKKNIFESND", "OPENDOORSND", "CLOSEDOORSND", "NOWAYSND", "PUSHWALLSND",
    "TAKEDAMAGESND", "PLAYERDEATHSND", "HALTSND", "DOGBARKSND", "SCHUTZADSND", "SPIONSND", "GUTENTAGSND", "SCHABBSHASND",
    "TOT_HUNDSND", "DIESND", "EINESND", "KEINSND", "ERLAUBENSND", "NAZIFIRESND", "SSFIRESND", "BOSSFIRESND", "DOGATTACKSND",
    "MISSILEFIRESND", "FLAMETHROWERSND", "MISSILEHITSND", "DEATHSCREAM1SND", "DEATHSCREAM2SND", "DEATHSCREAM4SND",
    "DEATHSCREAM5SND", "DEATHSCREAM8SND", "NEINSOVASSND", "AHHHGSND", "LEBENSND", "DOGDEATHSND", "MUTTISND", "MEINSND",
    "MEINGOTTSND", "DONNERSND", "ROSESND", "HITLERHASND", "SCHEISTSND", "EVASND", "LEVELDONESND", "GETKEYSND", "GETAMMOSND",
    "GETMACHINESND", "GETGATLINGSND", "HEALTH1SND", "HEALTH2SND", "BONUS1SND", "BONUS2SND", "BONUS3SND", "BONUS4SND",
    "BONUS1UPSND", "SLURPIESND", "YEAHSND", "MECHSTEPSND", "MOVEGUN2SND", "ESCPRESSEDSND",
];

/// What a thing gives when walked over; 0 for scenery.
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

fn index_of(colours: &HashMap<[u8; 3], u8>, rgba: &[u8]) -> u8 {
    colours.get(&[rgba[0], rgba[1], rgba[2]]).copied().unwrap_or(0)
}

/// Colour numbers by colour, the first of equals.
fn colour_table() -> HashMap<[u8; 3], u8> {
    let mut table = HashMap::new();
    for (i, c) in wolf3d_palette().iter().enumerate().take(256) {
        table.entry([c[0], c[1], c[2]]).or_insert(i as u8);
    }
    table
}

#[derive(Default)]
pub struct Bytes(pub Vec<u8>);

impl Bytes {
    pub fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    pub fn u16(&mut self, v: u16) {
        self.0.extend(v.to_be_bytes());
    }
    pub fn u32(&mut self, v: u32) {
        self.0.extend(v.to_be_bytes());
    }
    fn even(&mut self) {
        while self.0.len() % 4 != 0 {
            self.0.push(0);
        }
    }
}

/// A file of named sections: a count, that many offsets, then the sections.
pub struct Sections {
    pub list: Vec<(String, Vec<u8>)>,
}

impl Sections {
    pub fn add(&mut self, name: &str, bytes: Vec<u8>) {
        self.list.push((name.to_owned(), bytes));
    }
    pub fn write(&self, path: &Path, header: &mut String, prefix: &str) -> Result<()> {
        let mut out = Bytes::default();
        let mut at = self.list.len() * 4;
        for (i, (name, bytes)) in self.list.iter().enumerate() {
            let _ = writeln!(header, "#define {prefix}_{name} {i}");
            out.u32(at as u32);
            at += bytes.len().next_multiple_of(4);
        }
        for (_, bytes) in &self.list {
            out.0.extend_from_slice(bytes);
            out.even();
        }
        fs::write(path, &out.0)?;
        Ok(())
    }
}

/// An opaque picture as 8 interleaved bitplanes, `width` a multiple of 8.
pub fn planar(pixels: &[u8], width: usize) -> Vec<u8> {
    let mut out = Vec::new();
    for row in pixels.chunks(width) {
        for plane in 0..8 {
            for byte in row.chunks(8) {
                out.push(byte.iter().enumerate().fold(0, |b, (x, &c)| b | (c >> plane & 1) << (7 - x)));
            }
        }
    }
    out
}

/// A wall page column by column (64 columns of 64), or a picture as a table of columns and runs.
fn page_bytes(game: &WolfData, colours: &HashMap<[u8; 3], u8>, page: usize) -> Result<Vec<u8>> {
    let picture = game.vswap.page(page).ok_or_else(|| format!("page {page} is missing"))?;
    if picture.size != 64 {
        return Err(format!("page {page} is not 64 by 64").into());
    }
    let at = |x: usize, y: usize| &picture.rgba[(y * 64 + x) * 4..(y * 64 + x) * 4 + 4];
    if page < game.vswap.sprite_page {
        return Ok((0..64).flat_map(|x| (0..64).map(move |y| (x, y))).map(|(x, y)| index_of(colours, at(x, y))).collect());
    }
    // 64 words: where each column's runs begin (0: none). A run: first row, rows, texels. 255 ends a column.
    let mut offsets = [0u16; 64];
    let mut runs = Vec::new();
    for x in 0..64 {
        let mut y = 0;
        let start = 128 + runs.len();
        let mut any = false;
        while y < 64 {
            if at(x, y)[3] < 128 {
                y += 1;
                continue;
            }
            let first = y;
            while y < 64 && at(x, y)[3] >= 128 {
                y += 1;
            }
            runs.push(first as u8);
            runs.push((y - first) as u8);
            runs.extend((first..y).map(|row| index_of(colours, at(x, row))));
            any = true;
        }
        if any {
            offsets[x] = start as u16;
            runs.push(255);
        }
    }
    let mut out = Bytes::default();
    for o in offsets {
        out.u16(o);
    }
    out.0.extend(runs);
    out.even();
    Ok(out.0)
}

/// Sixteen directions, 0 east and on through south.
fn sixteenth(x: f64, z: f64) -> u8 {
    ((z.atan2(x) / TAU * 16.0).round() as i32 & 15) as u8
}

/// The facts about one kind of actor and its pictures.
struct Kind {
    name: String,
    facts: Vec<u8>,
    pages: Vec<usize>,
}

/// Pictures of a kind: 0..8 standing, 8..40 four steps of eight, 40..42 hurt, 42..47 attacking, 48..56 dying.
pub const KIND_PICTURES: usize = 56;

fn sound_number(name: &str) -> u8 {
    SOUNDS.iter().position(|s| s.eq_ignore_ascii_case(name)).map_or(255, |i| i as u8)
}

fn kind_of(game: &WolfData, name: &str, kind: EnemyKind) -> Result<Kind> {
    let definition = game.definition.as_ref().ok_or("no game definition")?;
    let profile = definition.actors.get(name).ok_or_else(|| format!("no actor {name}"))?;
    let stand = profile.sprite_page.ok_or("an actor without pictures")?;
    let mut pages = vec![0usize; KIND_PICTURES];
    let views = |base: usize| (0..8).map(move |v| base + if profile.rotates { v } else { 0 });
    let steps = profile.walk_frames.len().clamp(1, 4);
    for (slot, page) in views(stand).enumerate() {
        pages[slot] = page;
    }
    for step in 0..4 {
        let base = profile.walk_frames.get(step % steps).map_or(stand, |f| f.page);
        for (v, page) in views(base).enumerate() {
            pages[8 + step * 8 + v] = page;
        }
    }
    for i in 0..2 {
        pages[40 + i] = profile.pain_frames.get(i).or(profile.pain_frames.last()).map_or(stand, |f| f.page);
    }
    let attacks = profile.attack_frames.len().clamp(1, 5);
    for i in 0..5 {
        pages[42 + i] = profile.attack_frames.get(i.min(attacks - 1)).map_or(stand, |f| f.page);
    }
    pages[47] = pages[42];
    let dying = profile.death_frames.len().clamp(1, 8);
    for i in 0..8 {
        pages[48 + i] = profile.death_frames.get(i.min(dying - 1)).map_or(stand, |f| f.page);
    }

    let pace = |tiles: f64| (tiles * 256.0 / 50.0).round().clamp(1.0, 60.0) as u8;
    let boss = kind == EnemyKind::Boss;
    let dog = kind == EnemyKind::Dog;
    let alert = profile.alert_sound.as_deref().map_or(255, sound_number);
    let shot = match (dog, boss, name) {
        (_, _, "schabbs") => 255,
        (_, _, "giftmacher" | "fatface") => sound_number("MISSILEFIRESND"),
        (_, _, "fakehitler") => sound_number("FLAMETHROWERSND"),
        (true, ..) => sound_number("DOGATTACKSND"),
        _ if name == "ss" => sound_number("SSFIRESND"),
        (_, true, _) => sound_number("BOSSFIRESND"),
        _ => sound_number("NAZIFIRESND"),
    };
    let death = sound_number(match (name, kind) {
        ("hans", _) => "MUTTISND",
        ("gretel", _) => "MEINSND",
        ("schabbs", _) => "MEINGOTTSND",
        ("giftmacher", _) => "DONNERSND",
        ("fatface", _) => "ROSESND",
        ("fakehitler", _) => "HITLERHASND",
        ("mechahitler", _) => "SCHEISTSND",
        ("hitler", _) => "EVASND",
        (_, EnemyKind::Guard) => "DEATHSCREAM1SND",
        (_, EnemyKind::Officer) => "NEINSOVASSND",
        (_, EnemyKind::Mutant) => "AHHHGSND",
        (_, EnemyKind::Ss) => "LEBENSND",
        _ => "DOGDEATHSND",
    });
    let score: u16 = match (name, kind) {
        ("fakehitler", _) => 20,
        (_, EnemyKind::Officer) => 4,
        (_, EnemyKind::Mutant) => 7,
        (_, EnemyKind::Dog) => 2,
        (_, EnemyKind::Ss) => 5,
        (_, EnemyKind::Boss) => 50,
        _ => 1,
    };
    let drop = match (name, kind) {
        ("hans" | "gretel", _) => 3,
        (_, EnemyKind::Ss) => 2,
        (_, EnemyKind::Guard | EnemyKind::Officer | EnemyKind::Mutant) => 1,
        _ => 0,
    };
    let projectile = match profile.attack_projectile.as_deref() {
        Some("needle") => 1,
        Some("fire") => 2,
        Some("rocket") => 3,
        _ => 0,
    };
    let victory = profile.victory_delay.is_some();
    let flags = u8::from(dog) | u8::from(boss) << 1 | u8::from(profile.rotates) << 2 | u8::from(projectile == 1 || projectile == 3) << 3 | u8::from(victory) << 4;
    // Tics of 70 to fiftieths.
    let fifties = |tics: u32| ((tics * 5 + 3) / 7).clamp(1, 255) as u8;
    let mut facts = Bytes::default();
    for level in 0..4 {
        facts.u16(profile.health.get(level).or(profile.health.last()).copied().unwrap_or(25).max(1) as u16);
    }
    facts.u8(pace(profile.movement_speed.unwrap_or(if dog { 1.05 } else { 0.55 })));
    facts.u8(pace(definition.objects.values().find(|o| o.actor.as_deref() == Some(name) && o.patrol_speed.is_some()).and_then(|o| o.patrol_speed).unwrap_or(0.55)));
    facts.u8(score as u8);
    facts.u8(flags);
    facts.u8(drop);
    facts.u8(shot);
    facts.u8(alert);
    facts.u8(death);
    facts.u8(projectile);
    facts.u8(255); // the kind that steps out of this one, filled in per floor
    facts.u8(fifties(profile.reaction.map_or(1, |r| r.1)));
    facts.u8(profile.pain_frames.len().min(2) as u8);
    facts.u8(attacks as u8);
    facts.u8(dying as u8);
    facts.u8(profile.attack_frames.first().map_or(12, |f| fifties(f.tics)));
    facts.u8(profile.death_frames.first().map_or(9, |f| fifties(f.tics.max(1))));
    Ok(Kind { name: name.to_owned(), facts: facts.0, pages })
}

/// Bytes of one kind's facts in a floor file.
pub const FACT_BYTES: usize = 24;

pub struct Floor {
    pub file: Vec<u8>,
    pub summary: String,
    music: usize,
}

pub fn floor(game: &WolfData, number: usize, songs: &mut Vec<String>) -> Result<Floor> {
    let map = game.maps.get(number).ok_or("no such floor")?.clone();
    if (map.width, map.depth) != (64, 64) {
        return Err("a floor is not 64 by 64".into());
    }
    let definition = game.definition.as_ref().ok_or("no game definition")?;
    let world = World::new(map.clone(), 3, Some(Arc::new(definition.clone())), Rng::seeded(1));
    let details = definition.maps.get(&map.number);

    // Pages by local number: walls first, so that a wall's number fits a byte.
    let mut pages: Vec<usize> = Vec::new();
    fn local(pages: &mut Vec<usize>, page: usize) -> usize {
        pages.iter().position(|&p| p == page).unwrap_or_else(|| {
            pages.push(page);
            pages.len() - 1
        })
    }

    let doors = &world.doors;
    if doors.len() > 64 {
        return Err("more than 64 doors".into());
    }
    let mut cells = vec![0u8; 4096];
    let mut kinds: Vec<u16> = Vec::new();
    fn wall_kind(kinds: &mut Vec<u16>, tile: u16) -> u8 {
        (kinds.iter().position(|&t| t == tile).unwrap_or_else(|| {
            kinds.push(tile);
            kinds.len() - 1
        }) + 1) as u8
    }
    let mut switches = Vec::new();
    for (at, &tile) in map.walls.iter().enumerate() {
        let (x, z) = (at % 64, at / 64);
        let edge = x == 0 || z == 0 || x == 63 || z == 63;
        let tile = if edge && !world.is_wall_tile(tile) { 1 } else { tile };
        if world.is_wall_tile(tile) {
            cells[at] = wall_kind(&mut kinds, tile);
            if let Some(pressed) = definition.elevator_switches.get(&tile) {
                let pressed = pressed.map_or(cells[at], |p| wall_kind(&mut kinds, p));
                switches.push((at as u16, pressed));
            }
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
        wall_tex[kind + 1] = local(&mut pages, page) as u8;
        wall_tex[64 + kind + 1] = local(&mut pages, page + 1) as u8;
    }
    let mut door_info = vec![0u8; 64 * 4];
    let mut door_tex = vec![0u8; 64];
    for (i, door) in doors.iter().enumerate() {
        let lock = match door.lock {
            Lock::Key(Key::Gold) => 1,
            Lock::Key(Key::Silver) => 2,
            Lock::Elevator => 3,
            Lock::None => 0,
        };
        door_info[i * 4..i * 4 + 4].copy_from_slice(&[door.tile.0 as u8, door.tile.1 as u8, u8::from(door.vertical), lock]);
        door_tex[i] = local(&mut pages, door.page + usize::from(door.vertical)) as u8;
    }
    let jambs = [local(&mut pages, 100) as u8, local(&mut pages, 101) as u8];
    let wall_pages = pages.len();

    // Where the elevator leads to the secret floor.
    let mut alternate = vec![0u8; 512];
    for at in 0..4096 {
        if definition.alt_elevator_tiles.contains(&map.walls[at]) || definition.alt_elevator_info_tiles.contains(&map.objects[at]) {
            alternate[at / 8] |= 1 << (at % 8);
        }
    }

    // ---- things ------------------------------------------------------------------------------
    let mut things = Bytes::default();
    let mut thing_count = 0;
    let mut add = |things: &mut Bytes, pages: &mut Vec<usize>, x: i32, z: i32, page: Option<usize>, gives: u8| {
        things.u8(x as u8);
        things.u8(z as u8);
        things.u8(gives);
        things.u8(0);
        things.u16(page.map_or(0xffff, |p| local(pages, p) as u16));
        thing_count += 1;
    };
    for fixture in &world.fixtures {
        let (x, z) = fixture.position.tile();
        add(&mut things, &mut pages, x, z, Some(fixture.page), 0);
        if fixture.blocking && cells[z as usize * 64 + x as usize] == 0 {
            cells[z as usize * 64 + x as usize] = 65;
        }
    }
    let mut treasure = 0u16;
    for item in &world.items {
        let (x, z) = item.position.tile();
        treasure += u16::from(item.counts_as_treasure);
        add(&mut things, &mut pages, x, z, item.page, gives(&item.kind));
    }
    // What the dead leave: a clip from a soldier, a clip (the small one), a machine gun, the gold key.
    let object = |code: u16| definition.objects.get(&code).and_then(|o| o.page);
    let drop_page = |gives: u8| -> usize {
        let code = match gives {
            5 => 49,
            6 => 50,
            _ => 43,
        };
        // The built-in rules name no pickups: the map codes of the original data.
        object(code).unwrap_or(106 + usize::from(code) - 21)
    };
    let drops = [local(&mut pages, drop_page(5)) as u16, local(&mut pages, drop_page(6)) as u16, local(&mut pages, drop_page(12)) as u16];

    // ---- actors -------------------------------------------------------------------------------
    let mut actor_kinds: Vec<Kind> = Vec::new();
    let mut actors = Bytes::default();
    let mut actor_count = 0;
    let mut enemies = world.enemies.iter();
    for (at, code) in map.objects.iter().enumerate() {
        let Some(object) = definition.objects.get(code).filter(|o| o.class == "actor") else { continue };
        let enemy = enemies.next().ok_or("the actors of the floor do not agree")?;
        let (x, z) = enemy.position.tile();
        if (z * 64 + x) as usize != at {
            return Err("the actors of the floor are out of order".into());
        }
        let kind = match actor_kinds.iter().position(|k| k.name == enemy.actor) {
            Some(kind) => kind,
            None => {
                actor_kinds.push(kind_of(game, &enemy.actor, enemy.kind)?);
                actor_kinds.len() - 1
            }
        };
        let face = enemy.facing.map_or(4, |f| sixteenth(f.x, f.z));
        for v in [x as u8, z as u8, kind as u8, face, u8::from(enemy.patrolling), object.difficulty] {
            actors.u8(v);
        }
        actor_count += 1;
    }
    // Those who step out of another.
    let mut i = 0;
    while i < actor_kinds.len() {
        let next = definition.actors.get(&actor_kinds[i].name).and_then(|p| p.morph_actor.clone());
        if let Some(next) = next {
            let to = match actor_kinds.iter().position(|k| k.name == next) {
                Some(to) => to,
                None => {
                    actor_kinds.push(kind_of(game, &next, EnemyKind::Boss)?);
                    actor_kinds.len() - 1
                }
            };
            actor_kinds[i].facts[17] = to as u8;
        }
        i += 1;
    }
    // Shots that fly: needle, fire, rocket. Eight views of the rocket are not used.
    let mut shots = [0xffffu16; 3];
    for (slot, name) in ["needle", "fire", "rocket"].into_iter().enumerate() {
        let thrown = actor_kinds.iter().any(|k| k.facts[16] == slot as u8 + 1);
        if thrown && let Some(page) = definition.projectiles.get(name).and_then(|p| p.sprite_page) {
            shots[slot] = local(&mut pages, page) as u16;
        }
    }
    let mut facts = Bytes::default();
    let mut frames = Bytes::default();
    for kind in &actor_kinds {
        let mut f = kind.facts.clone();
        f.resize(FACT_BYTES, 0);
        facts.0.extend(f);
        for &page in &kind.pages {
            frames.u16(local(&mut pages, page) as u16);
        }
    }

    // Where patrols turn: 0 nothing, else the direction in sixteenths plus one.
    let mut turns = vec![0u8; 4096];
    for (at, code) in map.objects.iter().enumerate() {
        turns[at] = match definition.turns.get(code).map(|n| n.to_uppercase()).as_deref() {
            Some("E") => 1,
            Some("SE") => 3,
            Some("S") => 5,
            Some("SW") => 7,
            Some("W") => 9,
            Some("NW") => 11,
            Some("N") => 13,
            Some("NE") => 15,
            _ => 0,
        };
    }
    let secrets: Vec<u16> = world.pushwalls.iter().map(|w| (w.origin.1 * 64 + w.origin.0) as u16).collect();

    let song = details.and_then(|d| d.music.clone()).unwrap_or_default();
    let music = songs.iter().position(|s| *s == song).unwrap_or_else(|| {
        songs.push(song.clone());
        songs.len() - 1
    });
    let yaw = world.spawn.yaw;
    let angle = ((-yaw.cos()).atan2(-yaw.sin()) / TAU * 2048.0).round() as i32 & 2047;
    let next = |to: Option<usize>| to.map_or(0xff, |t| t as u8);

    let mut out = Sections { list: Vec::new() };
    let mut head = Bytes::default();
    head.u16(doors.len() as u16);
    head.u16(thing_count);
    head.u16(actor_count);
    head.u16(actor_kinds.len() as u16);
    head.u16(pages.len() as u16);
    head.u16(wall_pages as u16);
    head.u16((world.spawn.position.x * 256.0) as u16);
    head.u16((world.spawn.position.z * 256.0) as u16);
    head.u16(angle as u16);
    head.u8(details.and_then(|d| d.ceiling).unwrap_or(29));
    head.u8(details.and_then(|d| d.floor).unwrap_or(25));
    head.u8(jambs[0]);
    head.u8(jambs[1]);
    head.u8(details.and_then(|d| d.episode).unwrap_or(number / 10 + 1) as u8);
    head.u8(details.and_then(|d| d.level).unwrap_or(number % 10 + 1) as u8);
    head.u8(next(details.and_then(|d| d.elevator_to)));
    head.u8(next(details.and_then(|d| d.alt_elevator_to)));
    head.u8(music as u8);
    head.u8(switches.len() as u8);
    head.u16(secrets.len() as u16);
    head.u16(treasure);
    for p in drops {
        head.u16(p);
    }
    for p in shots {
        head.u16(p);
    }
    out.add("HEAD", head.0);
    out.add("MAP", cells);
    out.add("TURNS", turns);
    out.add("ALTERNATE", alternate);
    out.add("WALLTEX", wall_tex);
    out.add("DOORS", door_info);
    out.add("DOORTEX", door_tex);
    let mut s = Bytes::default();
    for (at, pressed) in &switches {
        s.u16(*at);
        s.u8(*pressed);
        s.u8(0);
    }
    out.add("SWITCHES", s.0);
    let mut s = Bytes::default();
    for at in &secrets {
        s.u16(*at);
    }
    out.add("SECRETS", s.0);
    out.add("THINGS", things.0);
    out.add("ACTORS", actors.0);
    out.add("FACTS", facts.0);
    out.add("FRAMES", frames.0);
    let mut s = Bytes::default();
    for p in &pages {
        s.u16(*p as u16);
    }
    out.add("PAGES", s.0);
    let mut file = Bytes::default();
    let mut at = out.list.len() * 4;
    for (_, bytes) in &out.list {
        file.u32(at as u32);
        at += bytes.len().next_multiple_of(4);
    }
    for (_, bytes) in &out.list {
        file.0.extend_from_slice(bytes);
        file.even();
    }
    let summary = format!(
        "floor {number:2}: {} pages ({wall_pages} of walls), {thing_count} things, {actor_count} actors of {} kinds, {} doors, {} secrets",
        pages.len(),
        actor_kinds.len(),
        doors.len(),
        secrets.len()
    );
    Ok(Floor { file: file.0, summary, music })
}

/// The sections of a floor file, in the order `floor` adds them.
pub const FLOOR_SECTIONS: [&str; 14] = ["HEAD", "MAP", "TURNS", "ALTERNATE", "WALLTEX", "DOORS", "DOORTEX", "SWITCHES", "SECRETS", "THINGS", "ACTORS", "FACTS", "FRAMES", "PAGES"];

pub fn convert(game: &WolfData, build: &Path) -> Result<()> {
    let data = build.join("data");
    fs::create_dir_all(&data)?;
    let mut header = String::from("/* Generated from the user's game data. Do not commit. */\n");
    let colours = colour_table();
    let graphics = &game.graphics;
    let hud = graphics.hud.as_ref().ok_or("no status bar in VGAGRAPH")?;
    let graphic = |n: usize| graphics.picture(n).ok_or_else(|| format!("picture {n} is missing"));

    // ---- floors ------------------------------------------------------------------------------
    let mut songs: Vec<String> = Vec::new();
    // Menus and the end of a floor have their own songs, at fixed places.
    for name in ["NAZI_NOR_MUS", "WONDERIN_MUS", "ENDLEVEL_MUS", "URAHERO_MUS"] {
        songs.push(name.to_owned());
    }
    let mut needed: BTreeMap<usize, ()> = BTreeMap::new();
    let floors = game.maps.len().min(100);
    for number in 0..floors {
        let f = floor(game, number, &mut songs)?;
        let _ = f.music;
        let at = |i: usize| u32::from_be_bytes(f.file[i * 4..i * 4 + 4].try_into().unwrap()) as usize;
        let head = at(0);
        let count = usize::from(u16::from_be_bytes([f.file[head + 8], f.file[head + 9]]));
        let list = at(13);
        for i in 0..count {
            needed.insert(usize::from(u16::from_be_bytes([f.file[list + 2 * i], f.file[list + 2 * i + 1]])), ());
        }
        fs::write(data.join(format!("floor{number:02}.dat")), &f.file)?;
        println!("{}", f.summary);
    }
    for (i, name) in FLOOR_SECTIONS.iter().enumerate() {
        let _ = writeln!(header, "#define F_{name} {i}");
    }
    let _ = writeln!(header, "#define FLOOR_SECTIONS {}", FLOOR_SECTIONS.len());
    let _ = writeln!(header, "#define FLOOR_COUNT {floors}");
    let _ = writeln!(header, "#define FACT_BYTES {FACT_BYTES}");
    let _ = writeln!(header, "#define KIND_PICTURES {KIND_PICTURES}");

    // ---- weapons ------------------------------------------------------------------------------
    let definition = game.definition.as_ref().ok_or("no game definition")?;
    let mut weapon_pages = Vec::new();
    for number in 0..4u8 {
        let w = definition.weapons.get(&number).ok_or("a weapon is missing")?;
        weapon_pages.extend(w.idle_page);
        weapon_pages.extend(w.fire_frames.iter().map(|f| f.page));
    }
    for &p in &weapon_pages {
        needed.insert(p, ());
    }

    // ---- pages -------------------------------------------------------------------------------
    let top = needed.keys().max().map_or(0, |m| m + 1);
    let mut table = Bytes::default();
    let mut body = Vec::new();
    table.u32(top as u32);
    let base = 4 + (top + 1) * 4;
    let mut largest = 0;
    for page in 0..top {
        table.u32((base + body.len()) as u32);
        if needed.contains_key(&page) {
            let bytes = page_bytes(game, &colours, page)?;
            largest = largest.max(bytes.len());
            body.extend(bytes);
        }
    }
    table.u32((base + body.len()) as u32);
    table.0.extend(&body);
    fs::write(data.join("pages.dat"), &table.0)?;
    let _ = writeln!(header, "#define PAGE_COUNT {top}");
    println!("pages: {} used, {} bytes, the largest {largest}", needed.len(), body.len());

    // ---- common ------------------------------------------------------------------------------
    let mut common = Sections { list: Vec::new() };
    let palette = wolf3d_palette();
    common.add("PALETTE", palette.iter().take(256).flat_map(|c| [c[0], c[1], c[2]]).collect());
    let turn = |i: usize| i as f64 / ANGLES as f64 * TAU;
    let mut s = Bytes::default();
    for i in 0..ANGLES {
        s.u16((turn(i).sin() * 16384.0).round() as i16 as u16);
    }
    common.add("SIN", s.0);
    let mut s = Bytes::default();
    for i in 0..ANGLES {
        s.u16((256.0 / turn(i).cos().abs().max(1e-9)).round().min(32000.0) as u16);
    }
    common.add("DELTA", s.0);
    let focal = COLUMNS as f64 / 2.0 / TAN_HALF;
    let offsets: Vec<f64> = (0..COLUMNS).map(|i| ((i as f64 + 0.5 - COLUMNS as f64 / 2.0) / focal).atan()).collect();
    let mut s = Bytes::default();
    for o in &offsets {
        s.u16((o / TAU * ANGLES as f64).round() as i16 as u16);
    }
    common.add("COLANGLE", s.0);
    let mut s = Bytes::default();
    for o in &offsets {
        s.u16((o.cos() * 32767.0).round() as u16);
    }
    common.add("COLCOS", s.0);
    let _ = writeln!(header, "#define FOCAL {}", focal.round() as u32);
    let _ = writeln!(header, "#define COLUMNS {COLUMNS}");

    // The status bar, with the blank key places.
    let bar = graphic(hud.status_bar)?;
    if (bar.width, bar.height) != (320, 40) {
        return Err("the status bar is not 320 by 40".into());
    }
    common.add("BAR", planar(&bar.pixels, 320));
    let strip = |from: usize, count: usize, size: (usize, usize)| -> Result<Vec<u8>> {
        let mut out = Vec::new();
        for n in 0..count {
            let p = graphic(from + n)?;
            if (p.width, p.height) != size {
                return Err(format!("picture {} has an unexpected size", from + n).into());
            }
            out.extend(planar(&p.pixels, p.width));
        }
        Ok(out)
    };
    common.add("DIGITS", strip(hud.digits, 11, (8, 16))?);
    common.add("FACES", strip(hud.faces, 22, (24, 32))?);
    common.add("KEYS", strip(hud.keys, 3, (8, 16))?);
    common.add("WEAPONICONS", strip(hud.weapons, 4, (48, 24))?);
    let mut s = Bytes::default();
    for &p in &weapon_pages {
        s.u16(p as u16);
    }
    common.add("WEAPONPAGES", s.0);

    // The font of the menus: height, then for each of the letters 32..127 a width and its rows as bits (16 wide).
    let font = graphics.fonts.get(1).or(graphics.fonts.first()).ok_or("no font")?;
    let mut s = Bytes::default();
    s.u16(font.height as u16);
    for code in 32u8..128 {
        let glyph = font.glyph(char::from(code));
        let width = glyph.map_or(0, |g| g.width.min(16));
        s.u16(width as u16);
        for y in 0..font.height {
            let row = glyph.map_or(0u16, |g| (0..width).filter(|x| g.ink.get(y * g.width + x).is_some_and(|&p| p != 0)).fold(0, |b, x| b | 0x8000 >> x));
            s.u16(row);
        }
    }
    let _ = writeln!(header, "#define FONT_HEIGHT {}", font.height);
    common.add("FONT", s.0);

    // ---- sounds ------------------------------------------------------------------------------
    let mut samples: Vec<u8> = Vec::new();
    let mut table = Bytes::default();
    let clock = 3_546_895u32;
    for (i, name) in SOUNDS.iter().enumerate() {
        let _ = writeln!(header, "#define SND_{} {i}", name.trim_end_matches("SND"));
        let (mut pcm, rate): (Vec<u8>, u32) = match game.vswap.digital_sound_by_name(name) {
            Some(sound) => (sound.iter().map(|&s| s ^ 0x80).collect(), game.vswap.options.sample_rate),
            None => match game.audio.effects.get(&name.to_lowercase()) {
                Some(effect) => {
                    let rendered = effect.render();
                    let peak = rendered.iter().fold(0.01f32, |m, v| m.max(v.abs()));
                    // Half the rate is enough for the chip's effects.
                    (crate::music::reduce(&rendered, rendered.len().div_ceil(2), false).iter().map(|v| (v / peak * 100.0).round() as i8 as u8).collect(), wolf_core::audio::RENDER_RATE / 2)
                }
                None => (Vec::new(), 8000),
            },
        };
        pcm.truncate(60000);
        pcm.truncate(pcm.len() & !1);
        table.u32(samples.len() as u32);
        table.u16((pcm.len() / 2) as u16);
        table.u16(((clock + rate / 2) / rate) as u16);
        samples.extend(pcm);
    }
    let _ = writeln!(header, "#define SOUND_COUNT {}", SOUNDS.len());
    common.add("SOUNDTABLE", table.0);
    fs::write(data.join("sounds.dat"), &samples)?;
    println!("sounds: {} bytes", samples.len());
    common.write(&data.join("common.dat"), &mut header, "C")?;

    // ---- whole screens ------------------------------------------------------------------------
    let art = graphics.menu_art().ok_or("no menu pictures")?;
    let title = hud.title.ok_or("no title picture")?;
    let mut pics = Sections { list: Vec::new() };
    let whole = |n: usize| -> Result<Vec<u8>> {
        let p = graphic(n)?;
        Ok(planar(&p.pixels, p.width))
    };
    pics.add("TITLE", whole(title)?);
    pics.add("OPTIONS", whole(art.options)?);
    pics.add("CURSOR", whole(art.cursor)?);
    pics.add("SKILLS", strip(art.skills, 4, (24, 32))?);
    // The single-episode menu goes directly to difficulty selection.
    pics.add("EPISODES", strip(art.episodes, (floors / 10).clamp(1, 6), (48, 24))?);
    pics.add("READY", match art.ready {
        Some(n) => whole(n)?,
        None => Vec::new(),
    });
    pics.write(&data.join("pics.dat"), &mut header, "P")?;

    // ---- music ---------------------------------------------------------------------------------
    let tracks: Vec<_> = songs.iter().map(|name| game.audio.songs.get(&name.to_lowercase()).map(Vec::as_slice).unwrap_or(&[])).collect();
    let music = music::convert(&tracks);
    println!("music: {} songs, {} bytes", songs.len(), music.len());
    fs::write(data.join("music.dat"), &music)?;
    let _ = writeln!(header, "#define SONG_MENU 1\n#define SONG_TITLE 0\n#define SONG_ENDLEVEL 2\n#define SONG_ENDGAME 3");

    fs::write(build.join("data.h"), header)?;
    Ok(())
}
