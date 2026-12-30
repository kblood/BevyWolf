//! A paletted, column-based view of a Wolf map. The simulation owns movement and collision.
use crate::builtin::ROCKET;
use crate::vswap::VSwap;
use crate::world::{Point, World, scaled};

pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 200;
pub const VIEW_HEIGHT: usize = 160;
const JAMB: usize = 100;
const SHIFT: u32 = 12;
const UNIT: i32 = 1 << SHIFT;
const HALF: i32 = UNIT / 2;
const MASK: i32 = UNIT - 1;

/// Whether texture U runs against the increasing world coordinate on a wall's face. A door's picture is not turned
/// this way. A player on the east faces west with north to their right. A player on the
/// north faces south with west to their right.
pub const fn texture_reversed(vertical: bool, viewer_positive: bool) -> bool {
    vertical == viewer_positive
}
const NEAR: i32 = UNIT / 16;

// A 1024-step circle, with one stored quadrant. The rotation constants are
// sin(2*pi/1024) and cos(2*pi/1024) in Q30.
const SINES: [i32; 257] = {
    let mut table = [0; 257];
    let (mut sin, mut cos) = (0i64, 1i64 << 30);
    let mut i = 0;
    while i <= 256 {
        table[i] = ((sin + (1 << 17)) >> 18) as i32;
        (sin, cos) = (
            (sin * 1_073_721_611 + cos * 6_588_356 + (1 << 29)) >> 30,
            (cos * 1_073_721_611 - sin * 6_588_356 + (1 << 29)) >> 30,
        );
        i += 1;
    }
    table
};

