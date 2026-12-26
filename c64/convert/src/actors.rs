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
pub const FIELDS: usize = 28;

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

/// Code on the map, name, and the first of two pages of the original game's VSWAP.
const GHOSTS: [(u16, &str, usize); 4] = [(224, "blinky", 394), (225, "clyde", 398), (226, "pinky", 396), (227, "inky", 400)];

/// A sound's number in the game files, $ff none.
fn sound_of(game: &WolfData, name: Option<&str>) -> u8 {
    let effects = game.definition.as_ref().and_then(|d| d.audio.as_ref()).map(|a| &a.effects);
    name.and_then(|name| effects?.iter().find(|(_, n)| n.eq_ignore_ascii_case(name))).map_or(0xff, |(&number, _)| number as u8)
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
    let frames = pages.into_iter().map(|page| pictures.of(game, library, rom, page)).collect::<Result<Vec<_>, _>>()?;

    let name = enemy.actor.clone();
    let health = enemy.health.clamp(1, 0x7fff) as u16;
    // How it attacks: 0 bites, 1 shoots at once, 2 throws something, 3 does and backs away from one who is near,
    // 4 hurts by touching.
    let (attack, least) = match (enemy.kind, name.as_str()) {
        _ if profile.touch_damage.is_some() => (4, 0),
        (EnemyKind::Dog, _) => (0, 4),
        (_, "schabbs") => (3, 20),
        (_, "fakehitler") => (2, 0),
        (_, "giftmacher" | "fatface") => (3, 30),
        _ => (1, 0),
    };
    // What is thrown: its two pictures (a rocket has views instead, and the one from the front does for both) and
    // how far it goes in a 50th of a second.
    let mut missile = [0; 3];
    if let Some(shot) = profile.attack_projectile.as_deref().and_then(|n| game.definition.as_ref()?.projectiles.get(n)) {
        let page = shot.sprite_page.ok_or("a thrown thing without a picture")?;
        let second = if profile.attack_projectile.as_deref() == Some("rocket") { page } else { page + 1 };
        missile = [
            pictures.of(game, library, rom, page)?,
            pictures.of(game, library, rom, second)?,
            if shot.speed < 6.0 { 32 } else { 64 },
        ];
    }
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
    // By difficulty: the table has the middle one's, and these are copied over it for another.
    let by_skill: [u16; 4] = std::array::from_fn(|s| {
        let listed = profile.health.get(s).or(profile.health.last()).copied();
        listed.map_or(health, |h| h.clamp(1, 0x7fff) as u16)
    });
    let mut fields = [0; FIELDS];
    fields[..17].copy_from_slice(&[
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
        sound_of(game, profile.alert_sound.as_deref()),
        sound_of(game, enemy.attack_sound()),
        // A guard screams one of five: the program picks (asm/actors.s).
        sound_of(game, if enemy.kind == EnemyKind::Guard { Some("DEATHSCREAM1SND") } else { enemy.death_sound() }),
    ]);
    for (skill, health) in by_skill.into_iter().enumerate() {
        fields[17 + skill] = health as u8;
        fields[21 + skill] = (health >> 8) as u8;
    }
    fields[25..].copy_from_slice(&missile);
    Ok(Kind { name, fields, pictures: frames })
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

/// `worlds`: the floor at each of the four difficulties. A record's last byte: 1 it walks a round, and from bit 1 the
/// lowest difficulty it is there at.
pub fn actors(game: &WolfData, worlds: &[World], library: &mut Library, pictures: &mut Pictures, rom: &mut Rom) -> Result<Actors, Box<dyn Error>> {
    let definition = game.definition.as_ref().ok_or("no game definition")?;
    let mut kinds: Vec<Kind> = Vec::new();
    let mut list = Vec::new();
    let world = &worlds[3];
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
        let from = worlds.iter().position(|w| w.enemies.iter().any(|e| e.position.tile() == (x, z) && e.actor == enemy.actor)).unwrap_or(3);
        list.push([x as u8, z as u8, kind as u8, face, u8::from(enemy.patrolling) | (from as u8) << 1]);
    }
    // The four ghosts of the third episode's secret floor, where the definition of the game does not have them.
    for (at, &code) in world.map.objects.iter().enumerate() {
        let (x, z) = (at % 64, at / 64);
        let Some(&(_, name, page)) = GHOSTS.iter().find(|g| g.0 == code) else { continue };
        if list.iter().any(|a| (usize::from(a[0]), usize::from(a[1])) == (x, z)) {
            continue;
        }
        let step = |page| wolf_core::definition::Frame { page, tics: 10 };
        let profile = wolf_core::definition::ActorDefinition {
            name: name.into(),
            health: vec![25],
            sprite_page: Some(page),
            walk_frames: [page, page, page + 1, page + 1].into_iter().map(step).collect(),
            movement_speed: Some(1.6),
            touch_damage: Some(2.0),
            ..Default::default()
        };
        let ghost = Enemy::new(0, EnemyKind::Boss, name, Point::default(), std::sync::Arc::new(profile));
        let kind = match kinds.iter().position(|k| k.name == name) {
            Some(kind) => kind,
            None => {
                kinds.push(kind_of(game, &ghost, 1.6, library, pictures, rom)?);
                kinds.len() - 1
            }
        };
        list.push([x as u8, z as u8, kind as u8, 0, 0]);
    }
    // The arrays hold 95 and a boss's next shape. Where the hardest difficulty has more, some of those only it has
    // are left out, spread over the floor.
    let over = list.len().saturating_sub(MAXACTORS - 1);
    if over > 0 {
        let hard: Vec<usize> = (0..list.len()).filter(|&i| list[i][4] >> 1 == 3).collect();
        if over > hard.len() {
            return Err(format!("too many actors ({}) below the hardest difficulty", list.len()).into());
        }
        let gone: std::collections::HashSet<usize> = (0..over).map(|i| hard[i * hard.len() / over]).collect();
        list = list.into_iter().enumerate().filter(|(i, _)| !gone.contains(i)).map(|(_, a)| a).collect();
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
