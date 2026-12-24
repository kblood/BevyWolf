//! Turns map codes into doors, actors, pickups and scenery, by definition or by the original tables.

use std::sync::Arc;

use super::World;
use super::entities::*;
use crate::definition::{Difficulty, GameDefinition, ObjectDefinition};

const BLOCKING: [u16; 22] = [24, 25, 26, 28, 30, 31, 33, 34, 35, 36, 39, 40, 41, 45, 58, 59, 60, 62, 63, 68, 69, 70];

impl World {
    pub(super) fn place_objects(&mut self) -> Option<Spawn> {
        let definition = self.definition.clone();
        let mut spawn = None;
        for index in 0..self.map.objects.len() {
            let code = self.map.objects[index];
            let tile = ((index % self.map.width) as i32, (index / self.map.width) as i32);
            let position = Point::tile_center(tile);
            if code == 0 {
                continue;
            }
            let secret = definition.as_ref().and_then(|definition| definition.pushwalls.get(&code));
            if secret.is_some() || code == 98 {
                self.pushwalls.push(Pushwall {
                    position,
                    origin: tile,
                    page: usize::from(self.map.walls[index].saturating_sub(1)) * 2,
                    moving: false,
                    activated: false,
                    direction: (0, 0),
                    push_sound: secret.and_then(|secret| secret.push_sound.clone()),
                    blocked_sound: secret.and_then(|secret| secret.blocked_sound.clone()),
                    sound_repeat_tics: secret.and_then(|secret| secret.sound_repeat_tics),
                    sound_tics: 0.0,
                });
                continue;
            }
            match definition.as_ref().and_then(|definition| Some((definition, definition.objects.get(&code)?))) {
                Some((_, object)) if object.class == "playerobj" => {
                    spawn = Some(Spawn { position, yaw: yaw(object.direction.as_deref().unwrap_or_default()) });
                }
                Some((definition, object)) => self.place_authored(definition, object, position),
                None if (19..=22).contains(&code) => {
                    spawn = Some(Spawn { position, yaw: yaw(["N", "E", "S", "W"][usize::from(code) - 19]) });
                }
                None => self.place_standard(code, position),
            }
        }
        spawn
    }

    fn place_authored(&mut self, definition: &GameDefinition, object: &ObjectDefinition, position: Point) {
        if object.class == "actor" {
            if object.difficulty > self.difficulty {
                return;
            }
            let name = object.actor.as_deref().unwrap_or("other").to_lowercase();
            let mut enemy = self.actor(definition, &name, position, object.difficulty);
            enemy.page = object.page.or(enemy.page);
            enemy.facing = object.direction.as_deref().and_then(facing);
            enemy.patrolling = object.state.as_ref().is_some_and(|state| state.to_lowercase().contains("path"));
            enemy.patrol_speed = object.patrol_speed;
            self.enemies.push(enemy);
        } else if let Some(item) = authored_item(object, position, definition) {
            self.items.push(item);
        } else if matches!(object.class.as_str(), "block" | "dressing" | "bonus")
            && let Some(page) = object.page
        {
            self.fixtures.push(Fixture { position, page, blocking: object.class == "block" });
        }
    }

    /// Original WL6 object codes, for data without a definition.
    fn place_standard(&mut self, code: u16, position: Point) {
        if let Some((kind, health, difficulty, page)) = standard_enemy(code) {
            if difficulty <= self.difficulty {
                let mut enemy = Enemy::new(self.take_id(), kind, "", position, Arc::default());
                enemy.health = health;
                enemy.page = Some(page);
                self.enemies.push(enemy);
            }
        } else if let Some(item) = standard_item(code, position) {
            self.items.push(item);
        } else if (23..=71).contains(&code) {
            self.fixtures.push(Fixture { position, page: standard_page(code), blocking: BLOCKING.contains(&code) });
        }
    }

    pub(super) fn actor(&mut self, definition: &GameDefinition, name: &str, position: Point, difficulty: Difficulty) -> Enemy {
        let profile = definition.actors.get(name).cloned().unwrap_or_default();
        let health = profile.health.get(usize::from(difficulty)).or(profile.health.last()).copied();
        let mut enemy = Enemy::new(self.take_id(), actor_kind(name), name, position, Arc::new(profile));
        enemy.health = health.unwrap_or(25);
        enemy
    }

