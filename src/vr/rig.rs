//! The maths of a VR rig, without any XR library: where the room that the headset tracks stands in the world, how real steps,
//! the thumbsticks and the controllers become the game's movement and aim, and where the panel with the game's numbers floats.
//!
//! Tracking space is OpenXR's: metres, -z forward, +y up, quaternions as `[x, y, z, w]`. The world is the game's: a yaw of 0
//! looks north (-z) and a positive one turns to the west, as `game.yaw` does; floor points are `(x, z)` in tiles, as `game.at`.
//!
//! A frame goes like this: [`HeadTracker::step`] gives the real step, which goes through `World::move_player`; then the turns;
//! then [`Root::new`] places the room, so that the head is over wherever the walls let the player go.

use std::f64::consts::{PI, TAU};

/// Drawing units in a tile; the same as `view::TILE`.
pub const TILE: f32 = 4.0;
/// The height of the flat game's eye in drawing units: half a wall, which is 1.2 tiles high (`view.rs`).
pub const EYE: f32 = TILE * 1.2 * 0.5;
/// Drawing units in a real metre. This makes a tile 2 m wide and a wall 2.4 m high.
pub const SCALE: f32 = TILE / 2.0;
/// What the scale may be. The eyes are as high in the world as they are in the room, times this, so past the larger of the two,
/// which makes a wall 2 m high, a player on his feet would look over the walls.
pub const SCALES: (f32, f32) = (0.5, 2.4);
/// A head that is this many metres from where it was a sample ago has not walked: the headset was recentred.
pub const JUMP: f32 = 0.5;

/// One turn of the snap turn: 30 degrees.
pub const SNAP: f64 = PI / 6.0;
/// The stick turns when pushed this far to a side, and may turn again only after it came back within [`CENTRE`].
pub const PUSH: f32 = 0.7;
pub const CENTRE: f32 = 0.3;
/// A walking stick pushed less than this does nothing.
pub const DEAD_ZONE: f32 = 0.2;
/// A controller that points more steeply up or down than this (75 degrees) aims nowhere on the floor.
pub const STEEPEST: f32 = 75.0 * std::f32::consts::PI / 180.0;

/// How far ahead the panel floats, in metres, when no wall is nearer.
pub const PANEL_DISTANCE: f32 = 1.2;
/// It comes no nearer than this, and keeps this far from a wall.
pub const PANEL_NEAREST: f32 = 0.35;
pub const PANEL_GAP: f32 = 0.1;
/// Below the eyes by this much at the full distance, for the panel of a game in play.
pub const PANEL_DROP: f32 = 0.35;
/// The head may look this far aside (30 degrees) before the panel comes after it, until it is within 2 degrees.
const PANEL_SLACK: f64 = PI / 6.0;
const PANEL_THERE: f64 = PI / 90.0;
/// The share of the remaining way that is covered grows with this rate per second.
const PANEL_RATE: f32 = 6.0;

/// How wide the panel is, and how far below the eyes its middle, in metres at [`PANEL_DISTANCE`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shape {
    pub width: f32,
    pub drop: f32,
}

/// Where something tracked is and how it is turned.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub position: [f32; 3],
    pub orientation: [f32; 4],
}

/// The floor direction that a yaw looks in.
pub fn direction(yaw: f64) -> (f64, f64) {
    (-yaw.sin(), -yaw.cos())
}

/// A length in the room as a length on the map.
pub fn tiles(metres: f32, scale: f32) -> f64 {
    f64::from(metres) * f64::from(scale) / f64::from(TILE)
}

/// A length on the map as a length in the room.
pub fn metres(tiles: f64, scale: f32) -> f32 {
    (tiles * f64::from(TILE) / f64::from(scale)) as f32
}

fn rotate([x, y, z, w]: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let twice = cross([x, y, z], v).map(|c| 2.0 * c);
    let again = cross([x, y, z], twice);
    std::array::from_fn(|i| v[i] + w * twice[i] + again[i])
}

