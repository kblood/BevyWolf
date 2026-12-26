//! The guards and dogs of the floor: where they stand, the corners of their rounds, and their pictures.

use std::error::Error;
use std::fmt::Write as _;

use wolf_core::data::WolfData;
use wolf_core::world::{Enemy, EnemyKind, World};

use crate::bytes;
use crate::things::Pictures;

/// Pictures a kind has: eight views standing and of two steps, then hurt, three of attacking, three of dying, dead.
const FRAMES: usize = 32;

/// Sixteen directions, 0 east and on through south.
fn sixteenth(x: f64, z: f64) -> u8 {
    ((z.atan2(x) / std::f64::consts::TAU * 16.0).round() as i32 & 15) as u8
}

fn frames(game: &WolfData, enemy: &Enemy, pictures: &mut Pictures) -> Result<Vec<u8>, Box<dyn Error>> {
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
    pages.into_iter().map(|page| pictures.of(game, page)).collect()
}

/// Writes the actors' tables and the turning places of their rounds. Returns the actors for the checks on the PC.
pub fn write(game: &WolfData, world: &World, pictures: &mut Pictures, s: &mut String) -> Result<String, Box<dyn Error>> {
    let mut kinds: [Option<Vec<u8>>; 2] = [None, None];
    let mut actors = Vec::new();
    for enemy in &world.enemies {
        let kind = match enemy.kind {
            EnemyKind::Guard => 0,
            EnemyKind::Dog => 1,
            other => return Err(format!("floor 1 has an actor the program does not know: {other:?}").into()),
        };
        if kinds[kind].is_none() {
            kinds[kind] = Some(frames(game, enemy, pictures)?);
        }
        let (x, z) = enemy.position.tile();
        let face = enemy.facing.map_or(4, |f| sixteenth(f.x, f.z));
        actors.push([x as u8, z as u8, kind as u8, face, u8::from(enemy.patrolling)]);
    }
    // What the dead leave: a clip of four rounds.
    let clip = pictures.of(game, game.definition.as_ref().and_then(|d| d.objects.get(&71)?.page).unwrap_or(106 + 28))?;
    // The turning places. As in wolf-core, only the four straight directions count.
    let definition = game.definition.as_ref().ok_or("no game definition")?;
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
    if actors.len() > 32 || turns.len() > 255 {
        return Err("too many actors or turning places".into());
    }
    println!("{} actors, {} turning places", actors.len(), turns.len());
    let _ = writeln!(s, "ACTORS = {}\nTURNS = {}\nCLIP_PICTURE = {clip}", actors.len(), turns.len());
    s.push_str(".segment \"TABLES\"\n");
    for (i, name) in ["actor_x0", "actor_z0", "actor_kind0", "actor_face0", "actor_patrol0"].iter().enumerate() {
        bytes(s, name, &actors.iter().map(|a| a[i]).collect::<Vec<_>>());
    }
    for (i, name) in ["turn_x", "turn_z", "turn_face"].iter().enumerate() {
        bytes(s, name, &turns.iter().map(|a| a[i]).collect::<Vec<_>>());
    }
    let empty = vec![0u8; FRAMES];
    bytes(s, "actor_pictures", &[kinds[0].as_ref().unwrap_or(&empty).clone(), kinds[1].as_ref().unwrap_or(&empty).clone()].concat());
    let list: Vec<String> = actors.iter().map(|a| format!("{a:?}")).collect();
    Ok(list.join(", "))
}