    pub(super) fn place_doors(&mut self) {
        let definition = self.definition.clone();
        let switches = definition.as_ref().is_some_and(|definition| !definition.elevator_switches.is_empty());
        for (index, &code) in self.map.walls.iter().enumerate() {
            let authored = definition.as_ref().and_then(|definition| Some((definition.door_wall, definition.doors.get(&code)?)));
            let (page, lock) = match (authored, code) {
                (Some((door_wall, door)), _) => (door_wall + door.page, door_lock(&door.name)),
                (None, 100..=101) => (4, Lock::Elevator),
                (None, 92 | 93 | 96 | 97) => (6, Lock::Key(Key::Gold)),
                (None, 94..=99) => (6, Lock::Key(Key::Silver)),
                (None, 90..=91) => (0, Lock::None),
                _ => continue,
            };
            let door = authored.map(|(_, door)| door);
            self.doors.push(Door {
                tile: ((index % self.map.width) as i32, (index / self.map.width) as i32),
                vertical: code % 2 == 0,
                page,
                // With a switch inside, the elevator's own door is an ordinary one.
                lock: if switches && lock == Lock::Elevator { Lock::None } else { lock },
                openness: 0.0,
                motion: DoorMotion::Resting,
                open_time: 0.0,
                open_sound: door.and_then(|door| door.open_sound.clone()),
                close_sound: door.and_then(|door| door.close_sound.clone()),
                locked_sound: door.and_then(|door| door.locked_sound.clone()),
            });
        }
    }

    /// Any open tile near the bottom of the map, for damaged maps without a start.
    pub(super) fn open_spawn(&self) -> Spawn {
        let (width, depth) = (self.map.width as i32, self.map.depth as i32);
        let mut tiles = (1..depth - 1).rev().flat_map(|z| (1..width - 1).map(move |x| (x, z)));
        Spawn { position: Point::tile_center(tiles.find(|(x, z)| !self.is_wall(*x, *z)).unwrap_or((1, 1))), yaw: 0.0 }
    }

    pub(super) fn drop_item(&mut self, index: usize) {
        let enemy = &self.enemies[index];
        let armed = self.player.weapons.contains(&2);
        let low = !self.player.is_full(PRIMARY_AMMO);
        let noah = self.is_noah();
        let script = match (enemy.actor.as_str(), enemy.kind) {
            ("antelope", _) if noah && !armed => "slingshot_2",
            ("white ram" | "ostrich" | "ox" | "antelope", _) if noah && low => "feed",
            ("carl the camel" | "ginny the giraffe" | "melvin the monkey" | "kerry the kangaroo" | "ernie the elephant", _) if noah => "gold_key",
            _ if noah => return,
            ("hans" | "gretel", _) => "key_gold",
            (_, EnemyKind::Ss) if !armed => "weapon_machinegun",
            (_, EnemyKind::Guard | EnemyKind::Officer | EnemyKind::Mutant | EnemyKind::Ss) => "ammo_clip_small",
            _ => return,
        };
        let position = enemy.position;
        let authored = self.definition.as_ref().and_then(|definition| {
            // The lowest object number, so the result does not depend on hash order.
            let object = definition.objects.values().filter(|object| object.script.as_deref() == Some(script)).min_by_key(|object| object.number)?;
            authored_item(object, position, definition)
        });
        let standard = || match script {
            "ammo_clip_small" => standard_item(71, position),
            "weapon_machinegun" => standard_item(50, position),
            "key_gold" => standard_item(43, position),
            _ => None,
        };
        let item = authored.or_else(standard);
        self.items.extend(item);
    }
}

fn yaw(direction: &str) -> f64 {
    use std::f64::consts::{FRAC_PI_2, PI};
    match direction.to_uppercase().as_str() {
        "E" => -FRAC_PI_2,
        "W" => FRAC_PI_2,
        "S" => PI,
        _ => 0.0,
    }
}

pub(super) fn facing(direction: &str) -> Option<Point> {
    Some(match direction.to_uppercase().as_str() {
        "E" => Point::new(1.0, 0.0),
        "N" => Point::new(0.0, -1.0),
        "W" => Point::new(-1.0, 0.0),
        "S" => Point::new(0.0, 1.0),
        _ => return None,
    })
}

