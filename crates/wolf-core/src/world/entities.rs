//! The things a level contains, all of them plain data that can be saved.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::definition::{ActorDefinition, Frame};

const EXTRA_LIFE_SCORE: i32 = 40_000;
/// Bullets and Noah's feed share the primary ammunition pool.
pub const PRIMARY_AMMO: &str = "bullets";

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f64,
    pub z: f64,
}

/// `(n * 2^bits) as i32` from the bits of the number. Without a floating-point unit, multiplying, comparing and
/// converting are library calls that cost far more than this does, and the game makes thousands a picture.
pub(crate) fn scaled(n: f64, bits: i32) -> i32 {
    let raw = n.to_bits();
    let (high, low) = ((raw >> 32) as u32, raw as u32);
    let exponent = (high >> 20 & 0x7ff) as i32 - 1023 + bits;
    if exponent < 0 {
        return 0;
    }
    if exponent >= 31 {
        return (n * f64::from(1u32 << bits)) as i32;
    }
    let whole = ((0x8000_0000 | high << 11 | low >> 21) >> (31 - exponent)) as i32;
    if high >> 31 == 0 { whole } else { -whole }
}

/// Whether two coordinates are certainly `radius` or more from each other. `false` means only that the exact
/// test has to decide.
pub(crate) fn apart(a: f64, b: f64, radius: f64) -> bool {
    scaled(a, 16).saturating_sub(scaled(b, 16)).unsigned_abs() > scaled(radius, 16) as u32 + 2
}

impl Point {
    pub const fn new(x: f64, z: f64) -> Self {
        Self { x, z }
    }

    pub fn tile_center((x, z): (i32, i32)) -> Self {
        Self::new(f64::from(x) + 0.5, f64::from(z) + 0.5)
    }

    pub fn tile(self) -> (i32, i32) {
        // Map coordinates normally are positive, where truncation is enough.
        let floor = |value: f64| if value.is_sign_negative() { value.floor() as i32 } else { scaled(value, 0) };
        (floor(self.x), floor(self.z))
    }

    pub fn distance(self, other: Point) -> f64 {
        (self.x - other.x).hypot(self.z - other.z)
    }

    pub(crate) fn distance_squared(self, other: Point) -> f64 {
        let difference = self.towards(other);
        difference.dot(difference)
    }

    /// Reject points outside the bounding square before doing two soft-float multiplies.
    pub(crate) fn within(self, other: Point, radius: f64, radius_squared: f64) -> bool {
        if apart(self.x, other.x, radius) || apart(self.z, other.z, radius) {
            return false;
        }
        let x = other.x - self.x;
        if x.abs() >= radius {
            return false;
        }
        let z = other.z - self.z;
        z.abs() < radius && x * x + z * z < radius_squared
    }

    /// The offset from here to `other`.
    pub fn towards(self, other: Point) -> Point {
        Point::new(other.x - self.x, other.z - self.z)
    }

    pub fn dot(self, other: Point) -> f64 {
        self.x * other.x + self.z * other.z
    }

    pub fn normalized(self) -> Option<Point> {
        let length = self.x.hypot(self.z);
        (length > 1e-3).then(|| Point::new(self.x / length, self.z / length))
    }

