//! FROZEN CONTRACT. Agents may read this file but must not edit it.
//! If a shared type is missing, write the need in your report to the lead; do not add it here.
use bevy::prelude::*;

/// One Wolf tile is 1.0 world unit. The player is a circle of this radius.
pub const TILE: f32 = 1.0;
pub const PLAYER_RADIUS: f32 = 0.25;

/// Top-level game state.
#[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AppState {
    #[default]
    Loading,
    Menu,
    Playing,
    Dead,
    LevelDone,
}

/// The current level, copied from the Wolf map planes. Index = y * width + x.
/// `walls`: wall/door/pushwall tile code (0 = open). `objects`: item/actor code (0 = none).
#[derive(Resource, Default, Clone)]
pub struct Level {
    pub name: String,
    pub width: usize,
    pub height: usize,
    pub walls: Vec<u16>,
    pub objects: Vec<u16>,
}

impl Level {
    pub fn index(&self, x: usize, y: usize) -> usize {
        y * self.width + x
    }
    pub fn wall(&self, x: i32, y: i32) -> u16 {
        if x < 0 || y < 0 || x as usize >= self.width || y as usize >= self.height {
            return 1;
        }
        self.walls[self.index(x as usize, y as usize)]
    }
}

/// Image handles loaded from the game's VSWAP data.
#[derive(Resource, Default)]
pub struct Textures {
    pub walls: Vec<Handle<Image>>,
    pub sprites: Vec<Handle<Image>>,
    pub hud: Vec<Handle<Image>>,
}

/// The player's state. Exactly one entity has this component while playing.
#[derive(Component, Clone, Debug)]
pub struct PlayerState {
    pub health: i32,
    pub armour: i32,
    pub ammo: i32,
    pub keys: u8,
    pub lives: i32,
    pub score: u32,
    pub floor: u32,
}

impl Default for PlayerState {
    fn default() -> Self {
        Self { health: 100, armour: 0, ammo: 8, keys: 0, lives: 3, score: 0, floor: 1 }
    }
}

/// A live enemy or other actor. `code` is the Wolf object code from the map.
#[derive(Component, Clone, Debug)]
pub struct Actor {
    pub code: u16,
    pub hp: i32,
}

/// Events, sent with `EventWriter`/`MessageWriter` as your module needs.
#[derive(Event, Debug, Clone, Copy)]
pub struct DamagePlayer {
    pub amount: i32,
}

#[derive(Event, Debug, Clone, Copy)]
pub struct PickupItem {
    pub code: u16,
}

#[derive(Event, Debug, Clone, Copy)]
pub struct LevelFinished {
    pub next: usize,
}