fn door_lock(name: &str) -> Lock {
    let name = name.to_lowercase();
    if name.contains("gold") {
        Lock::Key(Key::Gold)
    } else if name.contains("silver") {
        Lock::Key(Key::Silver)
    } else if name.contains("elevator") || name.contains("stairway") {
        Lock::Elevator
    } else {
        Lock::None
    }
}

fn actor_kind(actor: &str) -> EnemyKind {
    const BOSSES: [&str; 15] = [
        "hans",
        "gretel",
        "giftmacher",
        "fatface",
        "carl the camel",
        "ginny the giraffe",
        "melvin the monkey",
        "kerry the kangaroo",
        "ernie the elephant",
        "burt the bear",
        "trans",
        "uber",
        "wilhelm",
        "death",
        "angel",
    ];
    const ANIMALS: [&str; 6] = ["dog", "goat", "ram", "ostrich", "ox", "antelope"];
    let any = |parts: &[&str]| parts.iter().any(|part| actor.contains(part));
    if BOSSES.contains(&actor) || any(&["boss", "hitler", "schabb"]) {
        EnemyKind::Boss
    } else if actor.contains("guard") {
        EnemyKind::Guard
    } else if actor.contains("officer") {
        EnemyKind::Officer
    } else if actor.contains("mutant") {
        EnemyKind::Mutant
    } else if actor == "ss" {
        EnemyKind::Ss
    } else if any(&ANIMALS) {
        EnemyKind::Dog
    } else {
        EnemyKind::Other
    }
}

/// Kind, health, minimum difficulty and standing page of an original map code.
fn standard_enemy(code: u16) -> Option<(EnemyKind, i32, Difficulty, usize)> {
    use EnemyKind::*;
    const RANKS: [(u16, u16, EnemyKind, i32, usize); 5] =
        [(108, 36, Guard, 25, 156), (116, 36, Officer, 50, 344), (126, 36, Ss, 100, 244), (134, 36, Dog, 1, 205), (216, 18, Mutant, 55, 293)];
    for (first, shift, kind, health, page) in RANKS {
        for (step, difficulty) in [0, 2, 3].into_iter().enumerate() {
            let first = first + shift * step as u16;
            if (first..first + 8).contains(&code) {
                return Some((kind, health, difficulty, page));
            }
        }
    }
    let (health, page) = match code {
        160 => (200, 427),
        178 => (800, 440),
        179 => (950, 454),
        196 => (850, 413),
        197 => (950, 491),
        214 => (850, 402),
        215 => (850, 469),
        _ => return None,
    };
    Some((Boss, health, 0, page))
}

fn standard_page(code: u16) -> usize {
    if matches!(code, 49 | 71) { 134 } else { 85 + usize::from(code) }
}

fn standard_item(code: u16, position: Point) -> Option<Item> {
    let health = |amount, below| ItemKind::Health { amount, below };
    let ammo = |amount| ItemKind::Ammo { pool: PRIMARY_AMMO.into(), amount };
    let (label, kind, sound) = match code {
        29 => ("Dog food", health(4, 100), "HEALTH1SND"),
        43 => ("Gold key", ItemKind::Key(Key::Gold), "GETKEYSND"),
        44 => ("Silver key", ItemKind::Key(Key::Silver), "GETKEYSND"),
        47 => ("Food", health(10, 100), "HEALTH1SND"),
        48 => ("First aid kit", health(25, 100), "HEALTH2SND"),
        49 => ("Ammo clip", ammo(8), "GETAMMOSND"),
        50 => ("Machine gun", ItemKind::Weapon(2), "GETMACHINESND"),
        51 => ("Gatling gun", ItemKind::Weapon(3), "GETGATLINGSND"),
        52 => ("Cross", ItemKind::Treasure(100), "BONUS1SND"),
        53 => ("Chalice", ItemKind::Treasure(500), "BONUS2SND"),
        54 => ("Chest", ItemKind::Treasure(1000), "BONUS3SND"),
        55 => ("Crown", ItemKind::Treasure(5000), "BONUS4SND"),
        56 => ("Extra life", ItemKind::Life { health: 100, ammo: 25 }, "BONUS1UPSND"),
        57 | 61 => ("Health", health(1, 12), "SLURPIESND"),
        71 => ("Ammo clip", ammo(4), "GETAMMOSND"),
        99 => ("Exit", ItemKind::Exit(None), "LEVELDONESND"),
        _ => return None,
    };
    Some(Item {
        position,
        page: (code != 99).then(|| standard_page(code)),
        counts_as_treasure: matches!(kind, ItemKind::Treasure(_) | ItemKind::Life { .. }),
        kind,
        label: label.into(),
        sound: Some(sound.into()),
        collected: false,
    })
}

