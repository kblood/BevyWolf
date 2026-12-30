//! One floor as the loader of the C64 program reads it from the cartridge: a stream of records, each a number that
//! says what it is (asm/level.s), two bytes of length and the bytes. Its things and pictures stay in the cartridge.

use std::collections::BTreeMap;
use std::error::Error;
use std::f64::consts::TAU;

use wolf_core::data::WolfData;
use wolf_core::rng::Rng;
use wolf_core::world::{Key, Lock, World};

use crate::actors::{self, MAXACTORS};
use crate::regions;
use crate::rom::{At, Rom};
use crate::things::{self, Library, Pictures};
use crate::{FLOOR_SIDE, SKILL, look};

/// Cells of the map: 0 open, 1..=63 a wall, 64 the wall on the move, 65 a blocking thing, 128.. a door.
const FIXTURE: u8 = 65;
const SWITCH: u16 = 21;
const PRESSED: u16 = 22;
const MAXSECRETS: usize = 192;
const HEADER: usize = 48;

/// The records, by number. asm/level.s has where each goes.
mod record {
    pub const HEADER: u8 = 1;
    pub const MAP: u8 = 2;
    pub const WALL_NS: u8 = 3;
    pub const WALL_EW: u8 = 4;
    pub const DOOR_TEX: u8 = 5;
    pub const DOOR_VERT: u8 = 6;
    pub const DOOR_X: u8 = 7;
    pub const DOOR_Z: u8 = 8;
    pub const DOOR_LOCK: u8 = 9;
    pub const SECRET_X: u8 = 10;
    pub const SECRET_Z: u8 = 11;
    pub const ACTORS: u8 = 12; // to 16: column, row, kind, direction, patrol
    pub const TURN_X: u8 = 17;
    pub const TURN_FACE: u8 = 18;
    pub const TURN_ROW: u8 = 19;
    pub const ROW_LO: u8 = 20;
    pub const ROW_HI: u8 = 21;
    pub const PICTURE_BANK: u8 = 22;
    pub const PICTURE_LO: u8 = 23;
    pub const PICTURE_HI: u8 = 24;
    pub const ACTOR_PICTURES: u8 = 25;
    pub const KINDS: u8 = 26;
    pub const REGION_SET: u8 = 27;
    pub const PAGES: u8 = 28;
    pub const SET_PAGES: u8 = 29;
    pub const SET_SLOT: u8 = 30;
    pub const PAGE_LIST: u8 = 31;
}

/// Par times in seconds, floors 1 to 8 of each episode, as WolfSharp's `WL6.xml` has them (GPL-3.0-or-later). The boss
/// and secret floors have none.
const PAR: [[u16; 8]; 6] = [
    [90, 120, 120, 210, 180, 180, 150, 150],
    [90, 210, 180, 120, 240, 360, 60, 180],
    [90, 90, 150, 150, 210, 150, 120, 360],
    [120, 120, 90, 60, 270, 210, 120, 270],
    [150, 90, 150, 150, 240, 180, 270, 210],
    [390, 240, 270, 360, 300, 330, 330, 510],
];

/// The number of a floor's track.
pub fn music_of(game: &WolfData, index: usize) -> u8 {
    let Some(definition) = game.definition.as_ref() else { return 0 };
    let name = game.maps.get(index).and_then(|map| definition.maps.get(&map.number)).and_then(|d| d.music.as_deref());
    let songs = definition.audio.as_ref().map(|a| &a.songs);
    name.and_then(|name| songs?.iter().find(|(_, n)| n.eq_ignore_ascii_case(name))).map_or(0, |(&number, _)| number as u8)
}

type Look = [[i32; 3]; 256];

pub struct Out {
    pub at: At,
    pub meta: String,
    pub cells: Vec<u8>,
    pub texlo: Vec<u8>,
    pub kinds_of_wall: Vec<u8>,
}

pub struct Floors<'a> {
    game: &'a WolfData,
    pub library: Library,
    looks: BTreeMap<usize, Look>,
    /// The same pages in the chip's colours.
    texels: BTreeMap<usize, [u8; 256]>,
    pages: usize,
    pub floor_bytes: usize,
    pub most_things: usize,
    pub most_near: usize,
    pub most_drops: usize,
    pub most_actors: usize,
    pub most_doors: usize,
    pub most_secrets: usize,
    pub most_turns: usize,
    pub most_pictures: usize,
    pub most_pages: usize,
}

/// A page of the walls at a quarter of its size.
fn small(game: &WolfData, page: usize) -> Option<Look> {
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
}

