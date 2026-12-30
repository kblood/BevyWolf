//! The running level: player, actors, doors, secrets, pickups and projectiles.
//!
//! One tile is one unit. `x` grows east and `z` grows south, as in the map files.

mod duel;
mod entities;
mod placement;

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::sync::Arc;

pub use duel::Used;
use duel::too_near;
pub use entities::*;

use crate::definition::{Difficulty, GameDefinition, WeaponDefinition};
use crate::gamemap::WolfMap;
use crate::rng::Rng;

pub const TICS: f64 = 70.0;
/// Doors open at 1024 fixed-point units per tic (65535 is fully open).
const DOOR_SPEED: f64 = TICS * 1024.0 / 65_535.0;
const DOOR_HOLD_SECONDS: f64 = 300.0 / TICS;
/// Doors can be walked and seen through once they are this far open.
const DOOR_PASSABLE: f64 = 0.82;
const PUSHWALL_SPEED: f64 = TICS / 128.0;
const PUSHWALL_TILES: f64 = 2.0;
const PLAYER_RADIUS: f64 = 0.25;
const ENEMY_RADIUS: f64 = 0.24;
const SIGHT_TILES: f64 = 8.0;
const USE_REACH: f64 = 1.5;
const GUN_REACH: f64 = 14.0;
const KNIFE_REACH: f64 = 1.5;
const AIM_RADIUS: f64 = 0.38;
const FRUIT_PER_LIFE: u32 = 50;

pub struct World {
    pub map: WolfMap,
    pub definition: Option<Arc<GameDefinition>>,
    pub difficulty: Difficulty,
    pub spawn: Spawn,
    pub player: Player,
    pub enemies: Vec<Enemy>,
    pub fixtures: Vec<Fixture>,
    pub items: Vec<Item>,
    pub doors: Vec<Door>,
    pub pushwalls: Vec<Pushwall>,
    pub projectiles: Vec<Projectile>,
    pub explored: Vec<bool>,
    pub quiz: Option<QuizPrompt>,
    /// For tests: nothing hurts the player.
    pub invulnerable: bool,
    /// Set for a duel; see [`World::prepare_duel`].
    pub duel: bool,
    /// Where the other player of a duel stands, while alive.
    pub rival: Option<Point>,
    /// Play time on this floor.
    pub seconds: f64,
    /// Drained by the game after each update.
    pub events: Vec<Event>,
    pub rng: Rng,
    next_id: u32,
    death_notified: bool,
    can_continue: bool,
}

impl World {
    pub fn new(map: WolfMap, difficulty: Difficulty, definition: Option<Arc<GameDefinition>>, rng: Rng) -> Self {
        let mut world = Self {
            explored: vec![false; map.width * map.depth],
            map,
            definition,
            difficulty,
            spawn: Spawn { position: Point::default(), yaw: 0.0 },
            player: Player::new(8),
            enemies: Vec::new(),
            fixtures: Vec::new(),
            items: Vec::new(),
            doors: Vec::new(),
            pushwalls: Vec::new(),
            projectiles: Vec::new(),
            quiz: None,
            invulnerable: false,
            duel: false,
            rival: None,
            seconds: 0.0,
            events: Vec::new(),
            rng,
            next_id: 1,
            death_notified: false,
            can_continue: false,
        };
        world.player = world.fresh_player();
        world.place_doors();
        let spawn = world.place_objects();
        world.spawn = spawn.unwrap_or_else(|| world.open_spawn());
        world.explore(world.spawn.position);
        world
    }

    /// A small room with a door, guards and walls that needs no game data at all.
    pub fn training(difficulty: Difficulty, rng: Rng) -> Self {
        const SIZE: usize = 16;
        let mut walls = vec![0; SIZE * SIZE];
        let mut objects = walls.clone();
        for i in 0..SIZE {
            for (x, z) in [(i, 0), (i, SIZE - 1), (0, i), (SIZE - 1, i)] {
                walls[z * SIZE + x] = 2;
            }
        }
        for x in (3..=12).filter(|x| *x != 7) {
            walls[7 * SIZE + x] = if x % 2 == 1 { 3 } else { 4 };
        }
        walls[7 * SIZE + 7] = 91;
        for z in 2..=6 {
            walls[z * SIZE + 12] = 5;
        }
        objects[13 * SIZE + 2] = 19;
        for (x, z) in [(5, 4), (9, 4), (11, 11)] {
            objects[z * SIZE + x] = 108;
        }
        let map = WolfMap { number: 0, name: "Training".into(), width: SIZE, depth: SIZE, info: vec![0; SIZE * SIZE], walls, objects };
        Self::new(map, difficulty, None, rng)
    }

    fn fresh_player(&self) -> Player {
        Player::new(if self.is_noah() { 7 } else { 8 })
    }

    fn is_noah(&self) -> bool {
        self.definition.as_ref().is_some_and(|definition| definition.extension == "N3D")
    }

