//! Which tiles the player can see: rays through the map, as wide as the picture. What stands elsewhere is not drawn.
use wolf_core::world::{Point, World};

/// Enough that no tile is missed between two of them within `REACH`, with the neighbours counted in.
const RAYS: usize = 72;
const REACH: usize = 64;

#[derive(Default)]
pub struct Sight {
    width: usize,
    seen: Vec<bool>,
    walls: Vec<bool>,
}

impl Sight {
    /// `solid`: the walls that never move.
    pub fn new(width: usize, solid: Vec<bool>) -> Self {
        Self { width, seen: vec![false; solid.len()], walls: solid }
    }

    /// `half`: half the width of what is seen one step ahead.
    pub fn look(&mut self, world: &World, at: Point, yaw: f64, half: f32) {
        self.seen.fill(false);
        let doors: Vec<usize> = world.doors.iter().filter(|door| door.openness == 0.0).filter_map(|door| world.tile_index(door.tile.0, door.tile.1)).collect();
        for door in &doors {
            self.walls[*door] = true;
        }
        let (ahead, side) = ((-yaw.sin() as f32, -yaw.cos() as f32), (yaw.cos() as f32, -yaw.sin() as f32));
        for ray in 0..RAYS {
            let slant = (ray as f32 / (RAYS - 1) as f32 * 2.0 - 1.0) * half;
            self.cast((at.x as f32, at.z as f32), (ahead.0 + side.0 * slant, ahead.1 + side.1 * slant));
        }
        for door in doors {
            self.walls[door] = false;
        }
    }

    /// From one edge of a tile to the next.
    fn cast(&mut self, from: (f32, f32), way: (f32, f32)) {
        let axis = |from: f32, way: f32| {
            let step = if way < 0.0 { -1isize } else { 1 };
            let each = if way.abs() < 1e-6 { f32::MAX } else { 1.0 / way.abs() };
            let edge = if way < 0.0 { from - from.floor() } else { 1.0 - (from - from.floor()) };
            (step, each, if each == f32::MAX { f32::MAX } else { edge * each })
        };
        let ((step_x, each_x, mut next_x), (step_z, each_z, mut next_z)) = (axis(from.0, way.0), axis(from.1, way.1));
        let (mut x, mut z) = (from.0 as isize, from.1 as isize);
        for _ in 0..REACH {
            if x < 0 || z < 0 || x as usize >= self.width {
                return;
            }
            let tile = z as usize * self.width + x as usize;
            let Some(seen) = self.seen.get_mut(tile) else { return };
            *seen = true;
            if self.walls[tile] {
                return;
            }
            if next_x < next_z {
                x += step_x;
                next_x += each_x;
            } else {
                z += step_z;
                next_z += each_z;
            }
        }
    }

    /// Whether any of the tiles from one corner to the other, or one beside them, was reached.
    pub fn any(&self, (x0, z0): (i32, i32), (x1, z1): (i32, i32)) -> bool {
        let last = (self.seen.len() / self.width.max(1)) as i32 - 1;
        let columns = (x0 - 1).max(0) as usize..=(x1 + 1).clamp(0, self.width as i32 - 1) as usize;
        ((z0 - 1).max(0)..=(z1 + 1).min(last)).any(|z| self.seen[z as usize * self.width..][columns.clone()].iter().any(|seen| *seen))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wolf_core::rng::Rng;

    #[test]
    fn a_closed_door_hides_the_room_behind_it() {
        let mut world = World::training(2, Rng::script(&[0.5]));
        let solid = world.map.walls.iter().map(|tile| world.is_wall_tile(*tile)).collect();
        let mut sight = Sight::new(world.map.width, solid);
        let at = Point::new(7.5, 11.5);
        sight.look(&world, at, 0.0, 0.8);
        assert!(sight.any((7, 8), (7, 8)) && !sight.any((7, 3), (7, 3)) && !sight.any((7, 14), (7, 14)));
        world.doors[0].openness = 0.5;
        sight.look(&world, at, 0.0, 0.8);
        assert!(sight.any((7, 3), (7, 3)));
    }
}