/// A runtime that has lost something may give all zeros or worse for it.
fn turned(orientation: [f32; 4]) -> bool {
    let square: f32 = orientation.iter().map(|c| c * c).sum();
    (0.5..2.0).contains(&square)
}

/// The yaw in tracking space of a head or a hand, however far it looks up or down. To have it in the world, add the root's yaw.
pub fn heading(orientation: [f32; 4]) -> Option<f64> {
    if !turned(orientation) {
        return None;
    }
    let ahead = rotate(orientation, [0.0, 0.0, -1.0]);
    let up = rotate(orientation, [0.0, 1.0, 0.0]);
    // The forward laid on the floor says where one faces, however the head is rolled. Nearly straight down or up it fades away,
    // and past that it points behind, so there the top of the head takes over: it points ahead looking down and back looking up.
    // It comes in gradually from 64 degrees to 82; any earlier and a tilted head or hand would turn the heading with it.
    let top = -ahead[1] * ((ahead[1].abs() - 0.9) / 0.09).clamp(0.0, 1.0);
    let (x, z) = (ahead[0] + top * up[0], ahead[2] + top * up[2]);
    (x.hypot(z) > 1e-3).then(|| f64::from(-x).atan2(f64::from(-z)))
}

/// The yaw to give the root so that the player, as he stands in his room now, looks along `wanted`: for the start of a floor.
pub fn facing(wanted: f64, head: [f32; 4]) -> f64 {
    (wanted - heading(head).unwrap_or(0.0)).rem_euclid(TAU)
}

/// Where the tracking root stands: give its node this translation, a rotation of `yaw` about +y, and `scale` on all axes.
/// Head, hands and panel are its children, in metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Root {
    pub position: [f32; 3],
    pub yaw: f64,
    pub scale: f32,
}

impl Root {
    /// `anchor` is the head position in tracking space that belongs over `at`: [`HeadTracker::anchor`]. The head's way from the
    /// room's origin is taken off again, because the game has it in `at` already. `floor` is the world height of the room's floor.
    pub fn new(at: (f64, f64), yaw: f64, anchor: [f32; 3], scale: f32, floor: f32) -> Self {
        let mut root = Self { position: [0.0; 3], yaw, scale };
        let offset = root.point([anchor[0], 0.0, anchor[2]]);
        root.position = [at.0 as f32 * TILE - offset[0], floor, at.1 as f32 * TILE - offset[2]];
        root
    }

    pub fn rotation(&self) -> [f32; 4] {
        let half = self.yaw as f32 / 2.0;
        [0.0, half.sin(), 0.0, half.cos()]
    }

    /// Where a point of tracking space is in the world.
    pub fn point(&self, tracked: [f32; 3]) -> [f32; 3] {
        let turned = rotate(self.rotation(), tracked.map(|c| c * self.scale));
        std::array::from_fn(|i| self.position[i] + turned[i])
    }
}

/// The floor for [`Root::new`] that puts a head, now `head_y` metres up in tracking space, at the flat game's eye. Taken once,
/// at the start or on request, it leaves ducking and standing up to be seen. With the room's true floor, use 0 instead. The
/// game uses it where the runtime has no floor to give, with the head at 0: there the zero of tracking space is at the head.
pub fn floor_for(head_y: f32, scale: f32) -> f32 {
    EYE - head_y * scale
}

/// Remembers the head position up to which real movement has been given to the game.
#[derive(Debug, Default, Clone, Copy)]
pub struct HeadTracker {
    consumed: Option<[f32; 3]>,
}

