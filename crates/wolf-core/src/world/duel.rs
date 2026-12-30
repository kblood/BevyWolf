//! Two players on one floor, each run by their own program: what the rules need for that. Each `World` has its own player as
//! before. The other one is a place to hit and to walk around, and the doors and secret walls they work are worked here too.

use std::collections::VecDeque;

use super::*;

/// Rounds a player of a duel begins with.
const ROUNDS: i32 = 32;
const SPOTS: usize = 8;
/// The four ways to look, as the yaw of each and the step it takes: north, west, south, east.
const WAYS: [(f64, (i32, i32)); 4] = [(0.0, (0, -1)), (0.5, (-1, 0)), (1.0, (0, 1)), (1.5, (1, 0))];

/// Whether two players of a duel would be in each other.
pub(super) fn too_near(rival: Point, position: Point) -> bool {
    rival.distance_squared(position) < 4.0 * PLAYER_RADIUS * PLAYER_RADIUS
}

/// A door or secret wall a player has worked, to be told to the other program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Used {
    Door { index: u8, open: bool },
    /// Pushed that many tiles' way: east and south are positive.
    Wall { index: u8, east: i8, south: i8 },
}

impl World {
    /// Makes this floor a duel's: nobody else lives on it and its lift does not go.
    pub fn prepare_duel(&mut self) {
        self.duel = true;
        self.enemies.clear();
        // An exit would end the floor for one of the two only.
        self.items.retain(|item| !matches!(item.kind, ItemKind::Exit(_)));
        self.arm_duellist();
    }

    fn arm_duellist(&mut self) {
        self.player.keys.extend([Key::Gold, Key::Silver]);
        let rounds = ROUNDS - self.player.ammo(PRIMARY_AMMO);
        self.player.add_ammo(PRIMARY_AMMO, rounds);
    }

    /// The player begins again, and what was picked up is back.
    pub fn respawn_duellist(&mut self) {
        let score = self.player.score;
        self.player = self.fresh_player();
        self.player.score = score;
        self.arm_duellist();
        self.items.iter_mut().for_each(|item| item.collected = false);
        self.death_notified = false;
    }

    /// The other player has hit this one. Skill settings do not soften it.
    pub fn hurt_by_rival(&mut self, damage: i32) {
        if damage <= 0 || self.player.health == 0 || self.invulnerable {
            return;
        }
        self.player.health = (self.player.health - damage).max(0);
        self.events.push(Event::PlayerHurt(damage));
        self.events.push(Event::Sound { cue: Cue::Effect(Effect::Hurt), at: None });
    }

    /// Does what the other player did to a door or a secret wall.
    pub fn apply_used(&mut self, used: Used) {
        match used {
            Used::Door { index, open } => {
                let Some(door) = self.doors.get(usize::from(index)) else { return };
                if door.lock == Lock::Elevator {
                    return;
                }
                if open && door.openness < 1.0 {
                    self.open_door(usize::from(index), true);
                } else if !open && door.openness > 0.0 {
                    self.close_door(usize::from(index), true);
                }
            }
            Used::Wall { index, east, south } => {
                let index = usize::from(index);
                if self.pushwalls.get(index).is_some_and(|wall| !wall.activated) && (east == 0) != (south == 0) {
                    let wall = &mut self.pushwalls[index];
                    wall.direction = (i32::from(east.signum()), i32::from(south.signum()));
                    wall.activated = true;
                    wall.moving = true;
                }
            }
        }
    }

    /// Where to begin again: the free place farthest from `from`. A secret wall may have moved onto some of them.
    pub fn duel_respawn(&self, from: Point) -> Option<Spawn> {
        let in_a_wall_s_way = |tile: (i32, i32)| {
            self.pushwalls.iter().filter(|wall| wall.activated).any(|wall| {
                (1..=PUSHWALL_TILES as i32).any(|step| tile == (wall.origin.0 + wall.direction.0 * step, wall.origin.1 + wall.direction.1 * step))
            })
        };
        self.duel_spawns()
            .into_iter()
            .filter(|spawn| self.player_fits(spawn.position) && !in_a_wall_s_way(spawn.position.tile()))
            .max_by(|a, b| a.position.distance(from).total_cmp(&b.position.distance(from)))
    }