    fn take_id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id - 1
    }

    // ---- Simulation -------------------------------------------------------------------------

    pub fn update(&mut self, delta: f64, player: Point) {
        self.update_phases(delta, player, |_| ());
    }

    /// Time exploration, moving geometry/projectiles, actors, and pickups.
    pub fn measure_update(&mut self, delta: f64, player: Point, mut clock: impl FnMut() -> u32) -> [u32; 4] {
        let mut previous = clock();
        let mut phases = [0; 4];
        self.update_phases(delta, player, |phase| {
            let now = clock();
            phases[phase] = now.wrapping_sub(previous);
            previous = now;
        });
        phases
    }

    fn update_phases(&mut self, delta: f64, player: Point, mut complete: impl FnMut(usize)) {
        let delta = delta.max(0.0);
        self.seconds += delta;
        self.explore(player);
        complete(0);
        self.update_doors(delta, player);
        self.update_pushwalls(delta);
        self.update_projectiles(delta, player);
        complete(1);
        for index in 0..self.enemies.len() {
            if self.enemies[index].alive {
                self.update_enemy(index, delta, player);
            } else {
                self.update_corpse(index, delta);
            }
        }
        complete(2);
        if self.player.health > 0 {
            self.collect_items(player);
        } else if !self.death_notified {
            self.death_notified = true;
            self.can_continue = self.player.lives > 0;
            if self.can_continue {
                self.player.lives -= 1;
            }
            self.message(if self.can_continue { "You died. One life lost." } else { "Game over." });
            self.play("PLAYERDEATHSND", None);
            self.events.push(Event::PlayerDied);
        }
        complete(3);
    }

    fn update_doors(&mut self, delta: f64, player: Point) {
        for index in 0..self.doors.len() {
            let door = &self.doors[index];
            let may_close = door.motion == DoorMotion::Closing
                || (door.motion == DoorMotion::Resting && door.openness == 1.0 && door.open_time + delta >= DOOR_HOLD_SECONDS);
            let blocked = may_close && self.door_blocked(door, player);
            let door = &mut self.doors[index];
            match door.motion {
                DoorMotion::Opening => {
                    door.openness = (door.openness + delta * DOOR_SPEED).min(1.0);
                    if door.openness == 1.0 {
                        door.motion = DoorMotion::Resting;
                        door.open_time = 0.0;
                    }
                }
                DoorMotion::Closing if blocked => door.motion = DoorMotion::Opening,
                DoorMotion::Closing => {
                    door.openness = (door.openness - delta * DOOR_SPEED).max(0.0);
                    if door.openness == 0.0 {
                        door.motion = DoorMotion::Resting;
                    }
                }
                DoorMotion::Resting if door.openness == 1.0 => {
                    door.open_time += delta;
                    if door.open_time >= DOOR_HOLD_SECONDS && !blocked {
                        self.close_door(index, true);
                    }
                }
                DoorMotion::Resting => {}
            }
        }
    }

    fn door_blocked(&self, door: &Door, player: Point) -> bool {
        let center = door.center();
        let near = |point: Point| {
            !apart(point.x, center.x, 0.75) && !apart(point.z, center.z, 0.75) && (point.x - center.x).abs() < 0.75 && (point.z - center.z).abs() < 0.75
        };
        near(player)
            || self.rival.is_some_and(near)
            || self.enemies.iter().any(|enemy| enemy.alive && near(enemy.position))
            || self.items.iter().any(|item| !item.collected && item.position.tile() == door.tile)
    }

    fn open_door(&mut self, index: usize, distant: bool) {
        let door = &mut self.doors[index];
        door.motion = DoorMotion::Opening;
        door.open_time = 0.0;
        let cue = Cue::new(door.open_sound.as_deref(), Effect::Open);
        let at = distant.then(|| door.center());
        self.events.push(Event::Sound { cue, at });
    }

    fn close_door(&mut self, index: usize, distant: bool) {
        let door = &mut self.doors[index];
        door.motion = DoorMotion::Closing;
        let at = distant.then(|| door.center());
        if let Some(sound) = door.close_sound.clone() {
            self.play(&sound, at);
        }
    }

    fn update_pushwalls(&mut self, delta: f64) {
        let mut sounds = Vec::new();
        for wall in self.pushwalls.iter_mut().filter(|wall| wall.moving) {
            let start = Point::tile_center(wall.origin);
            let travelled = (start.distance(wall.position) + delta * PUSHWALL_SPEED).min(PUSHWALL_TILES);
            wall.position = start.along(Point::new(f64::from(wall.direction.0), f64::from(wall.direction.1)), travelled);
            wall.moving = travelled < PUSHWALL_TILES - 1e-9;
            wall.sound_tics += delta * TICS;
            if wall.sound_repeat_tics.is_some_and(|repeat| wall.sound_tics >= f64::from(repeat)) {
                wall.sound_tics = 0.0;
                sounds.extend(wall.push_sound.clone().map(|sound| (sound, wall.position)));
            }
        }
        for (sound, at) in sounds {
            self.play(&sound, Some(at));
        }
    }

    fn update_corpse(&mut self, index: usize, delta: f64) {
        let snoozes = self.definition.as_ref().is_some_and(|definition| definition.snooze_pages.is_some());
        let enemy = &mut self.enemies[index];
        enemy.death_tics += delta * TICS;
        if snoozes {
            enemy.snooze = (enemy.snooze + 3.0 * delta * TICS) % 256.0;
        }
        if advance_timer(&mut enemy.morph_delay, delta) {
            self.morph(index);
        } else if advance_timer(&mut enemy.victory_delay, delta) {
            self.message("Victory!");
            self.events.push(Event::LevelComplete(None));
        }
    }

    /// The next phase of a boss steps out of the previous one.
    fn morph(&mut self, index: usize) {
        let Some(definition) = self.definition.clone() else { return };
        let source = self.enemies[index].clone();
        let Some(name) = source.profile.morph_actor.as_deref().filter(|name| definition.actors.contains_key(*name)) else { return };
        let mut enemy = self.actor(&definition, name, source.position, self.difficulty);
        enemy.facing = source.facing;
        enemy.alerted = true;
        enemy.attack_cooldown = 0.4;
        self.enemies.push(enemy);
    }

    fn update_enemy(&mut self, index: usize, delta: f64, player: Point) {
        let enemy = &mut self.enemies[index];
        if enemy.attack_cooldown != 0.0 {
            enemy.attack_cooldown = (enemy.attack_cooldown - delta).max(0.0);
        }
        if enemy.attack_time != 0.0 {
            enemy.attack_time = (enemy.attack_time - delta).max(0.0);
        }
        enemy.attack_tics = if enemy.attack_time > 0.0 { enemy.attack_tics + delta * TICS } else { 0.0 };
        if enemy.pain_time != 0.0 {
            enemy.pain_time = (enemy.pain_time - delta).max(0.0);
        }
        enemy.moving = false;
        let position = enemy.position;
        let out_of_sight = apart(position.x, player.x, SIGHT_TILES) || apart(position.z, player.z, SIGHT_TILES);
        // Only used where the player is near enough to be seen.
        let offset = if out_of_sight { Point::default() } else { position.towards(player) };
        let distance = (!out_of_sight && offset.x.abs() < SIGHT_TILES && offset.z.abs() < SIGHT_TILES
            && offset.dot(offset) < SIGHT_TILES * SIGHT_TILES && (enemy.alerted || notices(enemy, offset)))
            .then(|| offset.x.hypot(offset.z));
        let visible = distance.is_some_and(|distance| self.sight_with_distance(position, player, distance));
        if visible && !self.enemies[index].alerted {
            self.alert(index, true);
        }
        let enemy = &mut self.enemies[index];
        if !enemy.alerted {
            if enemy.patrolling {
                self.patrol(index, delta, player);
            }
            return;
        }
        if !visible {
            enemy.touch_remainder = 0.0;
            if let Some(distance) = distance {
                self.open_door_between(position, player, distance);
            }
            return;
        }
        if enemy.reaction_delay > 0.0 {
            enemy.reaction_delay = (enemy.reaction_delay - delta).max(0.0);
            return;
        }
        let distance = distance.expect("visible actors have a measured distance");
        let toward = (distance > 1e-3).then(|| Point::new(offset.x / distance, offset.z / distance));
        if let Some(toward) = toward {
            let retreats = enemy.profile.flee_when_near && distance < 4.0;
            let direction = if retreats { Point::new(-toward.x, -toward.z) } else { toward };
            enemy.facing = Some(direction);
            if distance > 0.8 {
                let speed = enemy.movement_speed;
                self.walk(index, direction, speed, delta, player);
            }
        }

        let enemy = &mut self.enemies[index];
        if let Some(touch) = enemy.profile.touch_damage {
            let accumulated = if distance <= 1.0 { enemy.touch_remainder + touch * TICS * delta } else { 0.0 };
            enemy.touch_remainder = accumulated.fract();
            self.hurt_player(accumulated as i32);
            return;
        }
        let (range, interval) = enemy.reach();
        if distance < range && enemy.attack_cooldown == 0.0 {
            enemy.attack_cooldown = interval;
            // Even those who were backing away turn to shoot.
            enemy.facing = toward.or(enemy.facing);
            self.attack(index, offset, distance);
        }
    }

    fn attack(&mut self, index: usize, offset: Point, distance: f64) {
        let enemy = &mut self.enemies[index];
        let tics: u32 = enemy.profile.attack_frames.iter().map(|frame| frame.tics).sum();
        enemy.attack_time = if tics > 0 { f64::from(tics) / TICS } else { 0.16 };
        enemy.attack_tics = 0.0;
        let (at, kind, sound, profile) = (enemy.position, enemy.kind, enemy.attack_sound(), enemy.profile.clone());
        if let Some(sound) = sound {
            self.play(sound, Some(at));
        }
        if let (Some(name), Some(direction)) = (&profile.attack_projectile, offset.normalized())
            && self.launch(name, at, direction, Owner::Enemy)
        {
            return;
        }
        let damage = self.hitscan_damage(kind, offset);
        self.hurt_player(damage);
        if distance <= 1.0 {
            self.hurt_player(profile.point_blank_damage.unwrap_or(0));
        }
    }

    /// T_Path actors follow their facing and the map's turn markers until they notice the player.
    fn patrol(&mut self, index: usize, delta: f64, player: Point) {
        let (x, z) = self.enemies[index].position.tile();
        let object = self.tile_index(x, z).map(|tile| self.map.objects[tile]);
        let turn = object.zip(self.definition.as_ref()).and_then(|(object, definition)| placement::facing(definition.turns.get(&object)?));
        let enemy = &mut self.enemies[index];
        enemy.facing = turn.or(enemy.facing);
        let speed = enemy.patrol_speed.unwrap_or(enemy.movement_speed);
        if let Some(direction) = enemy.facing {
            self.walk(index, direction, speed, delta, player);
        }
    }

    fn walk(&mut self, index: usize, direction: Point, speed: f64, delta: f64, player: Point) {
        let next = self.enemies[index].position.along(direction, speed * delta);
        let free = speed > 0.0
            && self.is_open(next, ENEMY_RADIUS)
            && (apart(player.x, next.x, 0.5) || apart(player.z, next.z, 0.5) || player.distance_squared(next) >= 0.5 * 0.5)
            && !self.enemies.iter().enumerate().any(|(other, enemy)| other != index && enemy.alive && enemy.position.within(next, 0.48, 0.48 * 0.48));
        if free {
            let enemy = &mut self.enemies[index];
            enemy.position = next;
            enemy.moving = true;
            enemy.walk_tics += delta * TICS;
        }
    }

    fn alert(&mut self, index: usize, delayed: bool) {
        let enemy = &mut self.enemies[index];
        if enemy.alerted {
            return;
        }
        enemy.alerted = true;
        let (at, profile) = (enemy.position, enemy.profile.clone());
        if delayed {
            let (minimum, maximum) = profile.reaction.unwrap_or((0, 0));
            enemy.reaction_delay = f64::from(self.rng.between(minimum as i32, maximum as i32)) / TICS;
        }
        if let Some(sound) = &profile.alert_sound {
            self.play(sound, Some(at));
        }
    }

    /// Alerted actors open an unlocked door that stands directly between them and the player.
    fn open_door_between(&mut self, from: Point, to: Point, distance: f64) {
        for (x, z) in tiles_between(from, to, distance) {
            if let Some(index) = self.doors.iter().position(|door| door.tile == (x, z)) {
                let door = &self.doors[index];
                if door.lock == Lock::None && door.motion != DoorMotion::Opening && door.openness < 1.0 {
                    self.open_door(index, true);
                }
                return;
            }
            if self.is_wall(x, z) {
                return;
            }
        }
    }

    fn update_projectiles(&mut self, delta: f64, player: Point) {
        let mut projectiles = std::mem::take(&mut self.projectiles);
        projectiles.retain_mut(|projectile| !self.fly(projectile, delta, player));
        self.projectiles = projectiles;
    }

    /// Moves one projectile and reports whether it hit something.
    fn fly(&mut self, projectile: &mut Projectile, delta: f64, player: Point) -> bool {
        let distance = projectile.speed * delta;
        let steps = (distance / 0.15).ceil().max(1.0);
        let radius = projectile.collision_radius.max(0.0);
        let radius_squared = radius * radius;
        for _ in 0..steps as u32 {
            projectile.position = projectile.position.along(projectile.direction, distance / steps);
            let at = projectile.position;
            let (x, z) = at.tile();
            let target = match projectile.owner {
                Owner::Enemy => None,
                Owner::Player => self.enemies.iter().position(|enemy| enemy.alive && enemy.position.distance_squared(at) < radius_squared),
            };
            if self.is_wall(x, z) {
                if matches!(projectile.name.as_str(), "rocket" | "hrocket" | "missile") {
                    self.play("MISSILEHITSND", Some(at));
                }
                return true;
            }
            if let Some(target) = target {
                let damage = self.rng.between(projectile.min_damage, projectile.max_damage);
                self.hurt_enemy(target, damage);
                return true;
            }
            if projectile.owner == Owner::Enemy && player.distance_squared(at) < radius_squared {
                let damage = self.rng.between(projectile.min_damage, projectile.max_damage);
                self.hurt_player(damage);
                return true;
            }
        }
        false
    }

    fn launch(&mut self, name: &str, from: Point, direction: Point, owner: Owner) -> bool {
        let Some(definition) = self.definition.as_ref().and_then(|definition| definition.projectiles.get(name)) else { return false };
        let projectile = Projectile {
            id: self.next_id,
            name: name.to_owned(),
            position: from.along(direction, 0.38),
            direction,
            owner,
            speed: definition.speed,
            min_damage: definition.min_damage,
            max_damage: definition.max_damage,
            collision_radius: definition.collision_radius,
            page: definition.sprite_page,
        };
        self.next_id += 1;
        self.projectiles.push(projectile);
        true
    }

    // ---- Player actions ---------------------------------------------------------------------

    /// Moves along each axis separately, so the player slides along walls.
    pub fn move_player(&self, position: &mut Point, dx: f64, dz: f64) {
        if self.player.health <= 0 {
            return;
        }
        // Short steps keep a slow frame from carrying the player through a corner.
        let steps = (dx.abs().max(dz.abs()) / 0.2).ceil().max(1.0);
        let (dx, dz) = (dx / steps, dz / steps);
        for _ in 0..steps as u32 {
            let sideways = Point::new(position.x + dx, position.z);
            if self.may_step(*position, sideways) {
                *position = sideways;
            }
            let forwards = Point::new(position.x, position.z + dz);
            if self.may_step(*position, forwards) {
                *position = forwards;
            }
        }
    }

    pub fn player_fits(&self, position: Point) -> bool {
        self.fits_floor(position) && self.rival.is_none_or(|rival| !too_near(rival, position))
    }

    /// Like `player_fits`, but someone already too near the other player of a duel may still walk away: where that one
    /// is comes late, so the two can get closer than they should.
    fn may_step(&self, from: Point, to: Point) -> bool {
        self.fits_floor(to) && self.rival.is_none_or(|rival| !too_near(rival, to) || rival.distance_squared(to) > rival.distance_squared(from))
    }

    fn fits_floor(&self, position: Point) -> bool {
        self.is_open(position, PLAYER_RADIUS)
            && !self.enemies.iter().any(|enemy| enemy.alive && enemy.position.distance_squared(position) < (PLAYER_RADIUS + 0.32) * (PLAYER_RADIUS + 0.32))
    }

    pub fn weapon(&self) -> WeaponDefinition {
        self.weapon_ref().into_owned()
    }

    /// Borrows the current weapon's definition when it comes from the game data.
    pub fn weapon_ref(&self) -> Cow<'_, WeaponDefinition> {
        let number = self.player.weapon;
        if let Some(weapon) = self.definition.as_ref().and_then(|definition| definition.weapons.get(&number)) {
            return Cow::Borrowed(weapon);
        }
        let (number, name, ammo_per_shot, rapid_fire) = match number {
            0 => (0, "knife", 0, false),
            2 => (2, "machine gun", 1, true),
            3 => (3, "gatling gun", 1, true),
            _ => (1, "pistol", 1, false),
        };
        Cow::Owned(WeaponDefinition { number, name: name.into(), ammo_per_shot, rapid_fire, ..WeaponDefinition::default() })
    }

    pub fn current_ammo(&self) -> i32 {
        let pool = self.definition.as_ref().and_then(|def| def.weapons.get(&self.player.weapon)?.ammo_type.as_deref());
        self.player.ammo(pool.unwrap_or_default())
    }

    /// Fires the current weapon. False when nothing left the barrel.
    pub fn fire(&mut self, origin: Point, direction: Point) -> bool {
        let Some(direction) = direction.normalized().filter(|_| self.player.health > 0) else { return false };
        let weapon = self.weapon();
        let pool = weapon.ammo_type.as_deref().unwrap_or_default();
        if self.player.ammo(pool) < weapon.ammo_per_shot {
            self.message("Out of ammo");
            if let Some(sound) = &weapon.no_ammo_sound {
                self.play(sound, None);
            }
            return false;
        }
        self.player.add_ammo(pool, -weapon.ammo_per_shot);
        self.events.push(Event::Sound { cue: Cue::new(weapon.fire_sound.as_deref(), Effect::Shot), at: None });
        if let Some(projectile) = &weapon.projectile
            && self.launch(projectile, origin, direction, Owner::Player)
        {
            return true;
        }
        let melee = weapon.ammo_per_shot <= 0;
        let reach = if melee { KNIFE_REACH } else { GUN_REACH };
        let target = self
            .enemies
            .iter()
            .enumerate()
            .filter(|(_, enemy)| enemy.alive)
            .filter_map(|(index, enemy)| {
                let offset = origin.towards(enemy.position);
                let along = offset.dot(direction);
                let miss = Point::default().along(direction, along).distance(offset);
                let hit = along > 0.0 && along <= reach && miss <= AIM_RADIUS && self.line_of_sight(origin, enemy.position);
                hit.then_some((index, along))
            })
            .min_by(|left, right| left.1.total_cmp(&right.1));
        let rival = self.rival.and_then(|rival| {
            let offset = origin.towards(rival);
            let along = offset.dot(direction);
            let miss = Point::default().along(direction, along).distance(offset);
            (along > 0.0 && along <= reach && miss <= AIM_RADIUS && self.line_of_sight(origin, rival)).then_some(along)
        });
        if let Some(distance) = rival.filter(|distance| target.is_none_or(|(_, enemy)| *distance < enemy)) {
            let damage = self.weapon_damage(melee, distance, true);
            self.events.push(Event::RivalHit(damage));
        } else if let Some((index, distance)) = target {
            let damage = self.weapon_damage(melee, distance, self.enemies[index].alerted);
            self.hurt_enemy(index, damage);
        }
        true
    }

    pub fn select_weapon(&mut self, number: u8) -> bool {
        let owned = self.player.weapons.contains(&number);
        if owned {
            self.player.weapon = number;
        } else {
            self.message("Weapon not available");
        }
        owned
    }

    pub fn cycle_weapon(&mut self) {
        let current = self.player.weapon;
        let next = self.player.weapons.iter().find(|number| **number > current).or(self.player.weapons.first());
        self.player.weapon = next.copied().unwrap_or(current);
    }

    /// Operates the elevator switch, door or secret wall in front of the player.
    pub fn use_at(&mut self, position: Point, forward: Point) -> bool {
        let Some(forward) = forward.normalized() else { return false };
        if self.use_elevator_switch(position, forward) {
            return true;
        }
        let doors = self.doors.iter().map(Door::center).enumerate();
        if let Some(door) = nearest_ahead(position, forward, doors) {
            return self.use_door(door, position);
        }
        let secrets = self.pushwalls.iter().enumerate().filter(|(_, wall)| !wall.activated).map(|(index, wall)| (index, wall.position));
        if let Some(wall) = nearest_ahead(position, forward, secrets) {
            return self.push(wall, forward);
        }
        self.message("Nothing to use");
        false
    }

    fn use_door(&mut self, index: usize, position: Point) -> bool {
        let door = &self.doors[index];
        match door.lock {
            Lock::Elevator if self.duel => {
                self.message("The lift does not go in a duel");
                return false;
            }
            Lock::Elevator => {
                self.finish(position);
                return true;
            }
            Lock::Key(key) if !self.player.keys.contains(&key) => {
                let cue = Cue::new(door.locked_sound.as_deref(), Effect::Locked);
                self.message(&format!("Requires the {} key", key.name()));
                self.events.push(Event::Sound { cue, at: None });
                return false;
            }
            Lock::Key(_) | Lock::None => {}
        }
        // As in the original, using an open door closes it.
        if door.openness == 1.0 && !self.door_blocked(door, position) {
            self.close_door(index, false);
            self.events.push(Event::Used(Used::Door { index: index as u8, open: false }));
        } else if door.openness < 1.0 {
            self.open_door(index, false);
            self.events.push(Event::Used(Used::Door { index: index as u8, open: true }));
        }
        true
    }

    /// Elevator switches are painted on the east and west walls only.
    fn use_elevator_switch(&mut self, position: Point, forward: Point) -> bool {
        if self.duel || forward.x.abs() < forward.z.abs() {
            return false;
        }
        let (x, z) = position.tile();
        let Some(tile) = self.tile_index(x + forward.x.signum() as i32, z) else { return false };
        let switches = self.definition.as_ref().and_then(|definition| definition.elevator_switches.get(&self.map.walls[tile]).copied());
        let Some(pressed) = switches else { return false };
        self.map.walls[tile] = pressed.unwrap_or(self.map.walls[tile]);
        self.play("LEVELDONESND", None);
        self.finish(position);
        true
    }

    fn finish(&mut self, position: Point) {
        self.message("Level complete");
        let destination = self.definition.as_ref().and_then(|definition| {
            let map = definition.maps.get(&self.map.number)?;
            let alternate = map.alt_elevator_to.filter(|_| self.on_alternate_elevator(definition, position));
            alternate.or(map.elevator_to)
        });
        self.events.push(Event::LevelComplete(destination));
    }

    fn on_alternate_elevator(&self, definition: &GameDefinition, position: Point) -> bool {
        let (x, z) = position.tile();
        self.tile_index(x, z).is_some_and(|tile| {
            definition.alt_elevator_tiles.contains(&self.map.walls[tile]) || definition.alt_elevator_info_tiles.contains(&self.map.objects[tile])
        })
    }

    fn push(&mut self, index: usize, forward: Point) -> bool {
        if self.pushwalls.iter().any(|wall| wall.moving) {
            self.message("A secret door is already moving");
            return false;
        }
        let direction = if forward.x.abs() >= forward.z.abs() { (forward.x.signum() as i32, 0) } else { (0, forward.z.signum() as i32) };
        let wall = &self.pushwalls[index];
        let open = (1..=PUSHWALL_TILES as i32).all(|step| {
            let (x, z) = (wall.origin.0 + direction.0 * step, wall.origin.1 + direction.1 * step);
            !self.is_wall(x, z)
                && !self.fixtures.iter().any(|fixture| fixture.blocking && fixture.position.tile() == (x, z))
                && !self.enemies.iter().any(|enemy| enemy.alive && enemy.position.tile() == (x, z))
                && self.rival.is_none_or(|rival| (rival.x - f64::from(x) - 0.5).abs() >= 0.75 || (rival.z - f64::from(z) - 0.5).abs() >= 0.75)
        });
        let (sound, effect) = if open { (&wall.push_sound, Effect::Open) } else { (&wall.blocked_sound, Effect::Locked) };
        let cue = Cue::new(sound.as_deref(), effect);
        self.message(if open { "You found a secret!" } else { "Secret door is blocked" });
        self.events.push(Event::Sound { cue, at: None });
        if open {
            let wall = &mut self.pushwalls[index];
            wall.direction = direction;
            wall.activated = true;
            wall.moving = true;
            self.events.push(Event::Used(Used::Wall { index: index as u8, east: direction.0 as i8, south: direction.1 as i8 }));
        }
        open
    }

    /// Resolves the quiz on screen with the original rewards.
    pub fn answer_quiz(&mut self, answer: usize) {
        let Some(quiz) = self.quiz.take() else { return };
        if quiz.correct == answer {
            self.add_score(1000);
            let feed = if self.player.health < 100 { 10 } else { 25 };
            self.player.heal(25);
            self.player.add_ammo(PRIMARY_AMMO, feed);
            self.play("PERCENT100SND", None);
            self.message("Correct!");
        } else {
            self.player.heal(4);
            self.play("NOBONUSSND", None);
            self.message("Incorrect!");
        }
    }

    // ---- Combat -----------------------------------------------------------------------------

    /// Knife and pistol damage, including the bonus against a target that has not noticed the player.
    fn weapon_damage(&mut self, melee: bool, distance: f64, alerted: bool) -> i32 {
        if melee {
            return self.rng.byte() >> 4;
        }
        if distance >= 4.0 && f64::from(self.rng.byte()) / 12.0 < distance {
            return 0;
        }
        let damage = self.rng.byte() / if distance < 2.0 { 4 } else { 6 };
        if alerted { damage } else { damage * 2 }
    }

    /// Enemy hitscan fire: chance to hit and damage fall off with the longest axis of the distance.
    fn hitscan_damage(&mut self, kind: EnemyKind, offset: Point) -> i32 {
        if kind == EnemyKind::Dog {
            return 4;
        }
        let distance = offset.x.abs().max(offset.z.abs());
        if self.rng.byte() >= 160 - distance as i32 * 16 {
            return 0;
        }
        let divisor = match distance {
            ..2.0 => 4,
            ..4.0 => 8,
            _ => 16,
        };
        self.rng.byte() / divisor
    }

    fn hurt_player(&mut self, damage: i32) {
        let damage = match (self.difficulty, self.is_noah()) {
            (0, _) => damage / 4,
            (1, true) => damage / 2,
            (2, true) => damage - damage / 4,
            _ => damage,
        };
        if damage <= 0 || self.player.health == 0 || self.invulnerable {
            return;
        }
        self.player.health = (self.player.health - damage).max(0);
        self.events.push(Event::PlayerHurt(damage));
        self.events.push(Event::Sound { cue: Cue::Effect(Effect::Hurt), at: None });
    }

    fn hurt_enemy(&mut self, index: usize, damage: i32) {
        self.enemies[index].health -= damage;
        if self.enemies[index].health > 0 {
            self.alert(index, false);
            let enemy = &mut self.enemies[index];
            if damage > 0 && !enemy.profile.pain_frames.is_empty() {
                enemy.pain_pose = self.rng.below(enemy.profile.pain_frames.len());
                let tics = enemy.profile.pain_frames[enemy.pain_pose].tics;
                enemy.pain_time = if tics > 0 { f64::from(tics) / TICS } else { 0.14 };
            }
            return;
        }
        let enemy = &mut self.enemies[index];
        enemy.alive = false;
        enemy.moving = false;
        enemy.victory_delay = enemy.profile.victory_delay;
        enemy.morph_delay = enemy.profile.morph_actor.is_some().then(|| enemy.profile.morph_delay.unwrap_or(0.0));
        let sound = Event::Sound { cue: Cue::new(enemy.death_sound(), Effect::Kill), at: Some(enemy.position) };
        let (morphs, boss, score) = (enemy.morph_delay.is_some(), enemy.kind == EnemyKind::Boss, enemy.score());
        self.events.push(sound);
        if !morphs {
            self.add_score(score);
            self.drop_item(index);
            if boss {
                self.message("Boss defeated");
            }
        }
    }

    fn add_score(&mut self, amount: i32) {
        if self.player.add_score(amount) {
            self.play(if self.is_noah() { "D_EXTRASND" } else { "BONUS1UPSND" }, None);
        }
    }

    // ---- Pickups ----------------------------------------------------------------------------

    fn collect_items(&mut self, player: Point) {
        let (left, right) = (player.x - 0.5, player.x + 0.5);
        let (top, bottom) = (player.z - 0.5, player.z + 0.5);
        for index in 0..self.items.len() {
            let item = &self.items[index];
            if item.collected || item.position.x < left || item.position.x > right || item.position.z < top || item.position.z > bottom {
                continue;
            }
            if apart(item.position.x, player.x, 0.48) || apart(item.position.z, player.z, 0.48) || item.position.distance_squared(player) > 0.48 * 0.48 || !self.wants(&item.kind) {
                continue;
            }
            let item = item.clone();
            self.items[index].collected = true;
            self.events.push(Event::PlayerPickedUp);
            let mut sound = item.sound;
            match item.kind {
                ItemKind::Key(key) => {
                    self.player.keys.insert(key);
                }
                ItemKind::Health { amount, .. } => self.player.heal(amount),
                ItemKind::Life { health, ammo } => {
                    self.player.heal(health);
                    self.player.lives += 1;
                    self.player.add_ammo(PRIMARY_AMMO, ammo);
                }
                ItemKind::Ammo { pool, amount } => self.player.add_ammo(&pool, amount),
                ItemKind::FeedBag => {
                    let maximum = (self.player.ammo_maximum(PRIMARY_AMMO) + 100).min(299);
                    self.player.ammo_maximum.insert(PRIMARY_AMMO.to_owned(), maximum);
                    self.player.add_ammo(PRIMARY_AMMO, 10);
                    self.player.add_ammo("gas", 1);
                    self.player.add_ammo("missile", 1);
                }
                ItemKind::Weapon(number) => {
                    self.player.add_ammo(PRIMARY_AMMO, 6);
                    match number {
                        4 => self.player.add_ammo("gas", 20),
                        5 => self.player.add_ammo("missile", 5),
                        _ => {}
                    }
                    self.player.weapons.insert(number);
                    self.player.weapon = number;
                }
                ItemKind::Treasure(score) => self.add_score(score),
                ItemKind::Fruit => {
                    self.player.fruit = (self.player.fruit + 1) % FRUIT_PER_LIFE;
                    if self.player.fruit == 0 {
                        self.player.lives += 1;
                        sound = Some("D_EXTRASND".to_owned());
                    }
                }
                ItemKind::Automap => self.explored.fill(true),
                ItemKind::Quiz => {
                    self.quiz = self.next_quiz();
                    if self.quiz.is_some() {
                        self.events.push(Event::Quiz);
                        return;
                    }
                }
                ItemKind::Exit(destination) => {
                    self.message("Level complete");
                    self.events.push(Event::LevelComplete(destination));
                    return;
                }
            }
            self.message(&item.label);
            self.events.push(Event::Sound { cue: Cue::new(sound.as_deref(), Effect::Pickup), at: None });
        }
    }

    /// Pickups that would do nothing stay on the floor.
    fn wants(&self, kind: &ItemKind) -> bool {
        match kind {
            ItemKind::Health { below, .. } => self.player.health < *below,
            ItemKind::Ammo { pool, .. } => !self.player.is_full(pool),
            ItemKind::Quiz => self.player.health < 100 || !self.player.is_full(PRIMARY_AMMO),
            _ => true,
        }
    }

    fn next_quiz(&mut self) -> Option<QuizPrompt> {
        let questions = &self.definition.as_ref()?.quiz;
        let index = self.player.quiz_index % questions.len().max(1);
        let question = questions.get(index)?;
        self.player.quiz_index = (index + 1) % questions.len();
        Some(QuizPrompt {
            text: question.text.clone(),
            reference: (self.difficulty <= 1).then(|| question.reference.clone()),
            answers: question.answers.clone(),
            correct: question.correct,
        })
    }

    // ---- Geometry ---------------------------------------------------------------------------

    pub fn tile_index(&self, x: i32, z: i32) -> Option<usize> {
        let (x, z) = (usize::try_from(x).ok()?, usize::try_from(z).ok()?);
        (x < self.map.width && z < self.map.depth).then_some(z * self.map.width + x)
    }

    pub fn is_wall_tile(&self, tile: u16) -> bool {
        tile >= 1 && tile <= self.definition.as_ref().map_or(64, |definition| definition.max_wall_tiles)
    }

    pub fn is_pushwall_origin(&self, x: i32, z: i32) -> bool {
        self.pushwalls.iter().any(|wall| wall.origin == (x, z))
    }

    /// Whether the tile stops movement and sight right now. Everything outside the map does.
    pub fn is_wall(&self, x: i32, z: i32) -> bool {
        let Some(tile) = self.tile_index(x, z) else { return true };
        let origin = self.is_pushwall_origin(x, z);
        if self.is_wall_tile(self.map.walls[tile]) && !origin {
            return true;
        }
        if self.pushwalls.iter().any(|wall| wall.position.tile() == (x, z)) {
            return true;
        }
        !origin && self.doors.iter().any(|door| door.tile == (x, z) && door.openness < DOOR_PASSABLE)
    }

    pub fn is_explored(&self, x: i32, z: i32) -> bool {
        self.tile_index(x, z).is_some_and(|tile| self.explored[tile])
    }

    fn is_open(&self, at: Point, radius: f64) -> bool {
        let (left, top) = Point::new(at.x - radius, at.z - radius).tile();
        let (right, bottom) = Point::new(at.x + radius, at.z + radius).tile();
        let reach = radius + 0.5;
        let near = |wall: &Pushwall| {
            !apart(wall.position.x, at.x, reach) && !apart(wall.position.z, at.z, reach) && (wall.position.x - at.x).abs() < reach && (wall.position.z - at.z).abs() < reach
        };
        let fixture_radius = radius + 0.34;
        let fixture_range = fixture_radius * fixture_radius;
        !self.is_wall(left, top)
            && (left == right || !self.is_wall(right, top))
            && (top == bottom || !self.is_wall(left, bottom) && (left == right || !self.is_wall(right, bottom)))
            && !self.fixtures.iter().any(|fixture| fixture.blocking && fixture.position.within(at, fixture_radius, fixture_range))
            && !self.pushwalls.iter().any(near)
    }

    fn line_of_sight(&self, from: Point, to: Point) -> bool {
        self.sight_with_distance(from, to, from.distance(to))
    }

    fn sight_with_distance(&self, from: Point, to: Point, distance: f64) -> bool {
        tiles_between(from, to, distance).all(|(x, z)| !self.is_wall(x, z))
    }

    /// Reveals the room around the player on the automap, up to its walls and closed doors.
    fn explore(&mut self, at: Point) {
        const REACH: i32 = 6;
        const SIDE: usize = (2 * REACH + 1) as usize;
        let (center_x, center_z) = at.tile();
        let (left, top) = (center_x - REACH, center_z - REACH);
        let mut blocked = [[true; SIDE]; SIDE];
        let max_wall = self.definition.as_ref().map_or(64, |definition| definition.max_wall_tiles);
        for (z, row) in blocked.iter_mut().enumerate() {
            for (x, entry) in row.iter_mut().enumerate() {
                if let Some(tile) = self.tile_index(left + x as i32, top + z as i32) {
                    *entry = (1..=max_wall).contains(&self.map.walls[tile]);
                }
            }
        }
        let mut mark = |(x, z), solid| {
            let (col, row) = ((x - left) as usize, (z - top) as usize);
            if col < SIDE && row < SIDE && self.tile_index(x, z).is_some() {
                blocked[row][col] = solid;
            }
        };
        // Same order of precedence as is_wall: moving walls, their origins,
        // solid map tiles and finally doors.
        for door in &self.doors {
            if door.openness < DOOR_PASSABLE {
                mark(door.tile, true);
            }
        }
        for wall in &self.pushwalls {
            mark(wall.origin, false);
        }
        for wall in &self.pushwalls {
            mark(wall.position.tile(), true);
        }

        let center = REACH as usize;
        let mut reached = [[false; SIDE]; SIDE];
        reached[center][center] = true;
        let mut ahead = [(center, center); SIDE * SIDE];
        let mut len = 1;
        if let Some(tile) = self.tile_index(center_x, center_z) {
            self.explored[tile] = true;
        }
        while len != 0 {
            len -= 1;
            let (x, z) = ahead[len];
            for row in z.saturating_sub(1)..=(z + 1).min(SIDE - 1) {
                for col in x.saturating_sub(1)..=(x + 1).min(SIDE - 1) {
                    if reached[row][col] {
                        continue;
                    }
                    reached[row][col] = true;
                    if let Some(tile) = self.tile_index(left + col as i32, top + row as i32) {
                        self.explored[tile] = true;
                    }
                    if !blocked[row][col] {
                        ahead[len] = (col, row);
                        len += 1;
                    }
                }
            }
        }
    }

    // ---- Saving -----------------------------------------------------------------------------

    pub fn snapshot(&self) -> Snapshot {
        let level = LevelState {
            enemies: self.enemies.clone(),
            items: self.items.clone(),
            doors: self.doors.clone(),
            pushwalls: self.pushwalls.clone(),
            projectiles: self.projectiles.clone(),
            explored: self.explored.clone(),
            quiz: self.quiz.clone(),
            seconds: self.seconds,
        };
        Snapshot { player: self.player.clone(), level: Some(level) }
    }

    /// What the player takes along to the next floor.
    pub fn transition(&self) -> Snapshot {
        Snapshot { player: Player { keys: BTreeSet::new(), ..self.player.clone() }, level: None }
    }

    pub fn can_continue(&self) -> bool {
        self.death_notified && self.can_continue
    }

    /// The floor starts over after a death; only score and lives survive.
    pub fn restart(&self) -> Snapshot {
        let Player { lives, score, next_extra_life, fruit, .. } = self.player;
        Snapshot { player: Player { lives, score, next_extra_life, fruit, ..self.fresh_player() }, level: None }
    }

    /// Continues from a snapshot. Returns false when it was made on a different map.
    pub fn restore(&mut self, snapshot: Snapshot) -> bool {
        if let Some(level) = snapshot.level {
            if (level.doors.len(), level.pushwalls.len(), level.explored.len()) != (self.doors.len(), self.pushwalls.len(), self.explored.len()) {
                return false;
            }
            self.enemies = level.enemies;
            for enemy in &mut self.enemies {
                let profile = self.definition.as_ref().and_then(|definition| definition.actors.get(&enemy.actor));
                enemy.profile = Arc::new(profile.cloned().unwrap_or_default());
            }
            self.items = level.items;
            self.doors = level.doors;
            self.pushwalls = level.pushwalls;
            self.projectiles = level.projectiles;
            self.explored = level.explored;
            self.quiz = level.quiz;
            self.seconds = level.seconds;
            let ids = self.enemies.iter().map(|enemy| enemy.id).chain(self.projectiles.iter().map(|projectile| projectile.id));
            self.next_id = ids.max().unwrap_or(0) + 1;
        }
        self.player = snapshot.player;
        self.death_notified = self.player.health == 0;
        true
    }

    pub fn stats(&self) -> LevelStats {
        let treasure = || self.items.iter().filter(|item| item.counts_as_treasure);
        LevelStats {
            kills: self.enemies.iter().filter(|enemy| !enemy.alive).count(),
            total_kills: self.enemies.len(),
            secrets: self.pushwalls.iter().filter(|wall| wall.activated).count(),
            total_secrets: self.pushwalls.len(),
            treasure: treasure().filter(|item| item.collected).count(),
            total_treasure: treasure().count(),
        }
    }

    fn message(&mut self, text: &str) {
        self.events.push(Event::Message(text.to_owned()));
    }

    fn play(&mut self, name: &str, at: Option<Point>) {
        self.events.push(Event::Sound { cue: Cue::Named(name.to_owned()), at });
    }
}