impl HeadTracker {
    /// The way on the map, in tiles, that the head went since the last sample, to be passed to `World::move_player`. It counts as
    /// consumed whether the walls let it through or not: a head that a wall stops stays in front of it, and the room shifts instead.
    /// Nothing for the first sample, a jump of [`JUMP`] or more (the headset was recentred) or a lost pose. Turn afterwards.
    pub fn step(&mut self, head: [f32; 3], yaw: f64, scale: f32) -> (f64, f64) {
        if !head.iter().all(|c| c.is_finite()) {
            return (0.0, 0.0);
        }
        let Some(last) = self.consumed.replace(head) else { return (0.0, 0.0) };
        let (x, z) = (head[0] - last[0], head[2] - last[2]);
        if x.hypot(z) >= JUMP {
            return (0.0, 0.0);
        }
        let (x, z) = (tiles(x, scale), tiles(z, scale));
        let (sin, cos) = yaw.sin_cos();
        (x * cos + z * sin, z * cos - x * sin)
    }

    /// The head position that belongs over `game.at`; `head` while nothing has been consumed.
    pub fn anchor(&self, head: [f32; 3]) -> [f32; 3] {
        self.consumed.unwrap_or(head)
    }

    /// Remembers where the head is, if nothing is remembered, without moving anybody: the room then stays and the head moves in it.
    /// For menus and pages, where no steps are taken.
    pub fn hold(&mut self, head: [f32; 3]) {
        if head.iter().all(|c| c.is_finite()) {
            self.consumed.get_or_insert(head);
        }
    }

    /// Call when real movement is not to count for a while or the player is put elsewhere: menus, a new floor, lost tracking.
    pub fn forget(&mut self) {
        self.consumed = None;
    }
}

/// Snap turning with a thumbstick. It turns around the head by itself: [`Root::new`] keeps the anchor over `at` at any yaw.
#[derive(Debug, Default, Clone, Copy)]
pub struct SnapTurn {
    held: bool,
}

impl SnapTurn {
    /// What to add to the yaw now, for the stick's `x` (right is positive): [`SNAP`] once for each push, else nothing.
    pub fn turn(&mut self, x: f32) -> f64 {
        if x.abs() <= CENTRE {
            self.held = false;
        } else if x.abs() >= PUSH && !self.held {
            self.held = true;
            return if x > 0.0 { -SNAP } else { SNAP };
        }
        0.0
    }
}

/// Smooth walking: the floor direction for a stick (`[right, forward]`), relative to where `guide` (the head or a hand) faces.
/// Its length is from 0 to 1 by how far the stick is pushed; multiply by speed and time.
pub fn walk(stick: [f32; 2], guide: [f32; 4], yaw: f64) -> (f64, f64) {
    let push = stick[0].hypot(stick[1]);
    let Some(faces) = heading(guide).filter(|_| push > DEAD_ZONE) else { return (0.0, 0.0) };
    let share = f64::from(((push.min(1.0) - DEAD_ZONE) / (1.0 - DEAD_ZONE)) / push);
    let (right, forward) = (f64::from(stick[0]) * share, f64::from(stick[1]) * share);
    let (x, z) = direction(yaw + faces);
    (x * forward - z * right, z * forward + x * right)
}

/// Where a shot goes: the controller's forward (its OpenXR aim pose), laid on the floor, of length 1. `None` when it points
/// nearly straight up or down; keep the last one then.
pub fn aim(controller: [f32; 4], yaw: f64) -> Option<(f64, f64)> {
    if !turned(controller) {
        return None;
    }
    let [x, y, z] = rotate(controller, [0.0, 0.0, -1.0]);
    let flat = x.hypot(z);
    if y.atan2(flat).abs() > STEEPEST {
        return None;
    }
    let (x, z) = (f64::from(x / flat), f64::from(z / flat));
    let (sin, cos) = yaw.sin_cos();
    Some((x * cos + z * sin, z * cos - x * sin))
}