    /// Places to begin, the same for both programs: first the floor's own, then each as many steps as can be from those before.
    pub fn duel_spawns(&self) -> Vec<Spawn> {
        let (width, depth) = (self.map.width, self.map.depth);
        let doorway = |x: i32, z: i32| self.doors.iter().find(|door| door.tile == (x, z));
        let free = |x: i32, z: i32| {
            self.tile_index(x, z).is_some_and(|tile| {
                (!self.is_wall_tile(self.map.walls[tile]) || doorway(x, z).is_some())
                    && !self.is_pushwall_origin(x, z)
                    && doorway(x, z).is_none_or(|door| door.lock != Lock::Elevator)
                    && !self.fixtures.iter().any(|fixture| fixture.blocking && fixture.position.tile() == (x, z))
            })
        };
        let mut chosen = vec![self.spawn.position.tile()];
        while chosen.len() < SPOTS {
            // Steps from the nearest chosen place, by a flood from all of them.
            let mut steps = vec![usize::MAX; width * depth];
            let mut next: VecDeque<(i32, i32)> = chosen.iter().copied().collect();
            for &(x, z) in &chosen {
                if let Some(tile) = self.tile_index(x, z) {
                    steps[tile] = 0;
                }
            }
            let mut farthest = None;
            while let Some((x, z)) = next.pop_front() {
                let so_far = self.tile_index(x, z).map_or(0, |tile| steps[tile]);
                for (_, (east, south)) in WAYS {
                    let (x, z) = (x + east, z + south);
                    let Some(tile) = self.tile_index(x, z).filter(|tile| steps[*tile] == usize::MAX && free(x, z)) else { continue };
                    steps[tile] = so_far + 1;
                    next.push_back((x, z));
                    if doorway(x, z).is_none() && farthest.is_none_or(|(most, _)| so_far + 1 > most) {
                        farthest = Some((so_far + 1, (x, z)));
                    }
                }
            }
            let Some((_, tile)) = farthest else { break };
            chosen.push(tile);
        }
        chosen
            .into_iter()
            .map(|(x, z)| {
                let run = |way: (i32, i32)| (1..).take_while(|step| free(x + way.0 * step, z + way.1 * step) && doorway(x + way.0 * step, z + way.1 * step).is_none()).count();
                let (turn, _) = WAYS.into_iter().rev().max_by_key(|(_, way)| run(*way)).unwrap_or(WAYS[0]);
                Spawn { position: Point::tile_center((x, z)), yaw: turn * std::f64::consts::PI }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::definition::Difficulty;
    use crate::rng::Rng;

    #[test]
    fn one_who_is_too_near_the_other_can_still_walk_away() {
        let mut world = World::training(Difficulty::default(), Rng::seeded(1));
        world.prepare_duel();
        let start = world.spawn.position;
        // All four ways, as the floor may have a wall on some side.
        let ways = [(0.05, 0.0), (-0.05, 0.0), (0.0, 0.05), (0.0, -0.05)];
        let free: Vec<_> = ways.into_iter().filter(|(x, z)| world.player_fits(Point::new(start.x + x * 4.0, start.z + z * 4.0))).collect();
        assert!(!free.is_empty());
        for (x, z) in free {
            world.rival = Some(Point::new(start.x - x, start.z - z));
            let mut at = start;
            world.move_player(&mut at, x, z);
            assert_ne!(at, start, "away");
            let mut at = start;
            world.move_player(&mut at, -x, -z);
            assert_eq!(at, start, "towards");
        }
    }
}
