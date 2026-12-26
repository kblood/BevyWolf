//! The enemies of a floor: where they stand, the corners of their rounds, what each kind can do, and their pictures.

use std::error::Error;

use wolf_core::data::WolfData;
use wolf_core::world::{Enemy, EnemyKind, Point, World};

use crate::rom::Rom;
use crate::things::{Library, Pictures};

/// Pictures a kind has: eight views standing and of two steps, then hurt, three of attacking, three of dying, dead.
const FRAMES: usize = 32;
/// Kinds on one floor at most: what an index into the pictures reaches.
pub const KINDS: usize = 8;
/// Actors a floor may hold: a boss's second shape needs a place too.
pub const MAXACTORS: usize = 96;
pub const MAXTURNS: usize = 128;
/// The fields of the table of kinds, each `KINDS` bytes, in this order (asm/level.s).
pub const FIELDS: usize = 14;

/// Sixteen directions, 0 east and on through south.
fn sixteenth(x: f64, z: f64) -> u8 {
    ((z.atan2(x) / std::f64::consts::TAU * 16.0).round() as i32 & 15) as u8
}

/// The paces the program has a table of steps for, in 256ths of a tile for each 50th of a second.
const PACES: [u8; 5] = [3, 8, 16, 11, 14];

fn pace(tiles_a_second: f64) -> u8 {
    let wanted = tiles_a_second * 256.0 / 50.0;
    (0..PACES.len()).min_by(|&a, &b| (f64::from(PACES[a]) - wanted).abs().total_cmp(&(f64::from(PACES[b]) - wanted).abs())).unwrap_or(1) as u8
}

struct Kind {
    name: String,
    fields: [u8; FIELDS],
    pictures: Vec<u8>,
}

fn kind_of(game: &WolfData, enemy: &Enemy, patrol_speed: f64, library: &mut Library, pictures: &mut Pictures, rom: &mut Rom) -> Result<Kind, Box<dyn Error>> {
    let profile = &enemy.profile;
    let stand = profile.sprite_page.ok_or("an actor without pictures")?;
    let walk = |step: usize| profile.walk_frames.get(step).map_or(stand, |f| f.page);
    let mut pages = Vec::new();
    for base in [stand, walk(0), walk(2)] {
        pages.extend((0..8).map(|view| base + if profile.rotates { view } else { 0 }));
    }
    pages.push(profile.pain_frames.first().map_or(stand, |f| f.page));
    pages.extend((0..3).map(|i| profile.attack_frames.get(i).or(profile.attack_frames.last()).map_or(stand, |f| f.page)));
    let dead = profile.death_frames.last().map_or(stand, |f| f.page);
    pages.extend((0..3).map(|i| profile.death_frames.get(i).map_or(dead, |f| f.page)));
    pages.push(dead);
    assert_eq!(pages.len(), FRAMES);
    let pictures = pages.into_iter().map(|page| pictures.of(game, library, rom, page)).collect::<Result<Vec<_>, _>>()?;

    let name = enemy.actor.clone();
    let health = enemy.health.clamp(1, 0x7fff) as u16;
    // How it attacks: 0 bites, 1 shoots at once, 2 throws something, which here hits at once too.
    let (attack, least) = match (enemy.kind, name.as_str()) {
        (EnemyKind::Dog, _) => (0, 4),
        (_, "schabbs") => (2, 20),
        (_, "fakehitler") => (2, 0),
        (_, "giftmacher" | "fatface") => (2, 30),
        _ => (1, 0),
    };
    let (reach, wait) = enemy.reach();
    let reaction = profile.reaction.map_or(1, |r| r.1);
    // A mask for the chance, the largest of the form 2^n - 1 that fits.
    let mask = (0..8).map(|n| (1u32 << n) - 1).filter(|&m| m < reaction.max(1)).max().unwrap_or(0) as u8;
    let score = (enemy.score() / 100) as u8;
    // What is left behind: 0 nothing, 1 a clip, 2 a machine gun for one who has none, 3 the gold key.
    let drop = match (name.as_str(), enemy.kind) {
        ("hans" | "gretel", _) => 3,
        (_, EnemyKind::Ss) => 2,
        (_, EnemyKind::Guard | EnemyKind::Officer | EnemyKind::Mutant) => 1,
        _ => 0,
    };
    let fields = [
        health as u8,
        (health >> 8) as u8,
        pace(enemy.movement_speed),
        pace(patrol_speed),
        attack,
        least,
        (reach * 32.0).round() as u8,
        (wait * 50.0).round() as u8,
        mask,
        u8::from(!profile.pain_frames.is_empty()),
        (score / 10) << 4 | score % 10,
        drop,
        0xff, // what it turns into, filled in below
        u8::from(profile.victory_delay.is_some()),
    ];
    Ok(Kind { name, fields, pictures })
}