/// What a definition's bonus script gives, judged by its name.
fn authored_item(object: &ObjectDefinition, position: Point, definition: &GameDefinition) -> Option<Item> {
    let script = object.script.as_deref().unwrap_or_default();
    let has = |part: &str| script.contains(part);
    let ammo = |pool: &str, amount| ItemKind::Ammo { pool: pool.into(), amount };
    let (kind, sound) = if has("key") && has("gold") {
        (ItemKind::Key(Key::Gold), "GETKEYSND")
    } else if has("key") && has("silver") {
        (ItemKind::Key(Key::Silver), "GETKEYSND")
    } else if script == "automap" {
        (ItemKind::Automap, "D_BONUSSND")
    } else if has("quiz_scroll") {
        (ItemKind::Quiz, "")
    } else if object.destination_map.is_some() || has("next_floor") || has("victory") {
        (ItemKind::Exit(object.destination_map), "")
    } else if has("weapon") || has("slingshot") {
        let numbered = script.rsplit('_').next().and_then(|number| number.parse::<u8>().ok());
        let matching = definition.weapons.values().filter(|weapon| has(&weapon.name) || Some(weapon.number) == numbered);
        let number = matching.map(|weapon| weapon.number).min().unwrap_or(2);
        (ItemKind::Weapon(number), if has("chaingun") || has("_3") { "GETGATLINGSND" } else { "GETMACHINESND" })
    } else if script == "feed_bag" {
        (ItemKind::FeedBag, "D_BONUSSND")
    } else if script == "feed_trough" {
        (ammo("feed", 25), "D_BONUSSND")
    } else if script == "feed" {
        (ammo("feed", 5), "D_BONUSSND")
    } else if script == "gascan" {
        (ammo("gas", 14), "D_BONUSSND")
    } else if script == "missiles_ammo" {
        (ammo("missile", 5), "D_BONUSSND")
    } else if has("ammo") || has("missile") || has("gascan") {
        let amount = if has("small") {
            4
        } else if has("25") {
            25
        } else {
            8
        };
        (ammo(PRIMARY_AMMO, amount), "GETAMMOSND")
    } else if has("extra_life") {
        (ItemKind::Life { health: 100, ammo: 25 }, "BONUS1UPSND")
    } else if script == "one_up" {
        (ItemKind::Life { health: 99, ammo: 0 }, "D_EXTRASND")
    } else if script == "fruit" {
        (ItemKind::Fruit, "D_BONUSSND")
    } else if object.treasure {
        let (score, sound) = [("crown", 5000, "BONUS4SND"), ("chest", 1000, "BONUS3SND"), ("chalice", 500, "BONUS2SND")]
            .into_iter()
            .find(|(part, ..)| has(part))
            .map_or((100, "BONUS1SND"), |(_, score, sound)| (score, sound));
        (ItemKind::Treasure(score), sound)
    } else if ["health", "bandaid", "food", "feed"].into_iter().any(has) {
        let (amount, below, sound) = if has("desperate") {
            (1, 12, "SLURPIESND")
        } else if has("large") {
            (25, 100, "HEALTH2SND")
        } else {
            (if has("medium") { 10 } else { 4 }, 100, "HEALTH1SND")
        };
        (ItemKind::Health { amount, below }, sound)
    } else {
        return None;
    };
    Some(Item {
        position,
        page: object.page,
        counts_as_treasure: object.treasure || matches!(kind, ItemKind::Treasure(_) | ItemKind::Fruit),
        kind,
        label: object.name.clone().or(object.script.clone()).unwrap_or_else(|| "Item".into()),
        sound: (!sound.is_empty()).then(|| sound.to_owned()),
        collected: false,
    })
}