/// How many tiles there are from `from` along `way` (of length 1) to the first tile that is `solid`, at most `reach`.
/// A closed door counts as solid over its whole tile.
pub fn clearance(from: (f64, f64), way: (f64, f64), reach: f64, solid: impl Fn(i32, i32) -> bool) -> f64 {
    let mut tile = (from.0.floor() as i32, from.1.floor() as i32);
    if solid(tile.0, tile.1) {
        return 0.0;
    }
    // The length of the ray to the next line of each kind, and between two of them.
    let axis = |from: f64, way: f64| {
        let apart = 1.0 / way.abs();
        let part = if way > 0.0 { from.floor() + 1.0 - from } else { from - from.floor() };
        let first = if way == 0.0 { f64::INFINITY } else { apart * part };
        (first, apart, if way > 0.0 { 1 } else { -1 })
    };
    let (mut x, z_axis) = (axis(from.0, way.0), axis(from.1, way.1));
    let mut z = z_axis;
    loop {
        let along;
        if x.0 < z.0 {
            (along, x.0, tile.0) = (x.0, x.0 + x.1, tile.0 + x.2);
        } else {
            (along, z.0, tile.1) = (z.0, z.0 + z.1, tile.1 + z.2);
        }
        if along >= reach {
            return reach;
        }
        if solid(tile.0, tile.1) {
            return along;
        }
    }
}

/// The panel with the game's numbers: it stays with the head, turns after it only when the head has looked well aside, and comes
/// nearer when a wall is in its place. It lives in tracking space, so snap turns take it along.
#[derive(Debug, Default, Clone, Copy)]
pub struct Panel {
    yaw: Option<f64>,
    distance: f32,
    following: bool,
}

impl Panel {
    /// Call to have it straight ahead again at once.
    pub fn forget(&mut self) {
        *self = Self::default();
    }