    pub fn along(self, direction: Point, distance: f64) -> Point {
        Point::new(self.x + direction.x * distance, self.z + direction.z * distance)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spawn {
    pub position: Point,
    pub yaw: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EnemyKind {
    Guard,
    Officer,
    Mutant,
    Dog,
    Ss,
    Boss,
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Enemy {
    pub id: u32,
    pub kind: EnemyKind,
    /// Lower-case definition name; empty in games without a definition.
    pub actor: String,
    pub position: Point,
    pub health: i32,
    pub alive: bool,
    /// Standing sprite.
    pub page: Option<usize>,
    pub facing: Option<Point>,
    pub movement_speed: f64,
    pub alerted: bool,
    pub reaction_delay: f64,
    pub patrolling: bool,
    pub patrol_speed: Option<f64>,
    pub moving: bool,
    /// Tics spent walking, for the walk cycle.
    pub walk_tics: f64,
    pub attack_cooldown: f64,
    /// Seconds left of the current attack animation, and tics since it began.
    pub attack_time: f64,
    pub attack_tics: f64,
    pub pain_time: f64,
    /// Which of the authored pain poses is showing.
    pub pain_pose: usize,
    pub death_tics: f64,
    pub morph_delay: Option<f64>,
    pub victory_delay: Option<f64>,
    pub touch_remainder: f64,
    /// Noah's "sleeping Z" phase, 0 to 256.
    pub snooze: f64,
    /// Rules for this actor, looked up again after loading.
    #[serde(skip)]
    pub profile: Arc<ActorDefinition>,
}

/// A sprite to show, possibly the first of eight rotations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sprite {
    pub page: usize,
    pub rotates: bool,
}

impl Enemy {
    pub fn new(id: u32, kind: EnemyKind, actor: &str, position: Point, profile: Arc<ActorDefinition>) -> Self {
        Self {
            id,
            kind,
            actor: actor.to_owned(),
            position,
            health: 25,
            alive: true,
            page: profile.sprite_page,
            facing: None,
            movement_speed: profile.movement_speed.unwrap_or(if kind == EnemyKind::Dog { 1.05 } else { 0.55 }),
            alerted: false,
            reaction_delay: 0.0,
            patrolling: false,
            patrol_speed: None,
            moving: false,
            walk_tics: 0.0,
            attack_cooldown: 0.0,
            attack_time: 0.0,
            attack_tics: 0.0,
            pain_time: 0.0,
            pain_pose: 0,
            death_tics: 0.0,
            morph_delay: None,
            victory_delay: None,
            touch_remainder: 0.0,
            snooze: 0.0,
            profile,
        }
    }

    /// What the original sprites show for the actor right now.
    pub fn sprite(&self) -> Option<Sprite> {
        let flat = |page| Sprite { page, rotates: false };
        if !self.alive {
            return frame_at(&self.profile.death_frames, self.death_tics).map(flat);
        }
        if self.pain_time > 0.0
            && let Some(frame) = self.profile.pain_frames.get(self.pain_pose)
        {
            return Some(flat(frame.page));
        }
        if self.attack_time > 0.0
            && let Some(page) = frame_at(&self.profile.attack_frames, self.attack_tics)
        {
            return Some(flat(page));
        }
        let step = self.moving.then(|| {
            let cycle: u32 = self.profile.walk_frames.iter().map(|frame| frame.tics).sum();
            (cycle > 0).then(|| self.walk_tics % f64::from(cycle))
        }).flatten();
        let page = step.and_then(|tics| frame_at(&self.profile.walk_frames, tics)).or(self.page)?;
        Some(Sprite { page, rotates: self.profile.rotates })
    }

    /// Range in tiles and seconds between attacks.
    pub fn reach(&self) -> (f64, f64) {
        match self.kind {
            EnemyKind::Dog => (1.1, 1.0),
            EnemyKind::Boss => (6.0, 0.8),
            _ => (5.0, 1.1),
        }
    }

    pub fn attack_sound(&self) -> Option<&'static str> {
        Some(match (self.kind, self.actor.as_str()) {
            (_, "schabbs" | "angel") => return None,
            (_, "giftmacher" | "fatface") => "MISSILEFIRESND",
            (_, "fakehitler") => "FLAMETHROWERSND",
            (EnemyKind::Guard | EnemyKind::Officer | EnemyKind::Mutant, _) => "NAZIFIRESND",
            (EnemyKind::Ss, _) => "SSFIRESND",
            (EnemyKind::Dog, _) => "DOGATTACKSND",
            (EnemyKind::Boss, _) => "BOSSFIRESND",
            (EnemyKind::Other, _) => return None,
        })
    }

    pub fn death_sound(&self) -> Option<&'static str> {
        Some(match (self.kind, self.actor.as_str()) {
            (_, "hans") => "MUTTISND",
            (_, "gretel") => "MEINSND",
            (_, "schabbs") => "MEINGOTTSND",
            (_, "giftmacher") => "DONNERSND",
            (_, "fatface") => "ROSESND",
            (_, "fakehitler") => "HITLERHASND",
            (_, "mechahitler") => "SCHEISTSND",
            (_, "hitler") => "EVASND",
            (EnemyKind::Guard, _) => ["DEATHSCREAM1SND", "DEATHSCREAM2SND", "DEATHSCREAM4SND", "DEATHSCREAM5SND", "DEATHSCREAM8SND"][self.id as usize % 5],
            (EnemyKind::Officer, _) => "NEINSOVASSND",
            (EnemyKind::Mutant, _) => "AHHHGSND",
            (EnemyKind::Ss, _) => "LEBENSND",
            (EnemyKind::Dog, _) => "DOGDEATHSND",
            _ => return None,
        })
    }

    pub fn score(&self) -> i32 {
        match (self.kind, self.actor.as_str()) {
            (_, "white ram") => 100,
            (_, "goat") => 200,
            (_, "ostrich") => 400,
            (_, "ox") => 700,
            (_, "antelope") => 500,
            (_, "fakehitler") => 2000,
            (EnemyKind::Officer, _) => 400,
            (EnemyKind::Mutant, _) => 700,
            (EnemyKind::Dog, _) => 200,
            (EnemyKind::Ss, _) => 500,
            (EnemyKind::Boss, _) => 5000,
            (EnemyKind::Guard | EnemyKind::Other, _) => 100,
        }
    }
}

/// The page shown `tics` into an authored chain. A frame of zero tics holds forever.
pub fn frame_at(frames: &[Frame], tics: f64) -> Option<usize> {
    let mut remaining = tics;
    for frame in frames {
        if frame.tics == 0 || remaining < f64::from(frame.tics) {
            return Some(frame.page);
        }
        remaining -= f64::from(frame.tics);
    }
    frames.last().map(|frame| frame.page)
}

/// Noah's Ark cycles defeated animals through a hidden phase and three "sleeping Z" frames.
pub fn snooze_page(snooze: f64, pages: [usize; 3]) -> Option<usize> {
    let phase = (snooze / 64.0) as usize;
    phase.checked_sub(1).and_then(|frame| pages.get(frame).copied())
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fixture {
    pub position: Point,
    pub page: usize,
    pub blocking: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Key {
    Gold,
    Silver,
}

impl Key {
    pub fn name(self) -> &'static str {
        match self {
            Key::Gold => "gold",
            Key::Silver => "silver",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ItemKind {
    Key(Key),
    /// Left alone unless health is below `below`.
    Health {
        amount: i32,
        below: i32,
    },
    /// An extra life, which also restores health and adds ammunition.
    Life {
        health: i32,
        ammo: i32,
    },
    Ammo {
        pool: String,
        amount: i32,
    },
    /// Noah's feed bag, which also raises the carrying capacity.
    FeedBag,
    Weapon(u8),
    Treasure(i32),
    Fruit,
    Automap,
    Quiz,
    Exit(Option<usize>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub position: Point,
    pub page: Option<usize>,
    pub kind: ItemKind,
    pub label: String,
    pub counts_as_treasure: bool,
    pub sound: Option<String>,
    pub collected: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Lock {
    None,
    Key(Key),
    /// The level exit in games whose definition has no elevator switch.
    Elevator,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DoorMotion {
    Resting,
    Opening,
    Closing,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Door {
    pub tile: (i32, i32),
    /// The door blocks east-west travel.
    pub vertical: bool,
    pub page: usize,
    pub lock: Lock,
    /// 0 closed, 1 open.
    pub openness: f64,
    pub motion: DoorMotion,
    pub open_time: f64,
    pub open_sound: Option<String>,
    pub close_sound: Option<String>,
    pub locked_sound: Option<String>,
}

impl Door {
    pub fn center(&self) -> Point {
        Point::tile_center(self.tile)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pushwall {
    pub position: Point,
    pub origin: (i32, i32),
    pub page: usize,
    pub moving: bool,
    pub activated: bool,
    pub direction: (i32, i32),
    pub push_sound: Option<String>,
    pub blocked_sound: Option<String>,
    /// Tics between repeats of the sound while moving; `None` plays it once.
    pub sound_repeat_tics: Option<u32>,
    pub sound_tics: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Owner {
    Player,
    Enemy,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Projectile {
    pub id: u32,
    pub name: String,
    pub position: Point,
    pub direction: Point,
    pub owner: Owner,
    pub speed: f64,
    pub min_damage: i32,
    pub max_damage: i32,
    pub collision_radius: f64,
    pub page: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuizPrompt {
    pub text: String,
    /// The Bible reference, given only on the two easiest settings.
    pub reference: Option<String>,
    pub answers: Vec<String>,
    pub correct: usize,
}

/// Generic cues for when the definition names no sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Effect {
    Shot,
    Open,
    Locked,
    Pickup,
    Hurt,
    Kill,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cue {
    Effect(Effect),
    Named(String),
}

impl Cue {
    pub fn new(name: Option<&str>, otherwise: Effect) -> Self {
        name.map_or(Cue::Effect(otherwise), |name| Cue::Named(name.to_owned()))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Message(String),
    /// `at` is `None` for sounds the player makes.
    Sound {
        cue: Cue,
        at: Option<Point>,
    },
    PlayerHurt(i32),
    PlayerPickedUp,
    PlayerDied,
    /// A shot or blow of a duel reached the other player.
    RivalHit(i32),
    /// The player worked a door or a secret wall.
    Used(super::Used),
    LevelComplete(Option<usize>),
    Quiz,
}

/// Everything the player carries between floors.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Player {
    pub health: i32,
    pub lives: i32,
    pub score: i32,
    pub next_extra_life: i32,
    pub fruit: u32,
    pub ammo: BTreeMap<String, i32>,
    pub ammo_maximum: BTreeMap<String, i32>,
    pub weapons: BTreeSet<u8>,
    pub weapon: u8,
    pub keys: BTreeSet<Key>,
    pub quiz_index: usize,
}

impl Player {
    pub fn new(ammo: i32) -> Self {
        Self {
            health: 100,
            lives: 3,
            score: 0,
            next_extra_life: EXTRA_LIFE_SCORE,
            fruit: 0,
            ammo: BTreeMap::from([(PRIMARY_AMMO.to_owned(), ammo)]),
            ammo_maximum: BTreeMap::new(),
            weapons: BTreeSet::from([0, 1]),
            weapon: 1,
            keys: BTreeSet::new(),
            quiz_index: 0,
        }
    }

    pub fn ammo(&self, pool: &str) -> i32 {
        self.ammo.get(pool_name(pool)).copied().unwrap_or(0)
    }

    pub fn ammo_maximum(&self, pool: &str) -> i32 {
        self.ammo_maximum.get(pool_name(pool)).copied().unwrap_or(99)
    }

    pub fn is_full(&self, pool: &str) -> bool {
        self.ammo(pool) >= self.ammo_maximum(pool)
    }

    pub fn add_ammo(&mut self, pool: &str, amount: i32) {
        let ammo = (self.ammo(pool) + amount).clamp(0, self.ammo_maximum(pool));
        self.ammo.insert(pool_name(pool).to_owned(), ammo);
    }

    pub fn heal(&mut self, amount: i32) {
        self.health = (self.health + amount).min(100);
    }

    /// Returns true when the score earned an extra life.
    pub fn add_score(&mut self, amount: i32) -> bool {
        let lives = self.lives;
        self.score += amount;
        while self.score >= self.next_extra_life {
            self.lives += 1;
            self.next_extra_life += EXTRA_LIFE_SCORE;
        }
        self.lives > lives
    }
}

fn pool_name(pool: &str) -> &str {
    if matches!(pool, "" | "feed") { PRIMARY_AMMO } else { pool }
}

/// A saved game. `level` is absent when only the player moves on to a fresh floor.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub player: Player,
    pub level: Option<LevelState>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LevelState {
    pub enemies: Vec<Enemy>,
    pub items: Vec<Item>,
    pub doors: Vec<Door>,
    pub pushwalls: Vec<Pushwall>,
    pub projectiles: Vec<Projectile>,
    pub explored: Vec<bool>,
    pub quiz: Option<QuizPrompt>,
    pub seconds: f64,
}

/// Completion counters shown between floors.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LevelStats {
    pub kills: usize,
    pub total_kills: usize,
    pub secrets: usize,
    pub total_secrets: usize,
    pub treasure: usize,
    pub total_treasure: usize,
}