/// A byte below 128 says that so many and one more bytes follow as they are; from 128 on, that the next byte comes
/// that many less 125 times.
fn packed(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut plain = Vec::new();
    let mut at = 0;
    let flush = |plain: &mut Vec<u8>, out: &mut Vec<u8>| {
        for part in plain.chunks(128) {
            out.push(part.len() as u8 - 1);
            out.extend_from_slice(part);
        }
        plain.clear();
    };
    while at < bytes.len() {
        let run = bytes[at..].iter().take(130).take_while(|&&b| b == bytes[at]).count();
        if run >= 3 {
            flush(&mut plain, &mut out);
            out.push((run + 125) as u8);
            out.push(bytes[at]);
        } else {
            plain.extend_from_slice(&bytes[at..at + run]);
        }
        at += run;
    }
    flush(&mut plain, &mut out);
    out
}

impl<'a> Floors<'a> {
    /// Puts the wall pages of the whole game into the cartridge, two dots to a byte, from the start of a bank.
    pub fn new(game: &'a WolfData, rom: &mut Rom) -> Result<Self, Box<dyn Error>> {
        let mut looks = BTreeMap::new();
        let mut texels = BTreeMap::new();
        for page in 0..crate::WALL_PAGES {
            if let (Some(look), Some(picture)) = (small(game, page), game.vswap.page(page)) {
                looks.insert(page, look);
                let chosen = look::wall(&picture.rgba, picture.size);
                // for the game's own colours: the mean of the PC's dots under each texel
                let step = picture.size / 16;
                for (i, &colour) in chosen.iter().enumerate() {
                    let mut sum = [0u32; 3];
                    for k in 0..step * step {
                        let at = ((i / 16 * step + k / step) * picture.size + i % 16 * step + k % step) * 4;
                        for (total, &c) in sum.iter_mut().zip(&picture.rgba[at..at + 3]) {
                            *total += u32::from(c);
                        }
                    }
                    crate::gamepal::tally(colour, sum.map(|total| (total / (step * step) as u32) as u8), 1.0);
                }
                texels.insert(page, chosen);
            }
        }
        let mut pairs = Vec::new();
        for page in 0..crate::WALL_PAGES {
            match texels.get(&page) {
                Some(of) => pairs.extend(of.chunks(2).map(|p| p[0] << 4 | p[1])),
                None => pairs.extend([0; 128]),
            }
        }
        rom.align();
        Ok(Self {
            game,
            library: Library::default(),
            looks,
            texels,
            pages: crate::WALL_PAGES,
            floor_bytes: 0,
            most_things: 0,
            most_near: 0,
            most_drops: 0,
            most_actors: 0,
            most_doors: 0,
            most_secrets: 0,
            most_turns: 0,
            most_pictures: 0,
            most_pages: 0,
        }
        .with(rom, &pairs))
    }

    fn with(self, rom: &mut Rom, pairs: &[u8]) -> Self {
        rom.stream(pairs);
        self
    }

    pub fn wall_pages(&self) -> usize {
        self.pages
    }