fn sine(angle: usize) -> i32 {
    let offset = angle & 255;
    match angle >> 8 & 3 {
        0 => SINES[offset],
        1 => SINES[256 - offset],
        2 => -SINES[offset],
        _ => -SINES[256 - offset],
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
struct Fixed {
    x: i32,
    z: i32,
}

impl Fixed {
    fn from(point: Point) -> Self {
        Self {
            x: fixed(point.x),
            z: fixed(point.z),
        }
    }

    fn dot(self, other: Self) -> i32 {
        (self.x * other.x + self.z * other.z) >> SHIFT
    }
}

fn fixed(n: f64) -> i32 {
    scaled(n, SHIFT as i32)
}

fn forward(yaw: f64) -> Fixed {
    let angle = ((yaw * (1024.0 / std::f64::consts::TAU)).round() as i32 & 1023) as usize;
    Fixed {
        x: -sine(angle),
        z: -sine(angle + 256),
    }
}

/// Directions on the rendering angle table, also usable on slower hosts for movement.
pub fn heading(yaw: f64) -> Point {
    let way = forward(yaw);
    Point::new(f64::from(way.x) / f64::from(UNIT), f64::from(way.z) / f64::from(UNIT))
}

#[derive(Debug, Clone, Copy)]
pub struct Viewport {
    pub left: usize,
    pub top: usize,
    pub width: usize,
    pub height: usize,
    across: usize,
    down: usize,
}

impl Viewport {
    /// A centered view above the bar, in 16-dot increments. Coarse pixels
    /// affect the scene and weapon only.
    pub fn new(width: usize, coarse: (usize, usize)) -> Self {
        let width = width.clamp(160, WIDTH) / 16 * 16;
        let height = width / 2;
        Self {
            left: (WIDTH - width) / 2,
            top: (VIEW_HEIGHT - height) / 2,
            width,
            height,
            across: coarse.0.clamp(1, 2),
            down: coarse.1.clamp(1, 2),
        }
    }
}

#[derive(Clone, Copy)]
enum Cell {
    Outside,
    Empty,
    Wall(usize),
    Door(usize),
}

/// A padded border terminates each ray, even on maps whose edges have holes.
struct Map {
    stride: usize,
    height: usize,
    cells: Vec<Cell>,
    seen: Vec<bool>,
    doors: Vec<Door>,
    moving: Vec<bool>,
    marked: Vec<usize>,
    boxes: Vec<Block>,
    ceiling: u8,
    floor: u8,
}

#[derive(Clone, Copy)]
struct Door {
    vertical: bool,
    page: usize,
    open: i32,
}

struct Block {
    lo: Fixed,
    hi: Fixed,
    page: usize,
}

impl Map {
    fn new(world: &World) -> Self {
        let (stride, height) = (world.map.width + 2, world.map.depth + 2);
        let len = stride * height;
        let colors = world.definition.as_ref().and_then(|rules| rules.maps.get(&world.map.number));
        let mut map = Self {
            stride,
            height,
            cells: vec![Cell::Outside; len],
            seen: vec![false; len],
            doors: Vec::with_capacity(world.doors.len()),
            moving: vec![false; len],
            marked: Vec::with_capacity(world.pushwalls.len() * 2),
            boxes: Vec::with_capacity(world.pushwalls.len()),
            ceiling: colors.and_then(|m| m.ceiling).unwrap_or(29),
            floor: colors.and_then(|m| m.floor).unwrap_or(25),
        };
        for (z, row) in world.map.walls.chunks_exact(world.map.width).enumerate() {
            let start = (z + 1) * stride + 1;
            for (x, &tile) in row.iter().enumerate() {
                map.cells[start + x] = if world.is_wall_tile(tile) {
                    Cell::Wall((usize::from(tile) - 1) * 2)
                } else {
                    Cell::Empty
                };
            }
        }
        for wall in &world.pushwalls {
            if let Some(index) = map.index(wall.origin.0, wall.origin.1) {
                map.cells[index] = Cell::Empty;
            }
        }
        for (i, door) in world.doors.iter().enumerate() {
            if let Some(index) = map.index(door.tile.0, door.tile.1) {
                map.cells[index] = Cell::Door(i);
            }
        }
        map
    }

    fn index(&self, x: i32, z: i32) -> Option<usize> {
        let (x, z) = (x.wrapping_add(1) as usize, z.wrapping_add(1) as usize);
        (x > 0 && x < self.stride - 1 && z > 0 && z < self.height - 1).then(|| z * self.stride + x)
    }

    fn update(&mut self, world: &World) {
        self.seen.fill(false);
        self.doors.clear();
        self.doors.extend(world.doors.iter().map(|door| Door {
            vertical: door.vertical,
            page: door.page + usize::from(door.vertical),
            open: fixed(door.openness),
        }));
        for index in self.marked.drain(..) {
            self.moving[index] = false;
        }
        self.boxes.clear();
        for wall in &world.pushwalls {
            let at = Fixed::from(wall.position);
            let lo = Fixed {
                x: at.x - HALF,
                z: at.z - HALF,
            };
            let hi = Fixed {
                x: at.x + HALF,
                z: at.z + HALF,
            };
            self.boxes.push(Block { lo, hi, page: wall.page });
            for z in lo.z >> SHIFT..=(hi.z - 1) >> SHIFT {
                for x in lo.x >> SHIFT..=(hi.x - 1) >> SHIFT {
                    if let Some(i) = self.index(x, z) {
                        self.moving[i] = true;
                        self.marked.push(i);
                    }
                }
            }
        }
    }

    /// Whether the doors and moving walls stand as at the last `update`.
    fn matches(&self, world: &World) -> bool {
        self.doors.len() == world.doors.len()
            && self.doors.iter().zip(&world.doors).all(|(door, now)| door.open == fixed(now.openness))
            && self.boxes.len() == world.pushwalls.len()
            && self.boxes.iter().zip(&world.pushwalls).all(|(block, now)| {
                let at = Fixed::from(now.position);
                (block.lo.x, block.lo.z) == (at.x - HALF, at.z - HALF)
            })
    }

    fn visible(&self, at: Fixed) -> bool {
        let Some(tile) = self.index(at.x >> SHIFT, at.z >> SHIFT) else { return false };
        // A sprite can protrude half a tile around a wall. Check its adjoining
        // tiles as well; the per-column depth test handles actual occlusion.
        let row = self.stride;
        let near = |i: usize| self.seen[i - 1] || self.seen[i] || self.seen[i + 1];
        near(tile) || near(tile - row) || near(tile + row)
    }
}

#[derive(Clone, Copy, Debug)]
struct Hit {
    depth: i32,
    page: usize,
    u: i32,
}

/// The side of a wall a ray ended on, when nothing on its way could stop one of its neighbours short of it.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Face {
    cell: usize,
    side: bool,
    plane: i32,
    page: usize,
}

#[derive(Clone, Copy)]
struct Ray {
    at: Fixed,
    way: Fixed,
}

impl Ray {
    fn depth(self, x_side: bool, plane: i32) -> i32 {
        let (at, way) = if x_side { (self.at.x, self.way.x) } else { (self.at.z, self.way.z) };
        ((plane - at) << SHIFT) / way
    }

    fn across(self, x_side: bool, depth: i32) -> i32 {
        let (at, way) = if x_side { (self.at.z, self.way.z) } else { (self.at.x, self.way.x) };
        at + (way * depth >> SHIFT)
    }

    fn wall(self, x_side: bool, depth: i32, page: usize, u: i32) -> Hit {
        let axis = if x_side { self.way.x } else { self.way.z };
        Hit {
            depth,
            page: page + usize::from(x_side),
            u: if texture_reversed(x_side, axis < 0) { MASK - u } else { u },
        }
    }

    fn door(self, door: Door, x: i32, z: i32, enter: i32, leave: i32) -> Option<Hit> {
        let (way, plane, across) = if door.vertical { (self.way.x, x, z) } else { (self.way.z, z, x) };
        if way == 0 || door.open >= UNIT {
            return None;
        }
        let depth = self.depth(door.vertical, (plane << SHIFT) + HALF);
        if depth < enter || depth > leave {
            return None;
        }
        let u = self.across(door.vertical, depth) - (across << SHIFT) - door.open;
        (u >= 0 && u < UNIT - door.open).then(|| Hit {
            depth,
            page: door.page,
            // Unlike a wall, a door is not turned to face the viewer: its picture starts at the west or north end from
            // both sides (as in WolfSharp), so it is seen mirrored from the north and the east.
            u,
        })
    }

    fn block(self, block: &Block, enter: i32, leave: i32) -> Option<Hit> {
        // Test the two incoming faces. Restrict results to this DDA cell
        // before calculating their texture coordinate.
        let face = |vertical, axis, low, high, other| {
            if axis == 0 {
                return None;
            }
            let depth = self.depth(vertical, if axis > 0 { low } else { high });
            if depth < enter.saturating_sub(1) || depth > leave {
                return None;
            }
            let u = self.across(vertical, depth) - other;
            (0..UNIT).contains(&u).then(|| self.wall(vertical, depth, block.page, u))
        };
        face(true, self.way.x, block.lo.x, block.hi.x, block.lo.z).or_else(|| face(false, self.way.z, block.lo.z, block.hi.z, block.lo.x))
    }

    /// Where the ray meets a face that a neighbouring ray ended on. The same sums as in `trace`, without walking there.
    fn meet(self, face: Face) -> Hit {
        let depth = self.depth(face.side, face.plane);
        let u = self.across(face.side, depth) & MASK;
        self.wall(face.side, depth, face.page, u)
    }

    #[cfg(test)]
    fn cast(self, map: &mut Map) -> Option<Hit> {
        self.trace(map).map(|(hit, _)| hit)
    }

    fn trace(self, map: &mut Map) -> Option<(Hit, Option<Face>)> {
        let (mut x, mut z) = (self.at.x >> SHIFT, self.at.z >> SHIFT);
        let mut cell = map.index(x, z)?;
        // Set once the way has led past a door or a moving wall.
        let mut special = false;
        let (ax, az) = (self.way.x.abs(), self.way.z.abs());
        let (sx, sz) = (self.way.x.signum(), self.way.z.signum());
        let (ox, oz) = (i32::from(sx > 0), i32::from(sz > 0));
        let (mut edge_x, mut edge_z) = ((x + ox) << SHIFT, (z + oz) << SHIFT);
        // Compare distance to the two grid lines by cross multiplication.
        // Division is needed only for a hit or when entering a special cell.
        let mut bias = if sx == 0 {
            1
        } else if sz == 0 {
            -1
        } else {
            (edge_x - self.at.x).abs() * az - (edge_z - self.at.z).abs() * ax
        };
        let (inc_x, inc_z) = (az << SHIFT, ax << SHIFT);
        let row = sz as isize * map.stride as isize;
        let (mut entry_side, mut entry_plane) = (false, 0);
        let mut previous = Cell::Outside;
        loop {
            let shape = map.cells[cell];
            let cross_x = bias < 0;
            let exit_plane = if cross_x { edge_x } else { edge_z };
            match shape {
                Cell::Outside => return None,
                Cell::Wall(_) if matches!(previous, Cell::Outside) => return None,
                Cell::Wall(page) => {
                    let depth = self.depth(entry_side, entry_plane);
                    let u = self.across(entry_side, depth) & MASK;
                    let page = match previous {
                        Cell::Door(door) if map.doors[door].vertical != entry_side => JAMB,
                        _ => page,
                    };
                    let face = Face { cell, side: entry_side, plane: entry_plane, page };
                    return Some((self.wall(entry_side, depth, page, u), (!special).then_some(face)));
                }
                _ => {}
            }
            if matches!(shape, Cell::Door(_)) || map.moving[cell] {
                special = true;
                let enter = if matches!(previous, Cell::Outside) {
                    0
                } else {
                    self.depth(entry_side, entry_plane)
                };
                let leave = self.depth(cross_x, exit_plane);
                let door = match shape {
                    Cell::Door(door) => self.door(map.doors[door], x, z, enter, leave),
                    _ => None,
                };
                if map.moving[cell] {
                    let wall = map.boxes.iter().filter_map(|block| self.block(block, enter, leave));
                    if let Some(hit) = wall.chain(door).min_by_key(|hit| hit.depth) {
                        return Some((hit, None));
                    }
                } else if let Some(hit) = door {
                    return Some((hit, None));
                }
            }
            map.seen[cell] = true;
            previous = shape;
            (entry_side, entry_plane) = (cross_x, exit_plane);
            if cross_x {
                cell = (cell as isize + sx as isize) as usize;
                x += sx;
                bias += inc_x;
                edge_x += sx << SHIFT;
            } else {
                cell = (cell as isize + row) as usize;
                z += sz;
                bias -= inc_z;
                edge_z += sz << SHIFT;
            }
        }
    }
}

#[derive(Clone, Copy)]
struct WallColumn {
    depth: i32,
    height: i32,
}

impl WallColumn {
    const OPEN: Self = Self { depth: i32::MAX, height: 0 };
}

#[derive(Default)]
struct Sprite {
    size: usize,
    columns: Vec<Vec<Run>>,
    pixels: Vec<u8>,
}

struct Run {
    top: usize,
    start: usize,
    end: usize,
}

impl Sprite {
    fn load(vswap: &VSwap, page: usize) -> Self {
        let mut sprite = Self::default();
        let size = vswap.sprite_runs(page, |x, top, indices| {
            if x >= sprite.columns.len() {
                sprite.columns.resize_with(x + 1, Vec::new);
            }
            let start = sprite.pixels.len();
            sprite.pixels.extend_from_slice(indices);
            sprite.columns[x].push(Run {
                top,
                start,
                end: sprite.pixels.len(),
            });
        });
        if let Ok(size) = size {
            sprite.size = size;
            sprite
        } else {
            Self::default()
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Projected {
    page: usize,
    depth: i32,
    left: i32,
    top: i32,
    width: i32,
    height: i32,
}

/// Frame-to-frame rendering storage. Construct a new renderer when the floor changes.
pub struct Renderer {
    map: Map,
    viewport: Viewport,
    rays: Vec<i32>,
    walls: Vec<WallColumn>,
    /// What each ray met, kept until the viewer, a door or a moving wall changes.
    hits: Vec<Option<Hit>>,
    cast_from: Option<(Fixed, Fixed)>,
    /// What the last picture held besides the walls, to tell whether the next would be the same.
    drawn: Vec<Projected>,
    drawn_weapon: Option<usize>,
    drawn_dead: bool,
    actors: Vec<Projected>,
    sprites: Vec<Option<Sprite>>,
}

impl Renderer {
    pub fn new(world: &World, viewport: Viewport, vswap: &VSwap) -> Self {
        let count = viewport.width / viewport.across;
        let rays = (0..count as i32).map(|x| (2 * x + 1 - count as i32) * (3 * UNIT / 4) / count as i32).collect();
        Self {
            map: Map::new(world),
            viewport,
            rays,
            walls: vec![WallColumn::OPEN; count],
            hits: vec![None; count],
            cast_from: None,
            drawn: Vec::new(),
            drawn_weapon: None,
            drawn_dead: false,
            actors: Vec::new(),
            sprites: (vswap.sprite_page..vswap.sound_page).map(|_| None).collect(),
        }
    }

    /// Updates the viewport in a row-major 320×200 indexed frame. The caller
    /// owns the border, status bar, menus and palette.
    pub fn draw(&mut self, world: &World, vswap: &VSwap, at: Point, yaw: f64, weapon: Option<usize>, dead: bool, frame: &mut [u8]) {
        self.update(world, vswap, at, yaw, weapon, dead, false, frame);
    }

    /// As `draw`, for a caller whose frame still holds what the last call left in the view: when the picture would
    /// be the same, the frame is left alone and the answer is `false`.
    pub fn draw_if_changed(&mut self, world: &World, vswap: &VSwap, at: Point, yaw: f64, weapon: Option<usize>, dead: bool, frame: &mut [u8]) -> bool {
        self.update(world, vswap, at, yaw, weapon, dead, true, frame)
    }

    fn update(&mut self, world: &World, vswap: &VSwap, at: Point, yaw: f64, weapon: Option<usize>, dead: bool, keep: bool, frame: &mut [u8]) -> bool {
        assert_eq!(frame.len(), WIDTH * HEIGHT);
        match (self.viewport.across, self.viewport.down) {
            (1, 1) => self.scene::<1, 1>(world, vswap, at, yaw, weapon, dead, keep, frame),
            (2, 1) => self.scene::<2, 1>(world, vswap, at, yaw, weapon, dead, keep, frame),
            (1, 2) => self.scene::<1, 2>(world, vswap, at, yaw, weapon, dead, keep, frame),
            _ => self.scene::<2, 2>(world, vswap, at, yaw, weapon, dead, keep, frame),
        }
    }

    fn ray(&self, at: Fixed, ahead: Fixed, col: usize) -> Ray {
        let slant = self.rays[col];
        let right = Fixed { x: -ahead.z, z: ahead.x };
        Ray { at, way: Fixed { x: ahead.x + (right.x * slant >> SHIFT), z: ahead.z + (right.z * slant >> SHIFT) } }
    }

    /// Fills `hits`. Every other ray is walked, and one between two that ended on the same side of the same wall
    /// only has to be met with that side; doors and moving walls are walked by every ray.
    fn cast(&mut self, at: Fixed, ahead: Fixed) {
        let count = self.rays.len();
        let mut left = self.ray(at, ahead, 0).trace(&mut self.map);
        self.hits[0] = left.map(|(hit, _)| hit);
        for col in (1..count).step_by(2) {
            if col + 1 == count {
                self.hits[col] = self.ray(at, ahead, col).trace(&mut self.map).map(|(hit, _)| hit);
                break;
            }
            let right = self.ray(at, ahead, col + 1).trace(&mut self.map);
            self.hits[col] = match (left.and_then(|(_, face)| face), right.and_then(|(_, face)| face)) {
                (Some(a), Some(b)) if a == b => Some(self.ray(at, ahead, col).meet(a)),
                _ => self.ray(at, ahead, col).trace(&mut self.map).map(|(hit, _)| hit),
            };
            self.hits[col + 1] = right.map(|(hit, _)| hit);
            left = right;
        }
    }

    fn scene<const X: usize, const Y: usize>(
        &mut self,
        world: &World,
        vswap: &VSwap,
        at: Point,
        yaw: f64,
        weapon: Option<usize>,
        dead: bool,
        keep: bool,
        frame: &mut [u8],
    ) -> bool {
        let at = Fixed::from(at);
        let ahead = forward(yaw);
        let recast = self.cast_from != Some((at, ahead)) || !self.map.matches(world);
        if recast {
            self.map.update(world);
            self.cast(at, ahead);
            self.cast_from = Some((at, ahead));
        }
        let right = Fixed { x: -ahead.z, z: ahead.x };
        let Viewport { left, top, width, height, .. } = self.viewport;
        let (columns, rows) = ((width / X) as i32, (height / Y) as i32);
        let (focal_x, focal_y) = (columns * 2 / 3, rows * 10 / 9);
        let eye = if dead { 15 } else { 50 };
        let horizon = rows / 2;
        self.actors.clear();
        let mut project = |position: Point, page: usize, facing: Option<Point>| {
            let there = Fixed::from(position);
            if !self.map.visible(there) {
                return;
            }
            let offset = Fixed {
                x: there.x - at.x,
                z: there.z - at.z,
            };
            let depth = offset.dot(ahead);
            if depth < NEAR {
                return;
            }
            let width = ((focal_x << SHIFT) / depth).max(1);
            let height = ((focal_y << SHIFT) / depth).max(1);
            let middle = columns / 2 + offset.dot(right) * focal_x / depth;
            let left = middle - width / 2;
            if left >= columns || left + width <= 0 {
                return;
            }
            let page = page + facing.map_or(0, |facing| octant(Fixed::from(facing), Fixed { x: -offset.x, z: -offset.z }));
            self.actors.push(Projected {
                page,
                depth,
                width,
                height,
                left,
                top: horizon - height * (100 - eye) / 100,
            });
        };
        for fixture in &world.fixtures {
            project(fixture.position, fixture.page, None);
        }
        for item in world.items.iter().filter(|item| !item.collected) {
            if let Some(page) = item.page {
                project(item.position, page, None);
            }
        }
        for enemy in &world.enemies {
            if let Some(sprite) = enemy.sprite() {
                project(enemy.position, sprite.page, enemy.facing.filter(|_| sprite.rotates));
            }
        }
        for projectile in &world.projectiles {
            if let Some(page) = projectile.page {
                project(projectile.position, page, (page == ROCKET).then_some(projectile.direction));
            }
        }
        if keep && !recast && self.actors == self.drawn && weapon == self.drawn_weapon && dead == self.drawn_dead {
            return false;
        }
        self.drawn.clone_from(&self.actors);
        (self.drawn_weapon, self.drawn_dead) = (weapon, dead);
        let frame = &mut frame[top * WIDTH..(top + height) * WIDTH];
        for (row, line) in frame.chunks_exact_mut(WIDTH).enumerate() {
            line[left..left + width].fill(if row < (horizon as usize * Y) { self.map.ceiling } else { self.map.floor });
        }
        let mut previous = None;
        for (col, (&hit, wall)) in self.hits.iter().zip(&mut self.walls).enumerate() {
            *wall = WallColumn::OPEN;
            let x = left + col * X;
            let Some(hit) = hit else { continue };
            let height = ((focal_y << SHIFT) / hit.depth.max(NEAR)).max(1);
            *wall = WallColumn { height, depth: hit.depth };
            let top = horizon - height * (100 - eye) / 100;
            let from = top.max(0);
            let to = (top + height).min(rows);
            if let Some((size, pixels)) = vswap.wall_indices(hit.page) {
                let texture_x = (hit.u as usize * size) >> SHIFT;
                let start = texture_x * size;
                let end = start + size;
                if size == 64 && height as usize <= VIEW_HEIGHT {
                    let samples = wall_samples(height as usize);
                    let source: &[u8; 64] = pixels[start..end].try_into().unwrap();
                    paint_samples::<X, Y>(frame, x, from, &samples[(from - top) as usize..(to - top) as usize], source);
                    continue;
                }
                let key = (hit.page, texture_x, height);
                let step = if let Some((last, step)) = previous
                    && last == key
                {
                    step
                } else {
                    ((size << 16) as i32 + height - 1) / height
                };
                previous = Some((key, step));
                scale_column::<X, Y>(frame, x, from, to, &pixels[start..end], (from - top) * step, step);
            } else {
                solid_column::<X, Y>(frame, x, from, to, 24);
            }
        }

        self.actors.sort_unstable_by_key(|actor| std::cmp::Reverse(actor.depth));
        let weapon = weapon.filter(|_| !dead).map(|page| {
            let width = height as i32 / X as i32;
            Projected {
                page,
                depth: 0,
                left: (columns - width) / 2,
                top: 0,
                width,
                height: rows,
            }
        });
        for actor in self.actors.iter().chain(weapon.iter()) {
            let Some(sprite) = actor.page.checked_sub(vswap.sprite_page).and_then(|index| self.sprites.get_mut(index)) else {
                continue;
            };
            let sprite = sprite.get_or_insert_with(|| Sprite::load(vswap, actor.page));
            if sprite.size != 0 {
                draw_sprite::<X, Y>(frame, left, columns, rows, &self.walls, actor, sprite);
            }
        }
        true
    }
}

/// One byte offset per destination row and projected height, for a 64-pixel wall.
/// Ceil-rounded stepping is the same as the clipped, general scaler.
static WALL_SAMPLES: [u8; VIEW_HEIGHT * (VIEW_HEIGHT + 1) / 2] = {
    let mut samples = [0; VIEW_HEIGHT * (VIEW_HEIGHT + 1) / 2];
    let mut start = 0;
    let mut height = 1;
    while height <= VIEW_HEIGHT {
        let step = (64usize << 16).div_ceil(height);
        let mut y = 0;
        while y < height {
            samples[start + y] = ((y * step) >> 16) as u8;
            y += 1;
        }
        start += height;
        height += 1;
    }
    samples
};

fn wall_samples(height: usize) -> &'static [u8] {
    let start = height * (height - 1) / 2;
    &WALL_SAMPLES[start..start + height]
}

#[inline]
fn paint_samples<const X: usize, const Y: usize>(frame: &mut [u8], x: usize, from: i32, samples: &[u8], texels: &[u8; 64]) {
    let stride = WIDTH * Y;
    let start = from as usize * stride + x;
    let end = start + (samples.len() - 1) * stride + (Y - 1) * WIDTH + X;
    let mut out = frame[start..end].as_mut_ptr();
    for &sample in samples {
        // The LUT contains only 0..64. Each written row is within start..end.
        unsafe {
            let color = *texels.get_unchecked(sample as usize);
            out.write(color);
            if X == 2 { out.add(1).write(color); }
            if Y == 2 {
                out.add(WIDTH).write(color);
                if X == 2 { out.add(WIDTH + 1).write(color); }
            }
        }
        out = out.wrapping_add(stride);
    }
}

fn solid_column<const X: usize, const Y: usize>(frame: &mut [u8], x: usize, from: i32, to: i32, color: u8) {
    let stride = WIDTH * Y;
    for lines in frame[from as usize * stride..to as usize * stride].chunks_exact_mut(stride) {
        lines[x..x + X].fill(color);
        if Y == 2 { lines[x + WIDTH..x + WIDTH + X].fill(color); }
    }
}

/// Choose the nearest eighth of a turn by comparing slopes with tan(π/8).
fn octant(facing: Fixed, viewer: Fixed) -> usize {
    let ahead = facing.dot(viewer);
    let side = Fixed { x: facing.z, z: -facing.x }.dot(viewer);
    let (a, s) = (ahead.abs(), side.abs());
    if s * UNIT <= a * 1697 {
        if ahead >= 0 { 0 } else { 4 }
    } else if a * UNIT <= s * 1697 {
        if side > 0 { 2 } else { 6 }
    } else {
        match (ahead >= 0, side > 0) {
            (true, true) => 1,
            (false, true) => 3,
            (false, false) => 5,
            (true, false) => 7,
        }
    }
}

fn draw_sprite<const X: usize, const Y: usize>(
    frame: &mut [u8],
    left: usize,
    columns: i32,
    rows: i32,
    walls: &[WallColumn],
    actor: &Projected,
    sprite: &Sprite,
) {
    let size = sprite.size as i32;
    let step_x = ((size << 16) + actor.width - 1) / actor.width;
    let step_y = ((size << 16) + actor.height - 1) / actor.height;
    for x in actor.left.max(0)..(actor.left + actor.width).min(columns) {
        let wall = walls[x as usize];
        if wall.height >= actor.height && wall.depth <= actor.depth {
            continue;
        }
        let u = (((x - actor.left) * step_x >> 16) as usize).min(sprite.size - 1);
        let Some(runs) = sprite.columns.get(u) else { continue };
        for run in runs {
            let source = &sprite.pixels[run.start..run.end];
            let y = run.top as i32;
            let end = y + source.len() as i32;
            let from = (actor.top + (y * actor.height + size - 1) / size).max(0);
            let to = (actor.top + (end * actor.height + size - 1) / size).min(rows);
            if from < to {
                let sample = (from - actor.top) * step_y - (y << 16);
                scale_column::<X, Y>(frame, left + x as usize * X, from, to, source, sample, step_y);
            }
        }
    }
}

#[inline]
fn scale_column<const X: usize, const Y: usize>(frame: &mut [u8], x: usize, from: i32, to: i32, texels: &[u8], mut sample: i32, step: i32) {
    let row = WIDTH * Y;
    let frame = &mut frame[from as usize * row..to as usize * row];
    let last = texels.len() - 1;
    for lines in frame.chunks_exact_mut(row) {
        let pixel = texels[((sample >> 16) as usize).min(last)];
        lines[x..x + X].fill(pixel);
        if Y == 2 {
            lines[x + WIDTH..x + WIDTH + X].fill(pixel);
        }
        sample += step;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;
    use crate::vswap::VSwapOptions;
    use crate::world::{Fixture, Pushwall};

    #[test]
    fn height_samples_match_the_clamped_wall_scaler() {
        for height in 1..=VIEW_HEIGHT {
            let step = (64usize << 16).div_ceil(height);
            assert_eq!(wall_samples(height), (0..height).map(|row| ((row * step) >> 16).min(63) as u8).collect::<Vec<_>>());
        }
    }

    #[test]
    fn fixed_point_from_bits_matches_the_multiplication() {
        let mut rng = 0x2545_f491_4f6c_dd1du64;
        let check = |n: f64| assert_eq!(fixed(n), (n * f64::from(UNIT)) as i32, "{n:e}");
        for n in [0.0, -0.0, 1.0, -1.0, 0.5 / 4096.0, 1.0 / 4096.0, 524_287.999_999, 524_288.0, -524_288.0, 1e300, -1e300, 1e-310, f64::NAN, f64::INFINITY] {
            check(n);
        }
        for _ in 0..200_000 {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            check(f64::from_bits(rng));
            check((rng >> 20) as i64 as f64 / 1.0e9);
            check(((rng % 1_000_000) as i64 - 500_000) as f64 / 4096.0);
        }
    }

    fn ray(x: f64, z: f64, dx: i32, dz: i32) -> Ray {
        Ray {
            at: Fixed::from(Point::new(x, z)),
            way: Fixed { x: dx, z: dz },
        }
    }

    fn training() -> World {
        World::training(2, Rng::seeded(1992))
    }

    #[test]
    fn fixed_directions_and_wall_depth() {
        let mut map = Map::new(&training());
        for (i, (x, z)) in [(0, -UNIT), (-UNIT, 0), (0, UNIT), (UNIT, 0)].into_iter().enumerate() {
            let way = forward(i as f64 * std::f64::consts::FRAC_PI_2);
            assert_eq!((way.x, way.z), (x, z));
        }
        let hit = ray(6.5, 11.5, 0, -UNIT).cast(&mut map).unwrap();
        assert_eq!((hit.depth, hit.page, hit.u), (3 * UNIT + HALF, 6, HALF));
    }

    #[test]
    fn door_is_recessed_slides_and_has_a_jamb() {
        let mut world = training();
        let mut map = Map::new(&world);
        map.update(&world);
        let door = &world.doors[0];
        let closed_page = door.page;
        let closed = ray(7.25, 9.5, 0, -UNIT).cast(&mut map).unwrap();
        let column = UNIT / 4;
        assert_eq!((closed.depth, closed.page, closed.u), (2 * UNIT, closed_page, column));
        world.doors[0].openness = 0.5;
        map.update(&world);
        let gap = ray(7.25, 9.5, 0, -UNIT).cast(&mut map).unwrap();
        let remaining = ray(7.75, 9.5, 0, -UNIT).cast(&mut map).unwrap();
        assert!(gap.depth > closed.depth);
        assert_eq!((remaining.depth, remaining.page, remaining.u), (closed.depth, closed_page, column));
        let jamb = ray(7.5, 7.8, UNIT, 0).cast(&mut map).unwrap();
        assert_eq!((jamb.depth, jamb.page), (HALF, JAMB + 1));
    }

    #[test]
    fn door_pages_stay_put_from_both_sides_and_slide_without_stretching() {
        // Normal, locked and exit artwork all use the same facing rules.
        for page in [98, 102, 104] {
            for vertical in [false, true] {
                for positive in [false, true] {
                    let axis = if positive { -UNIT } else { UNIT };
                    let start = if positive { 7.75 } else { 7.25 };
                    let toward = |along| if vertical { ray(start, along, axis, 0) } else { ray(along, start, 0, axis) };
                    let check = |open, along| {
                        let door = Door { vertical, page: page + usize::from(vertical), open };
                        toward(along).door(door, 7, 7, 0, UNIT)
                    };
                    let closed = check(0, 7.25).unwrap();
                    let shifted = check(HALF, 7.75).unwrap();
                    // The same column from either side.
                    assert_eq!((closed.page, closed.u), (page + usize::from(vertical), UNIT / 4));
                    assert_eq!((shifted.page, shifted.u), (closed.page, closed.u));
                    assert!(check(HALF, 7.25).is_none());
                }
            }
        }
    }

    #[test]
    fn walls_jambs_and_shifted_blocks_keep_their_face_columns() {
        let block = Block { lo: Fixed { x: 7 * UNIT + UNIT / 4, z: 7 * UNIT + UNIT / 4 },
            hi: Fixed { x: 8 * UNIT + UNIT / 4, z: 8 * UNIT + UNIT / 4 }, page: 6 };
        for (vertical, positive, expected_u) in [(true, true, 3 * UNIT / 4 - 1), (true, false, UNIT / 4),
            (false, true, UNIT / 4), (false, false, 3 * UNIT / 4 - 1)] {
            let at = if positive { 8.5 } else { 7.0 };
            let step = if positive { -UNIT } else { UNIT };
            let ray = if vertical { ray(at, 7.5, step, 0) } else { ray(7.5, at, 0, step) };
            let hit = ray.block(&block, 0, UNIT).unwrap();
            assert_eq!((hit.page, hit.u), (6 + usize::from(vertical), expected_u));
            for page in [6, JAMB] {
                let hit = ray.wall(vertical, UNIT / 4, page, UNIT / 4);
                assert_eq!((hit.page, hit.u), (page + usize::from(vertical), expected_u));
            }
        }
    }

    #[test]
    fn pushwall_hits_at_its_displaced_face_and_leaves_the_origin() {
        let mut world = training();
        let origin = (7, 10);
        let start = Point::tile_center(origin);
        let index = world.tile_index(origin.0, origin.1).unwrap();
        world.map.walls[index] = 4;
        world.pushwalls.push(Pushwall {
            origin,
            position: start,
            page: 6,
            moving: true,
            activated: true,
            direction: (0, -1),
            push_sound: None,
            blocked_sound: None,
            sound_repeat_tics: None,
            sound_tics: 0.0,
        });
        let mut map = Map::new(&world);
        map.update(&world);
        let aimed = ray(7.5, 12.5, 0, -UNIT);
        let original = aimed.cast(&mut map).unwrap();
        world.pushwalls[0].position.z -= 0.375;
        map.update(&world);
        let moving = aimed.cast(&mut map).unwrap();
        assert_eq!(moving.page, 6);
        assert_eq!(moving.depth, original.depth + UNIT * 3 / 8);
        world.pushwalls[0].position.z -= 1.625;
        map.update(&world);
        let moved = aimed.cast(&mut map).unwrap();
        assert_eq!(moved.depth, original.depth + 2 * UNIT);
        assert!(!map.moving[map.index(origin.0, origin.1).unwrap()]);
    }

    fn test_pages() -> VSwap {
        let walls = 108u16;
        let pages = walls + 2;
        let offset = 6 + u32::from(pages) * 6;
        let mut data = Vec::new();
        for word in [pages, walls, pages] {
            data.extend(word.to_le_bytes());
        }
        for page in 0..pages {
            data.extend((offset + if page < walls { 0 } else { u32::from(page - walls + 1) * 4 }).to_le_bytes());
        }
        for _ in 0..pages {
            data.extend(4u16.to_le_bytes());
        }
        // Both 0 and 255 are opaque wall indices. In a raw sprite 255 is clear.
        data.extend([255, 0, 255, 0, 255, 180, 180, 180, 201, 255, 255, 201]);
        VSwap::parse(
            &data,
            VSwapOptions {
                rle_sprites: false,
                ..VSwapOptions::default()
            },
        )
        .unwrap()
    }

    #[test]
    fn indexed_columns_clip_sprites_and_keep_the_status_bar_and_border() {
        let mut world = training();
        world.fixtures.clear();
        world.items.clear();
        world.enemies.clear();
        world.fixtures.push(Fixture {
            position: Point::new(7.5, 5.5),
            page: 108,
            blocking: false,
        });
        world.fixtures.push(Fixture {
            position: Point::new(7.5, 9.5),
            page: 109,
            blocking: false,
        });
        let pages = test_pages();
        let view = Viewport::new(240, (2, 1));
        let at = Point::new(7.5, 13.5);
        let mut renderer = Renderer::new(&world, view, &pages);
        let mut frame = vec![93; WIDTH * HEIGHT];
        renderer.draw(&world, &pages, at, 0.0, None, false, &mut frame);
        assert!(frame.contains(&255) && frame.contains(&0));
        assert!(frame.contains(&201) && !frame.contains(&180));
        assert_eq!(frame[view.top * WIDTH + view.left], 29);
        assert_eq!(frame[(view.top + view.height - 1) * WIDTH + view.left], 25);
        assert!(frame[VIEW_HEIGHT * WIDTH..].iter().all(|&pixel| pixel == 93));
        assert_eq!(frame[view.top * WIDTH + view.left - 1], 93);
        assert!(frame.chunks_exact(2).all(|pair| pair[0] == pair[1]));
        world.doors[0].openness = 1.0;
        renderer.draw(&world, &pages, at, 0.0, None, false, &mut frame);
        assert!(frame.contains(&180));
        assert!(frame.contains(&201));
    }

    #[test]
    fn facing_octants_match_the_sprite_page_order() {
        let viewer = Fixed { x: 0, z: UNIT };
        let halves = [0, 2, 4, 6];
        let facings = [(0, UNIT), (-UNIT, 0), (0, -UNIT), (UNIT, 0)];
        assert_eq!(facings.map(|(x, z)| octant(Fixed { x, z }, viewer)), halves);
        assert_eq!(octant(Fixed { x: -UNIT, z: UNIT }, viewer), 1);
    }
}