/// Counts down and reports the moment it reaches zero, after which the timer is gone.
fn advance_timer(timer: &mut Option<f64>, delta: f64) -> bool {
    let Some(remaining) = timer else { return false };
    *remaining -= delta;
    let done = *remaining < 1e-6;
    if done {
        *timer = None;
    }
    done
}

/// Noticing the player: anything within a tile and a half, otherwise only what is in front.
fn notices(enemy: &Enemy, offset: Point) -> bool {
    let near = offset.x.abs() < 1.5 && offset.z.abs() < 1.5;
    near || enemy.profile.full_vision || enemy.facing.is_none_or(|facing| offset.dot(facing) >= 0.0)
}

/// Tiles sampled along a line, five to a unit, leaving out both ends.
fn tiles_between(from: Point, to: Point, distance: f64) -> impl Iterator<Item = (i32, i32)> {
    let offset = from.towards(to);
    let steps = (distance * 5.0).ceil();
    let inverse = steps.max(1.0).recip();
    let mut previous = None;
    (1..steps as i32).filter_map(move |step| {
        let tile = from.along(offset, f64::from(step) * inverse).tile();
        (previous.replace(tile) != Some(tile)).then_some(tile)
    })
}

fn nearest_ahead(position: Point, forward: Point, targets: impl Iterator<Item = (usize, Point)>) -> Option<usize> {
    let ahead = targets.filter_map(|(index, target)| {
        let distance = position.distance(target);
        let aligned = position.towards(target).dot(forward) / distance.max(1e-3) >= 0.25;
        (distance < USE_REACH && aligned).then_some((index, distance))
    });
    ahead.min_by(|left, right| left.1.total_cmp(&right.1)).map(|(index, _)| index)
}