    pub fn floor(&mut self, index: usize, rom: &mut Rom) -> Result<Out, Box<dyn Error>> {
        let game = self.game;
        let map = game.maps.get(index).ok_or("no such floor")?;
        if (map.width, map.depth) != (FLOOR_SIDE, FLOOR_SIDE) {
            return Err("a floor is not 64 by 64".into());
        }
        let world = World::new(map.clone(), SKILL, game.definition.clone().map(std::sync::Arc::new), Rng::seeded(1));

        // Which wall page each tile, door and door frame shows. A face crossed going east or west takes the next page.
        let mut tiles: Vec<u16> = map.walls.iter().copied().filter(|&t| world.is_wall_tile(t)).collect();
        if tiles.contains(&SWITCH) {
            tiles.push(PRESSED);
        }
        let mut pages: BTreeMap<usize, usize> = BTreeMap::new(); // page -> how many faces
        for &tile in &tiles {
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

        // Sixty-four pages at most: the least used go, but not the switch that has been pressed.
        let pressed_page = |page: usize| (page / 2) == usize::from(PRESSED) - 1;
        while ranked.len() > 64 {
            let Some(last) = ranked.iter().rposition(|&(page, _)| !pressed_page(page)) else { break };
            ranked.remove(last);
        }
        let looks: Vec<(usize, Look)> = ranked.iter().filter_map(|&(page, _)| self.looks.get(&page).map(|&look| (page, look))).collect();
        let apart = |a: &Look, b: &Look| a.iter().zip(b).map(|(a, b)| (0..3).map(|c| i64::from(a[c] - b[c]).pow(2)).sum::<i64>()).sum::<i64>();
        // Where a page is among them: its own place, or that of the one that looks most like it.
        let place_among = |page: usize, many: usize| -> usize {
            if let Some(place) = looks[..many].iter().position(|l| l.0 == page) {
                return place;
            }
            let Some(wanted) = self.looks.get(&page) else { return 0 };
            (0..many).min_by_key(|&i| apart(&looks[i].1, wanted)).unwrap_or(0)
        };
        // Sixteen places for the stock machine.
        let kept = &looks[..looks.len().min(16)];
        let id_of = |page: usize| -> u8 { place_among(page, kept.len()) as u8 };
        let mut texlo = vec![0u8; 4096];
        for (id, (page, _)) in kept.iter().enumerate() {
            for (i, &texel) in self.texels[page].iter().enumerate() {
                texlo[i / 16 * 256 + id * 16 + i % 16] = texel;
            }
        }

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
        let switch = walls.iter().position(|&t| t == SWITCH).map_or(0, |k| k as u8 + 1);
        let mut pressed = 0;
        if switch != 0 {
            pressed = walls.iter().position(|&t| t == PRESSED).map_or_else(
                || {
                    walls.push(PRESSED);
                    walls.len() as u8
                },
                |k| k as u8 + 1,
            );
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
        let place_of = |page: usize| place_among(page, looks.len());
        let page_ns: Vec<usize> = (0..64).map(|k| if k == 0 || k > walls.len() { 0 } else { place_of((usize::from(walls[k - 1]) - 1) * 2) }).collect();
        let page_ew: Vec<usize> = (0..64).map(|k| if k == 0 || k > walls.len() { 0 } else { place_of((usize::from(walls[k - 1]) - 1) * 2 + 1) }).collect();
        let page_door: Vec<usize> = (0..64).map(|i| doors.get(i).map_or(0, |d| place_of(d.page + usize::from(d.vertical)))).collect();
        let jambs = [(place_of(100), usize::from(id_of(100))), (place_of(101), usize::from(id_of(101)))];

        // Secret walls, and the things and actors, which decide what else is in the map.
        let secrets: Vec<(i32, i32)> = world.pushwalls.iter().map(|w| w.origin).filter(|&(x, z)| (1..64).contains(&cells[z as usize * 64 + x as usize])).collect();
        if secrets.len() > MAXSECRETS {
            return Err("too many secret walls".into());
        }
        let mut pictures = Pictures::default();
        let things = things::things(game, &world, &mut self.library, &mut pictures, rom)?;
        let worlds: Vec<World> = (0..4).map(|skill| World::new(map.clone(), skill, game.definition.clone().map(std::sync::Arc::new), Rng::seeded(1))).collect();
        let actors = actors::actors(game, &worlds, &mut self.library, &mut pictures, rom)?;
        let clip = pictures.of(game, &mut self.library, rom, things::CLIP_PAGE)?;
        let gun = pictures.of(game, &mut self.library, rom, things::GUN_PAGE)?;
        let key = pictures.of(game, &mut self.library, rom, things::KEY_PAGE)?;
        for &(x, z) in &things.blocking {
            let at = z as usize * 64 + x as usize;
            if cells[at] == 0 {
                cells[at] = FIXTURE;
            }
        }
        let faces = regions::Faces { cells: &cells, ns: &page_ns, ew: &page_ew, doors: &page_door[..doors.len()], jambs };
        let unlike = |a: usize, b: usize| apart(&looks[a].1, &looks[b].1) / 256;
        let regions = regions::choose(&faces, looks.len(), unlike);

        // Where one goes from here. Floor nine ends the episode: on to the next one's first floor.
        let definition = game.definition.as_ref().ok_or("no game definition")?;
        let described = definition.maps.get(&map.number);
        let index_of = |number: usize| game.maps.iter().position(|m| m.number == number);
        let on = (index / 10 + 1) * 10 % game.maps.len();
        let next = described.and_then(|d| index_of(d.elevator_to?)).unwrap_or(on);
        let secret_next = described.and_then(|d| index_of(d.alt_elevator_to?)).unwrap_or(next);
        let alternate: Vec<(u8, u8)> = map.walls.iter().enumerate().filter(|(_, t)| definition.alt_elevator_tiles.contains(t)).map(|(at, _)| ((at % 64) as u8, (at / 64) as u8)).collect();
        if alternate.len() > 8 {
            return Err("more than eight tiles to the secret floor".into());
        }

        // Start: the program's angles are 1024 to the turn, 0 east, a quarter south.
        let yaw = world.spawn.yaw;
        let angle = ((-yaw.cos()).atan2(-yaw.sin()) / TAU * 1024.0).round() as i32 & 1023;
        let start_x = (world.spawn.position.x * 256.0) as u16;
        let start_z = (world.spawn.position.z * 256.0) as u16;
        let floor_number = described.and_then(|d| d.level).unwrap_or(index % 10 + 1);

        let things_bytes: Vec<u8> = things.list.iter().flatten().copied().collect();
        let things_at = rom.whole(&things_bytes);
        let mut header = Vec::with_capacity(HEADER);
        header.extend(start_x.to_le_bytes());
        header.extend(start_z.to_le_bytes());
        header.extend((angle as u16).to_le_bytes());
        header.extend([doors.len() as u8, secrets.len() as u8, actors.list.len() as u8]);
        header.extend((things.list.len() as u16).to_le_bytes());
        header.push(things_at.bank);
        header.extend(things_at.address.to_le_bytes());
        header.extend([id_of(100) * 16, id_of(101) * 16, floor_number as u8, next as u8, secret_next as u8, switch, pressed]);
        header.extend([clip, gun, key, pictures.places.len() as u8, regions.sets.len() as u8, looks.len() as u8, alternate.len() as u8]);
        header.extend((0..8).map(|i| alternate.get(i).map_or(0, |a| a.0)));
        header.extend((0..8).map(|i| alternate.get(i).map_or(0, |a| a.1)));
        header.push(music_of(game, index));
        header.push(world.stats().total_treasure.min(255) as u8);
        header.extend(PAR.get(index / 10).and_then(|e| e.get(index % 10)).copied().unwrap_or(0).to_le_bytes());
        assert_eq!(header.len(), HEADER);

        let mut out = Vec::new();
        // Where runs make it shorter, a record is packed (menus::pack) and 128 is added to its number.
        let mut put = |id: u8, bytes: &[u8]| {
            let packed = crate::menus::pack(bytes);
            let (id, bytes) = if id != record::MAP && packed.len() < bytes.len() { (id | 128, &packed[..]) } else { (id, bytes) };
            out.push(id);
            out.extend((bytes.len() as u16).to_le_bytes());
            out.extend_from_slice(bytes);
        };
        put(record::HEADER, &header);
        put(record::MAP, &packed(&cells));
        put(record::WALL_NS, &wall_ns);
        put(record::WALL_EW, &wall_ew);
        put(record::DOOR_TEX, &door_tex);
        put(record::DOOR_VERT, &door_vertical);
        put(record::DOOR_X, &(0..64).map(|i| doors.get(i).map_or(0, |d| d.tile.0 as u8)).collect::<Vec<_>>());
        put(record::DOOR_Z, &(0..64).map(|i| doors.get(i).map_or(0, |d| d.tile.1 as u8)).collect::<Vec<_>>());
        let locks: Vec<u8> = (0..64)
            .map(|i| match doors.get(i).map(|d| d.lock) {
                Some(Lock::Key(Key::Gold)) => 1,
                Some(Lock::Key(Key::Silver)) => 2,
                _ => 0,
            })
            .collect();
        put(record::DOOR_LOCK, &locks);
        put(record::SECRET_X, &secrets.iter().map(|d| d.0 as u8).collect::<Vec<_>>());
        put(record::SECRET_Z, &secrets.iter().map(|d| d.1 as u8).collect::<Vec<_>>());
        for field in 0..5 {
            put(record::ACTORS + field as u8, &actors.list.iter().map(|a| a[field]).collect::<Vec<_>>());
        }
        put(record::TURN_X, &actors.turns.iter().map(|t| t[0]).collect::<Vec<_>>());
        put(record::TURN_FACE, &actors.turns.iter().map(|t| t[2]).collect::<Vec<_>>());
        put(record::TURN_ROW, &(0..=64).map(|z| actors.turns.iter().filter(|t| usize::from(t[1]) < z).count() as u8).collect::<Vec<_>>());
        let rows: Vec<u16> = (0..=64).map(|z| things.list.iter().filter(|t| usize::from(t[1]) < z).count() as u16).collect();
        put(record::ROW_LO, &rows.iter().map(|&r| r as u8).collect::<Vec<_>>());
        put(record::ROW_HI, &rows.iter().map(|&r| (r >> 8) as u8).collect::<Vec<_>>());
        put(record::PICTURE_BANK, &pictures.places.iter().map(|p| p.bank).collect::<Vec<_>>());
        put(record::PICTURE_LO, &pictures.places.iter().map(|p| p.address as u8).collect::<Vec<_>>());
        put(record::PICTURE_HI, &pictures.places.iter().map(|p| (p.address >> 8) as u8).collect::<Vec<_>>());
        put(record::ACTOR_PICTURES, &actors.pictures);
        put(record::KINDS, &actors.kinds);
        put(record::REGION_SET, &regions.of_region);
        let as_bytes = |list: &[usize]| list.iter().map(|&p| p as u8).collect::<Vec<_>>();
        put(record::PAGES, &[as_bytes(&page_ns), as_bytes(&page_ew), as_bytes(&page_door)].concat());
        put(record::SET_PAGES, &regions.sets.iter().flat_map(|set| set.iter().map(|&p| p as u8)).collect::<Vec<_>>());
        // 64 places to a set, however many pages there are.
        let slots: Vec<u8> = regions.slot.iter().flat_map(|slot| (0..64).map(|p| slot.get(p).copied().unwrap_or(0))).collect();
        put(record::SET_SLOT, &slots);
        put(record::PAGE_LIST, &looks.iter().map(|l| l.0 as u8).collect::<Vec<_>>());
        out.push(0);
        let at = rom.stream(&out);
        self.floor_bytes += out.len() + things_bytes.len();

        // What stands within reach of the list from any open tile.
        let near = (0..4096usize)
            .filter(|&at| cells[at] == 0)
            .map(|at| {
                let (x, z) = ((at % 64) as i32, (at / 64) as i32);
                things.list.iter().filter(|t| (i32::from(t[0]) - x).abs() <= 11 && (i32::from(t[1]) - z).abs() <= 11).count()
            })
            .max()
            .unwrap_or(0);
        let droppers = actors.list.iter().filter(|a| actors.kinds[11 * actors::KINDS + usize::from(a[2])] != 0).count();
        self.most_things = self.most_things.max(things.list.len());
        self.most_near = self.most_near.max(near);
        self.most_drops = self.most_drops.max(droppers);
        self.most_actors = self.most_actors.max(actors.list.len());
        self.most_doors = self.most_doors.max(doors.len());
        self.most_secrets = self.most_secrets.max(secrets.len());
        self.most_turns = self.most_turns.max(actors.turns.len());
        self.most_pictures = self.most_pictures.max(pictures.places.len());
        self.most_pages = self.most_pages.max(looks.len());
        debug_assert!(actors.list.len() < MAXACTORS);

        let list = |v: Vec<String>| v.join(", ");
        let meta = format!(
            "{{\"index\": {index}, \"start\": [{start_x}, {start_z}, {angle}], \"region_set\": {:?}, \"set_pages\": {:?}, \"set_slot\": {:?}, \"page_colours\": {:?}, \"page_ns\": {:?}, \"page_ew\": {:?}, \"page_door\": {:?}, \"jamb\": [{}, {}], \"heights\": {:?}, \"doors\": [{}], \"locks\": {:?}, \"secrets\": [{}], \"floor\": \"{}\", \"number\": {floor_number}, \"next\": {next}, \"secret_next\": {secret_next}, \"switch\": {switch}, \"pressed\": {pressed}, \"alternate\": [{}], \"wall_pages\": {}, \"textures\": {}, \"things\": [{}], \"actors\": [{}], \"kinds\": {:?}, \"actor_pictures\": {:?}, \"texels\": {}, \"pictures\": [{}]}}\n",
            regions.of_region,
            regions.sets.iter().map(|s| s.to_vec()).collect::<Vec<_>>(),
            regions.slot,
            looks.iter().map(|l| self.texels[&l.0].to_vec()).collect::<Vec<_>>(),
            page_ns,
            page_ew,
            page_door,
            id_of(100) * 16,
            id_of(101) * 16,
            crate::HEIGHTS,
            list(doors.iter().map(|d| format!("[{}, {}, {}]", d.tile.0, d.tile.1, u8::from(d.vertical))).collect()),
            &locks[..doors.len()],
            list(secrets.iter().map(|d| format!("[{}, {}]", d.0, d.1)).collect()),
            map.name,
            list(alternate.iter().map(|a| format!("[{}, {}]", a.0, a.1)).collect()),
            looks.len(),
            kept.len(),
            list(things.list.iter().map(|t| format!("{t:?}")).collect()),
            list(actors.list.iter().filter(|a| a[4] >> 1 <= SKILL).map(|a| format!("{:?}", [a[0], a[1], a[2], a[3], a[4] & 1])).collect()),
            actors.kinds,
            actors.pictures,
            things::TEXELS,
            list(pictures.bytes.iter().map(|b| format!("{b:?}")).collect()),
        );
        Ok(Out { at, meta, cells, texlo, kinds_of_wall: [wall_ns, wall_ew, door_tex, door_vertical].concat() })
    }
}