pub struct Actors {
    /// Column, row, kind, direction, walks a round.
    pub list: Vec<[u8; 5]>,
    /// Column, row, direction; row by row.
    pub turns: Vec<[u8; 3]>,
    /// `FIELDS` rows of `KINDS`.
    pub kinds: Vec<u8>,
    pub pictures: Vec<u8>,
}

pub fn actors(game: &WolfData, world: &World, library: &mut Library, pictures: &mut Pictures, rom: &mut Rom) -> Result<Actors, Box<dyn Error>> {
    let definition = game.definition.as_ref().ok_or("no game definition")?;
    let mut kinds: Vec<Kind> = Vec::new();
    let mut list = Vec::new();
    for enemy in &world.enemies {
        let kind = match kinds.iter().position(|k| k.name == enemy.actor) {
            Some(kind) => kind,
            None => {
                let patrol = enemy.patrol_speed.unwrap_or(enemy.movement_speed);
                kinds.push(kind_of(game, enemy, patrol, library, pictures, rom)?);
                kinds.len() - 1
            }
        };
        let (x, z) = enemy.position.tile();
        let face = enemy.facing.map_or(4, |f| sixteenth(f.x, f.z));
        list.push([x as u8, z as u8, kind as u8, face, u8::from(enemy.patrolling)]);
    }
    // The same order on every floor: guards, dogs, the SS, mutants, officers, then the bosses by name.
    let rank = |name: &str| ["guard", "dog", "ss", "mutant", "officer"].iter().position(|n| *n == name).unwrap_or(5);
    let mut order: Vec<usize> = (0..kinds.len()).collect();
    order.sort_by(|&a, &b| (rank(&kinds[a].name), &kinds[a].name).cmp(&(rank(&kinds[b].name), &kinds[b].name)));
    for actor in &mut list {
        actor[2] = order.iter().position(|&old| old == usize::from(actor[2])).unwrap_or(0) as u8;
    }
    let mut unsorted: Vec<Option<Kind>> = kinds.into_iter().map(Some).collect();
    let mut kinds: Vec<Kind> = order.iter().filter_map(|&old| unsorted[old].take()).collect();
    // The next shape of a boss is a kind of this floor too.
    for i in 0..kinds.len() {
        let Some(name) = definition.actors.get(&kinds[i].name).and_then(|a| a.morph_actor.clone()) else { continue };
        let profile = definition.actors.get(&name).ok_or("the next shape of a boss is missing")?;
        let mut next = Enemy::new(0, EnemyKind::Boss, &name, Point::default(), std::sync::Arc::new(profile.clone()));
        next.health = profile.health.get(usize::from(crate::SKILL)).or(profile.health.last()).copied().unwrap_or(500);
        next.movement_speed = profile.movement_speed.unwrap_or(1.6);
        let at = match kinds.iter().position(|k| k.name == name) {
            Some(at) => at,
            None => {
                let speed = next.movement_speed;
                kinds.push(kind_of(game, &next, speed, library, pictures, rom)?);
                kinds.len() - 1
            }
        };
        kinds[i].fields[12] = at as u8;
    }
    if kinds.len() > KINDS {
        return Err("too many kinds of actor on a floor".into());
    }
    // The turning places. As in wolf-core, only the four straight directions count.
    let mut turns = Vec::new();
    for (at, code) in world.map.objects.iter().enumerate() {
        let way = definition.turns.get(code).map(|name| name.to_uppercase());
        let face = match way.as_deref() {
            Some("E") => 0,
            Some("S") => 4,
            Some("W") => 8,
            Some("N") => 12,
            _ => continue,
        };
        turns.push([(at % 64) as u8, (at / 64) as u8, face]);
    }
    if list.len() + 1 > MAXACTORS || turns.len() > MAXTURNS {
        return Err(format!("too many actors ({}) or turning places ({})", list.len(), turns.len()).into());
    }
    let mut table = vec![0u8; FIELDS * KINDS];
    let mut frames = vec![0u8; FRAMES * KINDS];
    for (k, kind) in kinds.iter().enumerate() {
        for (f, &value) in kind.fields.iter().enumerate() {
            table[f * KINDS + k] = value;
        }
        frames[k * FRAMES..(k + 1) * FRAMES].copy_from_slice(&kind.pictures);
    }
    Ok(Actors { list, turns, kinds: table, pictures: frames })
}