    /// The panel's pose in tracking space (its picture faces +z, as a Bevy rectangle does) and the factor to scale it by, so that
    /// it looks as large when near as when far. `room` says how many metres it is from the head to a wall at a tracking yaw:
    /// `|yaw| metres(clearance((game.at.x, game.at.z), direction(root.yaw + yaw), 1.0, solid), SCALE)`.
    pub fn follow(&mut self, head: Pose, seconds: f32, shape: Shape, room: impl Fn(f64) -> f32) -> (Pose, f32) {
        let ease = 1.0 - (-PANEL_RATE * seconds.max(0.0)).exp();
        let looks = heading(head.orientation);
        let first = self.yaw.is_none();
        let mut yaw = self.yaw.or(looks).unwrap_or(0.0);
        if let Some(looks) = looks {
            let aside = |from: f64| (looks - from + PI).rem_euclid(TAU) - PI;
            self.following |= aside(yaw).abs() > PANEL_SLACK;
            if self.following {
                yaw += aside(yaw) * f64::from(ease);
                self.following = aside(yaw).abs() > PANEL_THERE;
            }
            self.yaw = Some(yaw);
        }
        // Feelers to the middle, both edges and between; a ray to the side is longer than the way straight ahead.
        let half = f64::from(shape.width / 2.0).atan2(f64::from(PANEL_DISTANCE));
        let free = [-1.0, -0.5, 0.0, 0.5, 1.0].map(|share| room(yaw + share * half) * (share * half).cos() as f32);
        let wanted = (free.into_iter().fold(f32::INFINITY, f32::min) - PANEL_GAP).clamp(PANEL_NEAREST, PANEL_DISTANCE);
        // Nearer at once, so that it is never in a wall; back out gently.
        self.distance = if first || wanted < self.distance { wanted } else { self.distance + (wanted - self.distance) * ease };
        let factor = self.distance / PANEL_DISTANCE;
        let (x, z) = direction(yaw);
        let [hx, hy, hz] = head.position;
        let position = [hx + x as f32 * self.distance, hy - shape.drop * factor, hz + z as f32 * self.distance];
        // Turned by the yaw, then leant back to face the eyes above.
        let (ys, yc) = (yaw as f32 / 2.0).sin_cos();
        let (ps, pc) = (-shape.drop.atan2(PANEL_DISTANCE) / 2.0).sin_cos();
        let orientation = [yc * ps, ys * pc, -ys * ps, yc * pc];
        (Pose { position, orientation }, factor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEVEL: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

    fn about(axis: usize, angle: f64) -> [f32; 4] {
        let (sin, cos) = (angle as f32 / 2.0).sin_cos();
        let mut q = [0.0, 0.0, 0.0, cos];
        q[axis] = sin;
        q
    }

    /// Turned by `yaw`, then tipped up by `pitch`, then rolled.
    fn look(yaw: f64, pitch: f64, roll: f64) -> [f32; 4] {
        let times = |[ax, ay, az, aw]: [f32; 4], [bx, by, bz, bw]: [f32; 4]| {
            let (x, y) = (aw * bx + ax * bw + ay * bz - az * by, aw * by - ax * bz + ay * bw + az * bx);
            [x, y, aw * bz + ax * by - ay * bx + az * bw, aw * bw - ax * bx - ay * by - az * bz]
        };
        times(times(about(1, yaw), about(0, pitch)), about(2, roll))
    }

    fn close(a: (f64, f64), b: (f64, f64)) {
        assert!((a.0 - b.0).abs() < 1e-5 && (a.1 - b.1).abs() < 1e-5, "{a:?} is not {b:?}");
    }

    fn over(root: Root, head: [f32; 3]) -> (f64, f64) {
        let [x, _, z] = root.point(head);
        (f64::from(x / TILE), f64::from(z / TILE))
    }

    #[test]
    fn yaw_is_the_games() {
        close(direction(0.0), (0.0, -1.0));
        close(direction(PI / 2.0), (-1.0, 0.0));
        for yaw in [0.0, 0.7, 2.5, 4.0] {
            let root = Root { position: [0.0; 3], yaw, scale: 1.0 };
            let [x, y, z] = root.point([0.0, 0.0, -1.0]);
            close((x.into(), z.into()), direction(yaw));
            assert_eq!(y, 0.0);
        }
    }

    #[test]
    fn a_tile_is_two_metres() {
        assert_eq!(tiles(2.0, SCALE), 1.0);
        assert_eq!(metres(1.0, SCALE), 2.0);
        assert_eq!(floor_for(1.7, SCALE) + 1.7 * SCALE, EYE);
    }

    #[test]
    fn the_head_is_over_the_player_and_its_way_counts_once() {
        let (mut tracker, mut at, yaw) = (HeadTracker::default(), (10.5, 20.5), 1.1);
        let mut head = [0.8, 1.6, -0.6];
        for sample in 0..5 {
            let step = tracker.step(head, yaw, SCALE);
            if sample == 0 {
                assert_eq!(step, (0.0, 0.0));
            }
            at = (at.0 + step.0, at.1 + step.1);
            let root = Root::new(at, yaw, tracker.anchor(head), SCALE, 0.0);
            close(over(root, head), at);
            assert!((root.point(head)[1] - 1.6 * SCALE).abs() < 1e-5);
            head = [head[0] + 0.2, 1.6, head[2] - 0.1];
        }
        // Four steps of 0.2 m right and 0.1 m forward, at half a tile a metre.
        let (ahead, right) = (direction(yaw), direction(yaw - PI / 2.0));
        close(at, (10.5 + 0.4 * right.0 + 0.2 * ahead.0, 20.5 + 0.4 * right.1 + 0.2 * ahead.1));
    }

    #[test]
    fn a_wall_stops_the_view_too() {
        let (mut tracker, mut at) = (HeadTracker::default(), (3.5, 1.25));
        // A wall that keeps the player at z of 1.25 or more, and 0.4 m steps to the north into it.
        for sample in 0..6 {
            let head = [0.0, 1.6, -0.4 * sample as f32];
            let step = tracker.step(head, 0.0, SCALE);
            at = (at.0 + step.0, f64::max(at.1 + step.1, 1.25));
            close(over(Root::new(at, 0.0, tracker.anchor(head), SCALE, 0.0), head), (3.5, 1.25));
        }
        // Stepping back leaves the wall at once.
        let step = tracker.step([0.0, 1.6, -1.6], 0.0, SCALE);
        close(step, (0.0, 0.2));
    }

    #[test]
    fn a_jump_is_a_recentring() {
        let mut tracker = HeadTracker::default();
        tracker.step([0.0, 1.6, 0.0], 0.0, SCALE);
        assert_eq!(tracker.step([0.3, 1.6, 0.4], 0.0, SCALE), (0.0, 0.0));
        assert_eq!(tracker.anchor([9.0; 3]), [0.3, 1.6, 0.4]);
        assert!(tracker.step([0.5, 1.6, 0.4], 0.0, SCALE).0 > 0.0);
        // Ducking is no step, however far.
        assert_eq!(tracker.step([0.5, 0.6, 0.4], 0.0, SCALE), (0.0, 0.0));
        assert_eq!(tracker.step([f32::NAN, 0.0, 0.0], 0.0, SCALE), (0.0, 0.0));
        assert_eq!(tracker.anchor([9.0; 3]), [0.5, 0.6, 0.4]);
        tracker.forget();
        assert_eq!(tracker.anchor([9.0; 3]), [9.0; 3]);
        // Held, it stays where it was first seen, and the next step counts from there.
        tracker.hold([f32::NAN, 0.0, 0.0]);
        tracker.hold([0.4, 1.6, 0.4]);
        tracker.hold([0.9, 1.6, 0.4]);
        assert_eq!(tracker.anchor([9.0; 3]), [0.4, 1.6, 0.4]);
        tracker.forget();
        assert_eq!(tracker.step([0.6, 1.6, 0.4], 0.0, SCALE), (0.0, 0.0));
    }

    #[test]
    fn one_turn_for_each_push_around_the_head() {
        let mut snap = SnapTurn::default();
        let turns = [0.0, 0.5, 0.9, 1.0, 0.5, 0.9, -1.0, 0.1, -0.8, -0.8, 0.0, 0.7].map(|x| snap.turn(x));
        assert_eq!(turns, [0.0, 0.0, -SNAP, 0.0, 0.0, 0.0, 0.0, 0.0, SNAP, 0.0, 0.0, -SNAP]);
        let (at, head) = ((7.5, 8.5), [1.4, 1.7, -0.9]);
        for yaw in [0.0, SNAP, 5.0 * SNAP] {
            close(over(Root::new(at, yaw, head, SCALE, 0.0), head), at);
        }
    }

    #[test]
    fn headings_do_not_mind_pitch_or_roll() {
        for yaw in [-2.5, 0.0, 1.0] {
            for pitch in [-PI / 2.0, -1.2, 0.0, 0.8, PI / 2.0] {
                assert!((heading(look(yaw, pitch, 0.0)).unwrap() - yaw).abs() < 1e-3, "{yaw} {pitch}");
            }
            assert!((heading(look(yaw, 0.0, 1.0)).unwrap() - yaw).abs() < 1e-5);
        }
        assert_eq!(heading([0.0; 4]), None);
        // Both at once, as a hand is mostly held.
        for pitch in [-1.05, -0.6, 0.6, 1.05] {
            for roll in [-1.5, -0.5, 1.0] {
                assert!((heading(look(1.0, pitch, roll)).unwrap() - 1.0).abs() < 1e-5, "{pitch} {roll}");
            }
        }
        // From looking back over the floor through to the ceiling there is no seam, a little past straight down and up included.
        for step in -100..=100 {
            let found = heading(look(1.0, f64::from(step).to_radians(), 0.2)).unwrap();
            assert!((found - 1.0).abs() < 0.3, "{step}: {found}");
        }
        let turned = facing(1.0, look(0.4, 0.2, 0.0));
        assert!((turned + 0.4 - 1.0).abs() < 1e-5);
    }

    #[test]
    fn walking_goes_where_the_guide_faces() {
        close(walk([0.0, 1.0], LEVEL, 0.0), (0.0, -1.0));
        close(walk([1.0, 0.0], LEVEL, 0.0), (1.0, 0.0));
        close(walk([0.0, -1.0], LEVEL, 0.0), (0.0, 1.0));
        close(walk([0.0, 1.0], look(PI / 2.0, -0.5, 0.0), 0.0), (-1.0, 0.0));
        close(walk([0.0, 1.0], look(PI / 2.0, 0.0, 0.0), PI / 2.0), (0.0, 1.0));
        // A wrist that is bent and twisted does not steer.
        close(walk([0.0, 1.0], look(0.0, -0.8, 1.0), 0.0), (0.0, -1.0));
        assert_eq!(walk([0.1, 0.1], LEVEL, 0.0), (0.0, 0.0));
        assert_eq!(walk([0.0, 1.0], [0.0; 4], 0.0), (0.0, 0.0));
        // Half way past the dead zone is half speed, and a corner of the stick is no faster than a side.
        assert!((walk([0.0, 0.6], LEVEL, 0.0).1 + 0.5).abs() < 1e-5);
        let (x, z) = walk([1.0, 1.0], LEVEL, 0.3);
        assert!((x.hypot(z) - 1.0).abs() < 1e-5);
    }

    #[test]
    fn shots_go_along_the_floor() {
        close(aim(LEVEL, 0.0).unwrap(), (0.0, -1.0));
        close(aim(look(0.5, 1.0, 0.3), 0.0).unwrap(), direction(0.5));
        close(aim(look(0.5, -1.0, 2.0), 1.5).unwrap(), direction(2.0));
        assert!(aim(look(0.0, 1.29, 0.0), 0.0).is_some());
        assert_eq!(aim(look(0.0, 1.33, 0.0), 0.0), None);
        assert_eq!(aim(look(0.0, -PI / 2.0, 0.0), 0.0), None);
        assert_eq!(aim([0.0; 4], 0.0), None);
    }

    #[test]
    fn rays_reach_the_first_wall() {
        let walls = |x: i32, z: i32| x == 5 || z == 0;
        assert_eq!(clearance((2.5, 3.5), (1.0, 0.0), 10.0, walls), 2.5);
        assert_eq!(clearance((2.5, 3.5), (0.0, -1.0), 10.0, walls), 2.5);
        assert_eq!(clearance((2.5, 3.5), (-1.0, 0.0), 1.0, walls), 1.0);
        assert!((clearance((4.0, 3.5), (0.6, 0.8), 10.0, walls) - 1.0 / 0.6).abs() < 1e-9);
        assert_eq!(clearance((5.5, 3.5), (1.0, 0.0), 10.0, walls), 0.0);
    }

    /// Its edges are about 0.32 radians to each side.
    const SHAPE: Shape = Shape { width: 0.8, drop: PANEL_DROP };

    #[test]
    fn the_panel_follows_lazily() {
        let head = |yaw: f64| Pose { position: [0.5, 1.6, 0.2], orientation: look(yaw, -0.3, 0.0) };
        let mut panel = Panel::default();
        let open = |_| 10.0;
        let (pose, factor) = panel.follow(head(0.0), 0.01, SHAPE, open);
        assert_eq!((pose.position, factor), ([0.5, 1.6 - PANEL_DROP, 0.2 - PANEL_DISTANCE], 1.0));
        // Its face is towards the eyes.
        let face = rotate(pose.orientation, [0.0, 0.0, 1.0]);
        let back: [f32; 3] = std::array::from_fn(|i| head(0.0).position[i] - pose.position[i]);
        let long = back.iter().map(|c| c * c).sum::<f32>().sqrt();
        assert!((0..3).all(|i| (face[i] - back[i] / long).abs() < 1e-5));
        // A little aside leaves it; further aside brings it all the way, not at once.
        assert_eq!(panel.follow(head(0.4), 0.1, SHAPE, open).0.position, pose.position);
        let part = panel.follow(head(1.0), 0.1, SHAPE, open).0.position;
        assert!(part[0] < 0.5 && part[0] > 0.5 - PANEL_DISTANCE * 1f32.sin());
        for _ in 0..100 {
            panel.follow(head(1.0), 0.02, SHAPE, open);
        }
        assert!((panel.yaw.unwrap() - 1.0).abs() <= PANEL_THERE && !panel.following);
        // The short way round.
        panel.forget();
        panel.follow(head(3.0), 0.01, SHAPE, open);
        panel.follow(head(-2.5), 1.0, SHAPE, open);
        assert!(panel.yaw.unwrap() > 3.5 && panel.yaw.unwrap() < TAU - 2.5);
    }

    #[test]
    fn the_panel_keeps_out_of_walls() {
        let head = Pose { position: [0.0, 1.6, 0.0], orientation: LEVEL };
        let mut panel = Panel::default();
        panel.follow(head, 0.01, SHAPE, |_| 10.0);
        let (pose, factor) = panel.follow(head, 0.01, SHAPE, |_| 0.8);
        let ahead = 0.8 * (SHAPE.width / 2.0).atan2(PANEL_DISTANCE).cos() - PANEL_GAP;
        assert!((pose.position[2] + ahead).abs() < 1e-5);
        assert!((factor - ahead / PANEL_DISTANCE).abs() < 1e-5);
        assert_eq!(panel.follow(head, 0.01, SHAPE, |_| 0.0).0.position[2], -PANEL_NEAREST);
        let out = panel.follow(head, 0.1, SHAPE, |_| 10.0).0.position[2];
        assert!(out < -PANEL_NEAREST && out > -PANEL_DISTANCE);
        // A wall at one edge only counts too.
        assert!(panel.follow(head, 9.0, SHAPE, |yaw| if yaw > 0.1 { 0.6 } else { 10.0 }).0.position[2] > -0.6);
        // And at the other edge.
        panel.follow(head, 9.0, SHAPE, |_| 10.0);
        assert!(panel.follow(head, 9.0, SHAPE, |yaw| if yaw < -0.1 { 0.6 } else { 10.0 }).0.position[2] > -0.6);
        // And one in the middle only.
        panel.follow(head, 9.0, SHAPE, |_| 10.0);
        assert!(panel.follow(head, 9.0, SHAPE, |yaw| if yaw.abs() < 0.1 { 0.6 } else { 10.0 }).0.position[2] > -0.6);
    }

    #[test]
    fn the_panel_faces_the_eyes_wherever_it_is() {
        for (yaw, room) in [(1.2, 10.0), (-2.4, 0.8)] {
            let head = Pose { position: [0.3, 1.4, -0.7], orientation: look(yaw, 0.0, 0.0) };
            let (pose, factor) = Panel::default().follow(head, 0.01, SHAPE, |_| room);
            let back: [f32; 3] = std::array::from_fn(|i| head.position[i] - pose.position[i]);
            let long = back.iter().map(|c| c * c).sum::<f32>().sqrt();
            let face = rotate(pose.orientation, [0.0, 0.0, 1.0]);
            assert!((0..3).all(|i| (face[i] - back[i] / long).abs() < 1e-5), "{yaw}: {face:?} {back:?}");
            // Its top stays up and it does not lean sideways.
            assert!(rotate(pose.orientation, [0.0, 1.0, 0.0])[1] > 0.9 && rotate(pose.orientation, [1.0, 0.0, 0.0])[1].abs() < 1e-5);
            // Nearer is also less far down, so that it stays at the same place in the view.
            assert!((back[1] - PANEL_DROP * factor).abs() < 1e-5);
        }
    }
}
