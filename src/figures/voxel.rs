//! A voxel version of a skinned figure: the triangles of a mesh in its bind pose become small cubes, each of which follows one
//! bone, so that the animations of the smooth mesh move the cubes as well.
//!
//! The mesh is welded by position and split into connected shells. A closed shell is filled: a cube is there if its centre is
//! inside. An open shell, or one marked as surface only, has cubes only where its surface is. Parts thinner than a cube (gun
//! barrels, straps) get cubes along their middle, so that they do not vanish. Cubes of one bone form a solid with a skin all
//! round, so a bent elbow shows the cut end of a limb and never its hollow inside.
//!
//! What the animations hide by scaling a bone away (muzzle flashes, wounds, blood) is part of the bind pose like all the rest.
//! Name those bones to [`voxelize_apart`], or cubes of the body go with them and leave holes.
use std::collections::HashMap;

/// Positions nearer than this are one vertex.
const WELD: f64 = 1e-5;
/// A cube goes with a second bone as well if that bone has more than this share of the nearest surface.
const SPLIT: f32 = 0.25;
/// Each bone's cubes are so much smaller, in cube sizes, than those of the bone before, so that no two faces lie in one plane.
const SHRINK: f32 = 0.0005;
/// A smaller shell takes a cube from a bigger one only if it reaches this near to the cube's middle, seen face on, in cube sizes.
/// An eye's ring that only just crosses into the next cube would make the eyes look outwards.
const CENTRAL: f64 = 0.35;
/// Triangles in a leaf of a search tree.
const LEAF: usize = 4;
const EMPTY: u32 = u32::MAX;

/// One run of triangles with one material, in bind space.
#[derive(Clone, Copy)]
pub struct Primitive<'a> {
    pub positions: &'a [[f32; 3]],
    /// As many as positions, or none at all for white.
    pub colours: &'a [[f32; 4]],
    /// As many as positions, or none at all for the first joint; the same for `weights`.
    pub joints: &'a [[u16; 4]],
    pub weights: &'a [[f32; 4]],
    /// Three to a triangle, counter-clockwise seen from outside.
    pub indices: &'a [u32],
    pub material: usize,
    /// Never filled, and it hides no other cube's face: glass.
    pub surface_only: bool,
}

/// The faces of one material, ready to be a skinned mesh: four vertices and two triangles to a face.
#[derive(Default)]
pub struct Part {
    pub material: usize,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub colours: Vec<[f32; 4]>,
    /// The vertex's bone in the first slot; the weights are always `[1, 0, 0, 0]`.
    pub joints: Vec<[u16; 4]>,
    pub weights: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
}

#[derive(Default)]
pub struct Figure {
    /// By material number, lowest first. A material that shows no face is left out.
    pub parts: Vec<Part>,
    /// How many cubes there are; one that goes with two bones counts once. A joint that is apart has cubes of its own, which
    /// may be in the same places as others.
    pub voxels: usize,
}

type Point = [f64; 3];

struct Vertex {
    colour: [f32; 4],
    joints: [u16; 4],
    weights: [f32; 4],
}

#[derive(Clone, Copy)]
struct Triangle {
    corners: [u32; 3],
    points: [Point; 3],
    primitive: u32,
}

/// A box round some triangles. With no `count` it has two children, at `first` and `first + 1`.
struct Node {
    low: Point,
    high: Point,
    first: usize,
    count: usize,
}

/// Triangles that hang together, with a tree to find them by place.
struct Shell {
    triangles: Vec<Triangle>,
    nodes: Vec<Node>,
    area: f64,
    /// Closed and not marked as surface only: its inside is filled.
    solid: bool,
    /// Not marked as surface only: what is inside it cannot be seen.
    opaque: bool,
    /// 1, or -1 for a closed shell that is wound inside out.
    outward: f64,
}

/// A place in the figure, by the cubes' own counting: cube `i` reaches from `i * size` to `(i + 1) * size`.
struct Grid {
    size: f64,
    low: [isize; 3],
    count: [usize; 3],
}

impl Grid {
    fn around(low: Point, high: Point, size: f64) -> Self {
        let first = low.map(|x| (x / size).floor() as isize - 2);
        let count = std::array::from_fn(|a| ((high[a] / size).floor() as isize + 3 - first[a]) as usize);
        Self { size, low: first, count }
    }

    fn len(&self) -> usize {
        self.count.iter().product()
    }

    fn index(&self, cell: [isize; 3]) -> Option<usize> {
        let mut index = 0;
        for a in (0..3).rev() {
            let n = cell[a] - self.low[a];
            if n < 0 || n as usize >= self.count[a] {
                return None;
            }
            index = index * self.count[a] + n as usize;
        }
        Some(index)
    }

    fn cell(&self, index: usize) -> [isize; 3] {
        let [across, up, _] = self.count;
        let n = [index % across, index / across % up, index / across / up];
        std::array::from_fn(|a| self.low[a] + n[a] as isize)
    }

    /// The cube that holds a point.
    fn holding(&self, p: Point) -> [isize; 3] {
        p.map(|x| (x / self.size).floor() as isize)
    }

    /// The middle of a row of cubes, rounded as the mesh's own numbers are, so that the side of an edge a ray passes is exact.
    fn middle(&self, n: isize) -> f64 {
        f64::from(((n as f64 + 0.5) * self.size) as f32)
    }
}

/// What a cube looks like and which bones it follows.
struct Voxel {
    cell: [isize; 3],
    bones: (u16, Option<u16>),
    colour: [f32; 4],
    primitive: u32,
}

/// Turns a skinned mesh into cubes with sides of `size`, on a grid that has a corner at the origin (between the feet).
#[cfg(test)]
pub fn voxelize(primitives: &[Primitive], size: f32) -> Figure {
    voxelize_apart(primitives, size, &[])
}

/// As [`voxelize`], but what follows each joint in `apart` is made into cubes by itself. For what the animations hide by
/// scaling its bone to almost nothing: muzzle flashes, wounds, blood, a gun not yet drawn; and for what comes off, as a helmet.
/// Such a joint takes no cube, colour or sight from the others, so nothing is missing while it is hidden or gone, and its cubes
/// are a hair bigger than theirs instead of smaller, so that it shows where it lies on them. The others do block its sight: a
/// helmet's lining is not to be seen through the head. A shell belongs to the joint that most of its first triangle follows.
pub fn voxelize_apart(primitives: &[Primitive], size: f32, apart: &[u16]) -> Figure {
    if !(size > 0.0 && size.is_finite()) {
        return Figure::default();
    }
    let (vertices, mut shells) = shells(primitives);
    let (mut low, mut high) = ([f64::MAX; 3], [f64::MIN; 3]);
    for shell in &shells {
        (low, high) = (min(low, shell.nodes[0].low), max(high, shell.nodes[0].high));
    }
    if shells.is_empty() {
        return Figure::default();
    }
    let grid = Grid::around(low, high, f64::from(size));

    // The shells of each joint that is apart are made into cubes together, and so are all the rest.
    let main = |shell: &Shell| bones(&vertices, &shell.triangles[0], [1.0 / 3.0; 3]).0;
    let alone = |shell: &Shell| Some(main(shell)).filter(|joint| apart.contains(joint));
    shells.sort_by_key(alone);
    // The rest comes first. What is apart lies on it, or over it as a helmet does, and is seen only past it.
    let body = &shells[..shells.partition_point(|shell| alone(shell).is_none())];
    let mut figure = Figure::default();
    for together in shells.chunk_by(|a, b| alone(a) == alone(b)) {
        let (shrink, behind) = if alone(&together[0]).is_some() { (-SHRINK, body) } else { (SHRINK, &shells[..0]) };
        let walls = Walls::new(together.iter().chain(behind));
        cubes(primitives, &grid, &vertices, together, &walls, shrink, &mut figure);
    }
    figure.parts.retain(|part| !part.indices.is_empty());
    figure
}

/// Adds to the figure the cubes of some shells, as if there were no others. `shrink` is how much smaller each bone's cubes are
/// made than those of the bone before, in cube sizes; negative for bigger.
fn cubes(primitives: &[Primitive], grid: &Grid, vertices: &[Vertex], shells: &[Shell], walls: &Walls, shrink: f32,
    figure: &mut Figure) {
    // Which shells want a cube where.
    let mut claims: Vec<(usize, u32)> = Vec::new();
    for (n, shell) in shells.iter().enumerate() {
        claim(grid, shell, &mut |cell| claims.push((cell, n as u32)));
    }
    claims.sort_unstable();
    claims.dedup();

    let mut places = vec![EMPTY; grid.len()];
    let groups: Vec<&[(usize, u32)]> = claims.chunk_by(|a, b| a.0 == b.0).collect();
    for (n, group) in groups.iter().enumerate() {
        places[group[0].0] = n as u32;
    }
    let mut seen = sights(grid, shells, &places, groups.len());
    // A cube with others on all six sides, none of them glass only, cannot be seen: no need to ask what of it can.
    let opaque: Vec<bool> = groups.iter().map(|group| group.iter().any(|claim| shells[claim.1 as usize].opaque)).collect();
    for (group, seen) in groups.iter().zip(&mut seen) {
        let cell = grid.cell(group[0].0);
        let buried = (0..6).all(|side| {
            let mut next = cell;
            next[side / 2] += 2 * (side % 2) as isize - 1;
            grid.index(next).is_some_and(|i| places[i] != EMPTY && opaque[places[i] as usize])
        });
        if buried {
            seen.clear();
        }
    }
    // For each shell the triangle that was nearest to its latest cube.
    let mut latest = vec![0; shells.len()];
    let cubes = groups.iter().zip(&mut seen);
    let voxels: Vec<Voxel> = cubes.map(|(group, seen)| look(grid, shells, walls, vertices, group, seen, &mut latest)).collect();
    faces(primitives, grid, &places, &voxels, shrink, &mut figure.parts);
    figure.voxels += voxels.len();
}

/// Welds the vertices of all primitives and splits the triangles into connected shells.
fn shells(primitives: &[Primitive]) -> (Vec<Vertex>, Vec<Shell>) {
    let mut vertices = Vec::new();
    // For each vertex the number it has after welding, and for each such number one place, so that triangles share their corners
    // to the last bit. Glass is never welded to what is not.
    let mut welded = Vec::new();
    let mut spots: Vec<Point> = Vec::new();
    let mut known: HashMap<([i64; 3], bool), u32> = HashMap::new();
    let mut triangles = Vec::new();
    for (n, primitive) in primitives.iter().enumerate() {
        let base = vertices.len() as u32;
        for (i, position) in primitive.positions.iter().enumerate() {
            let at = position.map(f64::from);
            let next = known.len() as u32;
            let id = *known.entry((at.map(|x| (x / WELD).round() as i64), primitive.surface_only)).or_insert(next);
            welded.push(id);
            if id == next {
                spots.push(at);
            }
            vertices.push(Vertex {
                colour: primitive.colours.get(i).copied().unwrap_or([1.0; 4]),
                joints: primitive.joints.get(i).copied().unwrap_or([0; 4]),
                weights: primitive.weights.get(i).copied().unwrap_or([1.0, 0.0, 0.0, 0.0]),
            });
        }
        for three in primitive.indices.as_chunks::<3>().0 {
            if three.iter().any(|&i| i as usize >= primitive.positions.len()) {
                continue;
            }
            let corners = three.map(|i| base + i);
            let [a, b, c] = corners.map(|i| welded[i as usize]);
            let points = [a, b, c].map(|id| spots[id as usize]);
            if a != b && b != c && c != a && points.iter().flatten().all(|x| x.is_finite()) {
                triangles.push(Triangle { corners, points, primitive: n as u32 });
            }
        }
    }

    // Triangles that share an edge are one shell; shells that only touch at a corner stay apart. A shell is closed if every
    // edge belongs to an even number of its triangles.
    let mut parent: Vec<usize> = (0..triangles.len()).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    // For each edge the first triangle that has it, and whether an odd number have it.
    let mut edges: HashMap<(u32, u32), (usize, bool)> = HashMap::new();
    for (n, triangle) in triangles.iter().enumerate() {
        let ids = triangle.corners.map(|i| welded[i as usize]);
        for i in 0..3 {
            let (a, b) = (ids[i], ids[(i + 1) % 3]);
            let edge = edges.entry((a.min(b), a.max(b))).or_insert((n, false));
            edge.1 ^= true;
            let (a, b) = (root(&mut parent, edge.0), root(&mut parent, n));
            parent[a] = b;
        }
    }
    let mut open = vec![false; triangles.len()];
    for &(first, odd) in edges.values() {
        if odd {
            open[root(&mut parent, first)] = true;
        }
    }
    // In the order of their first triangles, so that the same mesh always gives the same figure.
    let mut numbers = vec![usize::MAX; triangles.len()];
    let mut groups: Vec<(bool, bool, Vec<Triangle>)> = Vec::new();
    for (n, triangle) in triangles.into_iter().enumerate() {
        let top = root(&mut parent, n);
        if numbers[top] == usize::MAX {
            numbers[top] = groups.len();
            let opaque = !primitives[triangle.primitive as usize].surface_only;
            groups.push((opaque && !open[top], opaque, Vec::new()));
        }
        groups[numbers[top]].2.push(triangle);
    }

    let shells = groups.into_iter().map(|(solid, opaque, mut triangles)| {
        let (mut area, mut volume) = (0.0, 0.0);
        for t in &triangles {
            let [a, b, c] = t.points;
            area += length(cross(sub(b, a), sub(c, a))) / 2.0;
            let [a, b, c] = [a, b, c].map(|corner| sub(corner, triangles[0].points[0]));
            volume += dot(a, cross(b, c)) / 6.0;
        }
        let mut nodes = vec![Node { low: [0.0; 3], high: [0.0; 3], first: 0, count: 0 }];
        tree(&mut triangles, 0, &mut nodes, 0);
        Shell { triangles, nodes, area, solid, opaque, outward: if solid && volume < 0.0 { -1.0 } else { 1.0 } }
    });
    (vertices, shells.collect())
}

/// Fills in node `n`, which holds `triangles`, the first of which is number `first` of the shell.
fn tree(triangles: &mut [Triangle], first: usize, nodes: &mut Vec<Node>, n: usize) {
    let (mut low, mut high) = ([f64::MAX; 3], [f64::MIN; 3]);
    for &p in triangles.iter().flat_map(|t| &t.points) {
        (low, high) = (min(low, p), max(high, p));
    }
    if triangles.len() <= LEAF {
        nodes[n] = Node { low, high, first, count: triangles.len() };
        return;
    }
    let along = sub(high, low);
    let axis = (0..3).max_by(|&a, &b| along[a].total_cmp(&along[b])).unwrap_or(0);
    let half = triangles.len() / 2;
    let middle = |t: &Triangle| t.points[0][axis] + t.points[1][axis] + t.points[2][axis];
    triangles.select_nth_unstable_by(half, |a, b| middle(a).total_cmp(&middle(b)));
    let children = nodes.len();
    nodes.extend((0..2).map(|_| Node { low, high, first: 0, count: 0 }));
    nodes[n] = Node { low, high, first: children, count: 0 };
    let (left, right) = triangles.split_at_mut(half);
    tree(left, first, nodes, children);
    tree(right, first + half, nodes, children + 1);
}

/// The unit vector from a triangle into its shell; none for a triangle without area.
fn inward(shell: &Shell, triangle: &Triangle) -> Option<Point> {
    let [a, b, c] = triangle.points;
    let normal = cross(sub(b, a), sub(c, a));
    let twice = length(normal);
    (twice > 0.0).then(|| scale(normal, -shell.outward / twice))
}

/// Every cube that one shell asks for.
fn claim(grid: &Grid, shell: &Shell, add: &mut impl FnMut(usize)) {
    // The cubes inside are told apart from those that the surface adds: only the inside ones make a point of the surface covered.
    let (own, inside) = if shell.solid {
        fill(grid, shell)
    } else {
        let own = Grid::around(shell.nodes[0].low, shell.nodes[0].high, grid.size);
        let cells = vec![false; own.len()];
        (own, cells)
    };
    for (i, _) in inside.iter().enumerate().filter(|(_, inside)| **inside) {
        add(grid.index(own.cell(i)).unwrap_or(0));
    }
    // The surface. A point of it that no filled cube is near, or where the part is thin, gets a cube of its own.
    let size = grid.size;
    let mut taken = inside.clone();
    for (n, triangle) in shell.triangles.iter().enumerate() {
        let Some(inward) = inward(shell, triangle) else { continue };
        surface(triangle.points, size * 0.5, |p| {
            // The small push settles a middle that lies just between two cubes, the same way from both sides.
            let pushed = p.map(|x| x + size * 1e-3);
            let under = |depth: f64| own.index(own.holding(add3(pushed, scale(inward, depth))));
            // A sheet has no thickness to measure.
            let deepest = if shell.solid { size / 2.0 } else { size * 0.01 };
            // Spares the measuring where every cube it could lead to is there already.
            if [0.0, 0.5, 1.0].iter().all(|part| under(deepest * part).is_some_and(|i| taken[i])) {
                return;
            }
            // Half way through the part, but no deeper than half a cube. Near a filled cube only a part thinner than a cube
            // needs more: its filled cubes may leave out a place here and there, which would be a hole.
            let across = |reach| through(&shell.triangles, &shell.nodes, p, inward, n, false, reach);
            let depth = if !shell.solid {
                deepest
            } else if near(&own, &inside, p) {
                let Some(thickness) = across(size) else { return };
                thickness / 2.0
            } else {
                across(f64::MAX).map_or(0.0, |thickness| (thickness / 2.0).min(deepest))
            };
            if let Some(i) = under(depth).filter(|&i| !taken[i]) {
                taken[i] = true;
                add(grid.index(own.cell(i)).unwrap_or(0));
            }
        });
    }
}

/// Points all over a triangle, none of it much further than `step` from one: rows along its longest side, so that a long sliver
/// needs no more of them than its length asks for.
fn surface(points: [Point; 3], step: f64, mut visit: impl FnMut(Point)) {
    let long = |i: usize| length(sub(points[(i + 1) % 3], points[i]));
    let base = (0..3).max_by(|&i, &j| long(i).total_cmp(&long(j))).unwrap_or(0);
    let [a, b, apex] = [0, 1, 2].map(|i| points[(base + i) % 3]);
    let width = long(base);
    let height = length(cross(sub(b, a), sub(apex, a))) / width;
    let rows = (height / step).ceil().max(1.0) as usize;
    // A row close to the longest side too: the first of the others stops short of its ends, by half of a long sliver.
    let foot = Some(step / 2.0 / width).filter(|&up| up < 0.5 / rows as f64);
    for up in foot.into_iter().chain((0..rows).map(|row| (row as f64 + 0.5) / rows as f64)) {
        let (from, to) = (add3(a, scale(sub(apex, a), up)), add3(b, scale(sub(apex, b), up)));
        let columns = (width * (1.0 - up) / step).ceil().max(1.0) as usize;
        for column in 0..columns {
            visit(add3(from, scale(sub(to, from), (column as f64 + 0.5) / columns as f64)));
        }
    }
}

/// The cubes whose centre is inside a closed shell, on a grid of its own: a ray along z through each column of centres is inside
/// between its first and second crossing of the surface, its third and fourth, and so on.
fn fill(grid: &Grid, shell: &Shell) -> (Grid, Vec<bool>) {
    let own = Grid::around(shell.nodes[0].low, shell.nodes[0].high, grid.size);
    let mut crossings: Vec<(usize, f64)> = Vec::new();
    for triangle in &shell.triangles {
        let [a, b, c] = triangle.points;
        let (low, high) = (min(a, min(b, c)), max(a, max(b, c)));
        let (from, to) = (own.holding(low), own.holding(high));
        for y in from[1]..=to[1] {
            for x in from[0]..=to[0] {
                if let Some(z) = hit(triangle, own.middle(x), own.middle(y)) {
                    crossings.push(((y - own.low[1]) as usize * own.count[0] + (x - own.low[0]) as usize, z));
                }
            }
        }
    }
    crossings.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let mut cells = vec![false; own.len()];
    let layer = own.count[0] * own.count[1];
    for column in crossings.chunk_by(|a, b| a.0 == b.0) {
        for pair in column.as_chunks::<2>().0 {
            let from = (pair[0].1 / own.size - 0.5).ceil() as isize;
            let to = (pair[1].1 / own.size - 0.5).floor() as isize;
            for z in from..=to {
                cells[(z - own.low[2]) as usize * layer + column[0].0] = true;
            }
        }
    }
    (own, cells)
}

/// Where the line along z through `x, y` crosses the triangle. A line through an edge or a corner counts as passing a hair to the
/// side of it, the same hair for every triangle, so it crosses a closed surface an even number of times.
fn hit(triangle: &Triangle, x: f64, y: f64) -> Option<f64> {
    let mut areas = [0.0; 3];
    let mut inside = [false; 3];
    for i in 0..3 {
        let (mut a, mut b) = (triangle.points[(i + 1) % 3], triangle.points[(i + 2) % 3]);
        // Both triangles on an edge must do the same sum with it, whichever way round they go.
        let turned = (b[0], b[1]) < (a[0], a[1]);
        if turned {
            std::mem::swap(&mut a, &mut b);
        }
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let area = dx * (y - a[1]) - dy * (x - a[0]);
        let left = if area != 0.0 { area > 0.0 } else if dy != 0.0 { dy < 0.0 } else { dx > 0.0 };
        inside[i] = left != turned;
        areas[i] = if turned { -area } else { area };
    }
    let whole: f64 = areas.iter().sum();
    let height = || (0..3).map(|i| areas[i] / whole * triangle.points[i][2]).sum();
    (inside[0] == inside[1] && inside[1] == inside[2] && whole != 0.0).then(height)
}

/// Is there a filled cube with its centre within one cube's size of `p`, along each axis?
fn near(grid: &Grid, cells: &[bool], p: Point) -> bool {
    let from = p.map(|x| (x / grid.size - 1.5 - 1e-6).ceil() as isize);
    let to = p.map(|x| (x / grid.size + 0.5 + 1e-6).floor() as isize);
    (from[2]..=to[2]).any(|z| (from[1]..=to[1]).any(|y| (from[0]..=to[0]).any(|x| grid.index([x, y, z]).is_some_and(|i| cells[i]))))
}

/// How far it is from `p`, along `way`, to the nearest triangle of a tree, if one is there within `reach`. Triangle `skip` does
/// not count, and with `any` the first triangle found will do.
fn through(triangles: &[Triangle], nodes: &[Node], p: Point, way: Point, skip: usize, any: bool, reach: f64) -> Option<f64> {
    let inverse = way.map(|x| 1.0 / x);
    let mut best = reach;
    let mut stack = [0; 64];
    let mut left = 1;
    while left > 0 {
        left -= 1;
        let node = &nodes[stack[left]];
        let (mut enter, mut leave) = (-1e-6f64, best);
        for a in 0..3 {
            let (one, other) = ((node.low[a] - p[a]) * inverse[a], (node.high[a] - p[a]) * inverse[a]);
            // A ray that runs in the side of a box gives no number for that side, and is not limited by it.
            if !(one.is_nan() || other.is_nan()) {
                enter = enter.max(one.min(other));
                leave = leave.min(one.max(other));
            }
        }
        if enter > leave + 1e-9 {
            continue;
        }
        if node.count == 0 {
            stack[left..left + 2].copy_from_slice(&[node.first, node.first + 1]);
            left += 2;
            continue;
        }
        for i in (node.first..node.first + node.count).filter(|&i| i != skip) {
            let [a, b, c] = triangles[i].points;
            let (ab, ac) = (sub(b, a), sub(c, a));
            let cut = cross(way, ac);
            let det = dot(ab, cut);
            if det.abs() < 1e-14 {
                continue;
            }
            let from = sub(p, a);
            let u = dot(from, cut) / det;
            let turn = cross(from, ab);
            let v = dot(way, turn) / det;
            let t = dot(ac, turn) / det;
            if u >= -1e-9 && v >= -1e-9 && u + v <= 1.0 + 1e-9 && t >= -1e-7 && t < best {
                best = t;
                if any {
                    return Some(t.max(0.0));
                }
            }
        }
    }
    (best < reach).then(|| best.max(0.0))
}

/// The nearest point of a shell's surface: the square of its distance, the triangle and the weights of its three corners.
/// `guess` is a triangle that may well be near, which spares most of the search.
fn nearest(shell: &Shell, p: Point, guess: usize) -> (f64, usize, [f64; 3]) {
    let away = |node: &Node| (0..3).map(|a| (node.low[a] - p[a]).max(p[a] - node.high[a]).max(0.0).powi(2)).sum::<f64>();
    let to = |i: usize| {
        let weights = closest(shell.triangles[i].points, p);
        let [a, b, c] = shell.triangles[i].points;
        let q: Point = std::array::from_fn(|k| a[k] * weights[0] + b[k] * weights[1] + c[k] * weights[2]);
        (dot(sub(p, q), sub(p, q)), i, weights)
    };
    let mut best = to(guess);
    // Deep enough for a shell of any size, as each level halves it.
    let mut stack = [(0, 0.0); 64];
    let mut left = 1;
    while left > 0 {
        left -= 1;
        let (n, distance) = stack[left];
        if distance >= best.0 {
            continue;
        }
        let node = &shell.nodes[n];
        if node.count == 0 {
            let mut two = [node.first, node.first + 1].map(|n| (n, away(&shell.nodes[n])));
            // The nearer child last, so that it is looked at first.
            if two[0].1 < two[1].1 {
                two.swap(0, 1);
            }
            stack[left..left + 2].copy_from_slice(&two);
            left += 2;
            continue;
        }
        for found in (node.first..node.first + node.count).map(to) {
            if found.0 < best.0 {
                best = found;
            }
        }
    }
    best
}

/// The weights of the corners that give the point of a triangle nearest to `p` (Ericson, Real-Time Collision Detection).
fn closest([a, b, c]: [Point; 3], p: Point) -> [f64; 3] {
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return [1.0, 0.0, 0.0];
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return [0.0, 1.0, 0.0];
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return [1.0 - v, v, 0.0];
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return [0.0, 0.0, 1.0];
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return [1.0 - w, 0.0, w];
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        let w = (d4 - d3) / (d4 - d3 + (d5 - d6));
        return [0.0, 1.0 - w, w];
    }
    let sum = va + vb + vc;
    if sum == 0.0 {
        return [1.0, 0.0, 0.0];
    }
    let (v, w) = (vb / sum, vc / sum);
    [1.0 - v - w, v, w]
}

/// The bone that has most of a point of a triangle, and the next one if its share is more than `SPLIT`.
fn bones(vertices: &[Vertex], triangle: &Triangle, at: [f64; 3]) -> (u16, Option<u16>) {
    let mut shares = [(0u16, 0.0f32); 12];
    let mut used = 0;
    for (corner, part) in triangle.corners.iter().zip(at) {
        let vertex = &vertices[*corner as usize];
        for (&joint, &weight) in vertex.joints.iter().zip(&vertex.weights) {
            let share = weight * part as f32;
            if share <= 0.0 {
                continue;
            }
            match shares[..used].iter_mut().find(|(known, _)| *known == joint) {
                Some((_, sum)) => *sum += share,
                None => {
                    shares[used] = (joint, share);
                    used += 1;
                }
            }
        }
    }
    let shares = &mut shares[..used.max(1)];
    shares.sort_unstable_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    let whole: f32 = shares.iter().map(|share| share.1).sum();
    (shares[0].0, shares.get(1).filter(|share| share.1 > SPLIT * whole).map(|share| share.0))
}

/// A point of a shell's surface in or just beside a cube.
#[derive(Clone, Copy)]
struct Spot {
    shell: usize,
    triangle: usize,
    /// The weights of the triangle's corners there.
    at: [f64; 3],
    /// From the cube's centre, squared.
    distance: f64,
    /// Near the middle of the cube as seen face on, not only at its rim.
    central: bool,
    /// Which of the six ways its side of the surface faces, as near as that can be said, and how far out that way it lies.
    facing: u8,
    reach: f64,
}

/// For each cube, the surface that passes through it: of each shell and each way of facing, the point furthest out that way,
/// which is the likeliest to be seen, and of those near the middle first.
fn sights(grid: &Grid, shells: &[Shell], places: &[u32], cubes: usize) -> Vec<Vec<Spot>> {
    let size = grid.size;
    let mut seen: Vec<Vec<Spot>> = vec![Vec::new(); cubes];
    let cube = |p: Point| grid.index(grid.holding(p)).map(|i| places[i]).filter(|&n| n != EMPTY);
    for (n, shell) in shells.iter().enumerate() {
        for (number, triangle) in shell.triangles.iter().enumerate() {
            let Some(inward) = inward(shell, triangle) else { continue };
            let axis = (0..3).max_by(|&a, &b| inward[a].abs().total_cmp(&inward[b].abs())).unwrap_or(0);
            let facing = 2 * axis as u8 + u8::from(inward[axis] < 0.0);
            surface(triangle.points, size * 0.5, |p| {
                // The cube just under the point; if there is none, the one further in.
                let under = |depth: f64| {
                    let p = add3(p, scale(inward, size * depth));
                    cube(p).map(|found| (found as usize, grid.holding(p)))
                };
                let Some((found, cell)) = under(0.05).or_else(|| under(0.6)) else { return };
                let off = sub(p, cell.map(|i| (i as f64 + 0.5) * size));
                let distance = dot(off, off);
                let central = sub(off, scale(inward, dot(off, inward))).iter().all(|x| x.abs() <= size * CENTRAL);
                let known = seen[found].iter().position(|spot| spot.shell == n && spot.facing == facing);
                let reach = if inward[axis] < 0.0 { p[axis] } else { -p[axis] };
                if known.is_some_and(|k| (seen[found][k].central, seen[found][k].reach) >= (central, reach)) {
                    return;
                }
                let spot = Spot { shell: n, triangle: number, at: closest(triangle.points, p), distance, central, facing, reach };
                match known {
                    Some(k) => seen[found][k] = spot,
                    None => seen[found].push(spot),
                }
            });
        }
    }
    seen
}

/// Everything that can be in the way of the sight, in one tree.
struct Walls {
    triangles: Vec<Triangle>,
    nodes: Vec<Node>,
}

impl Walls {
    fn new<'a>(shells: impl Iterator<Item = &'a Shell>) -> Self {
        let opaque = shells.filter(|shell| shell.opaque);
        let mut triangles: Vec<Triangle> = opaque.flat_map(|shell| &shell.triangles).copied().collect();
        let mut nodes = vec![Node { low: [0.0; 3], high: [0.0; 3], first: 0, count: 0 }];
        if !triangles.is_empty() {
            tree(&mut triangles, 0, &mut nodes, 0);
        }
        Self { triangles, nodes }
    }

    /// Is the way straight out from a spot free? A cube of a helmet must not take the colour of its lining, nor one of a coat
    /// that of the coat's inside, nor one of an arm that of the sleeve's end buried in it.
    fn free(&self, shells: &[Shell], spot: &Spot, size: f64) -> bool {
        let shell = &shells[spot.shell];
        let triangle = &shell.triangles[spot.triangle];
        let Some(inward) = inward(shell, triangle) else { return false };
        let p: Point = std::array::from_fn(|k| (0..3).map(|i| triangle.points[i][k] * spot.at[i]).sum());
        let (from, way) = (add3(p, scale(inward, -size * 0.05)), scale(inward, -1.0));
        self.triangles.is_empty() || through(&self.triangles, &self.nodes, from, way, usize::MAX, true, f64::MAX).is_none()
    }
}

/// Colour, material and bones of one cube: from the nearest of the surfaces in it that can be seen from outside, or if there is
/// none, as deep inside, from the nearest surface of the shells that asked for the cube. Where several shells show on one bone,
/// the smallest of those near the middle is taken: an eye or a buckle is not to be swallowed by the head or the belly it sits on.
fn look(grid: &Grid, shells: &[Shell], walls: &Walls, vertices: &[Vertex], claims: &[(usize, u32)], seen: &mut [Spot],
    latest: &mut [usize]) -> Voxel {
    let cell = grid.cell(claims[0].0);
    let of = |spot: &Spot| bones(vertices, &shells[spot.shell].triangles[spot.triangle], spot.at);
    let free = |spot: &Spot| walls.free(shells, spot, grid.size);
    seen.sort_by(|a, b| a.distance.total_cmp(&b.distance));
    let best = if let Some(&close) = seen.iter().find(|spot| free(spot)) {
        let (first, second) = of(&close);
        // The smallest first; of one shell still the nearest first.
        seen.sort_by(|a, b| shells[a.shell].area.total_cmp(&shells[b.shell].area));
        let mut details = seen.iter().filter(|spot| spot.central && (of(spot).0 == first || Some(of(spot).0) == second));
        *details.find(|spot| free(spot)).unwrap_or(&close)
    } else {
        let p = cell.map(|n| (n as f64 + 0.5) * grid.size);
        let spots = claims.iter().map(|&(_, n)| {
            let (distance, triangle, at) = nearest(&shells[n as usize], p, latest[n as usize]);
            latest[n as usize] = triangle;
            Spot { shell: n as usize, triangle, at, distance, central: true, facing: 0, reach: 0.0 }
        });
        spots.min_by(|a, b| a.distance.total_cmp(&b.distance)).unwrap()
    };
    let triangle = &shells[best.shell].triangles[best.triangle];
    let corners = triangle.corners.map(|i| &vertices[i as usize]);
    let colour = std::array::from_fn(|k| (0..3).map(|i| corners[i].colour[k] * best.at[i] as f32).sum());
    Voxel { cell, bones: of(&best), colour, primitive: triangle.primitive }
}

/// Adds the faces that show: those with no cube of the same bone against them.
fn faces(primitives: &[Primitive], grid: &Grid, places: &[u32], voxels: &[Voxel], smaller: f32, parts: &mut Vec<Part>) {
    // The cube of one bone at a place.
    let at = |cell: [isize; 3], bone: u16| {
        let voxel = voxels.get(places[grid.index(cell)?] as usize)?;
        (voxel.bones.0 == bone || voxel.bones.1 == Some(bone)).then_some(voxel)
    };
    let size = grid.size as f32;
    for voxel in voxels {
        let primitive = &primitives[voxel.primitive as usize];
        let found = parts.binary_search_by_key(&primitive.material, |part| part.material);
        let n = found.unwrap_or_else(|n| {
            parts.insert(n, Part { material: primitive.material, ..Part::default() });
            n
        });
        let part = &mut parts[n];
        for bone in std::iter::once(voxel.bones.0).chain(voxel.bones.1) {
            let inset = size * smaller * (f32::from(bone % 64) + 1.0);
            for (axis, way) in [(0, -1), (0, 1), (1, -1), (1, 1), (2, -1), (2, 1)] {
                let mut next = voxel.cell;
                next[axis] += way;
                // Glass hides glass, but not what is behind it.
                let glass = |voxel: &Voxel| primitives[voxel.primitive as usize].surface_only;
                if at(next, bone).is_some_and(|other| primitive.surface_only || !glass(other)) {
                    continue;
                }
                let base = part.positions.len() as u32;
                let normal: [f32; 3] = std::array::from_fn(|a| if a == axis { way as f32 } else { 0.0 });
                // Round the face, counter-clockwise seen from the side of `+axis`.
                let mut round = [(0, 0), (1, 0), (1, 1), (0, 1)];
                if way < 0 {
                    round.reverse();
                }
                for (u, v) in round {
                    let mut corner = voxel.cell;
                    corner[axis] += (way + 1) / 2;
                    corner[(axis + 1) % 3] += u;
                    corner[(axis + 2) % 3] += v;
                    let shift = shrink(&|cell| at(cell, bone).is_some(), corner);
                    part.positions.push(std::array::from_fn(|a| corner[a] as f32 * size + shift[a] * inset));
                    part.normals.push(normal);
                    part.colours.push(voxel.colour);
                    part.joints.push([bone, 0, 0, 0]);
                    part.weights.push([1.0, 0.0, 0.0, 0.0]);
                }
                part.indices.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
            }
        }
    }
}

/// Which way a corner of the grid moves when a bone's solid is made a little smaller: along each axis, away from the faces that
/// meet there. All faces that share the corner move it alike, so the solid stays closed.
fn shrink(filled: &impl Fn([isize; 3]) -> bool, corner: [isize; 3]) -> [f32; 3] {
    let around: [bool; 8] = std::array::from_fn(|n| filled(std::array::from_fn(|a| corner[a] - 1 + (n >> a & 1) as isize)));
    std::array::from_fn(|axis| {
        let (mut below, mut above) = (false, false);
        for n in (0..8).filter(|n| n >> axis & 1 == 0) {
            let (low, high) = (around[n], around[n | 1 << axis]);
            below |= low && !high;
            above |= high && !low;
        }
        f32::from(i8::from(above) - i8::from(below))
    })
}

fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn add3(a: Point, b: Point) -> Point {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale(a: Point, by: f64) -> Point {
    a.map(|x| x * by)
}

fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Point, b: Point) -> Point {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn length(a: Point) -> f64 {
    dot(a, a).sqrt()
}

fn min(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i].min(b[i]))
}

fn max(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i].max(b[i]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    /// A mesh made up for a test.
    #[derive(Default)]
    struct Mesh {
        positions: Vec<[f32; 3]>,
        colours: Vec<[f32; 4]>,
        joints: Vec<[u16; 4]>,
        weights: Vec<[f32; 4]>,
        indices: Vec<u32>,
        material: usize,
        surface_only: bool,
    }

    impl Mesh {
        /// A box with its faces wound counter-clockwise seen from outside, each side with vertices of its own as exporters do.
        /// Every side is four triangles round its middle.
        fn cuboid(low: [f32; 3], high: [f32; 3]) -> Self {
            let mut mesh = Self::default();
            for axis in 0..3 {
                for side in 0..2 {
                    let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
                    let corner = |i: f32, j: f32| {
                        let mut p = [0.0; 3];
                        p[axis] = [low, high][side][axis];
                        p[u] = low[u] + (high[u] - low[u]) * i;
                        p[v] = low[v] + (high[v] - low[v]) * j;
                        p
                    };
                    let base = mesh.positions.len() as u32;
                    let ring = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.5, 0.5)];
                    mesh.positions.extend(ring.map(|(i, j)| corner(i, j)));
                    for i in 0..4 {
                        let (a, b) = (base + i, base + (i + 1) % 4);
                        mesh.indices.extend(if side == 1 { [a, b, base + 4] } else { [b, a, base + 4] });
                    }
                }
            }
            mesh.paint([1.0; 4]).bone([0, 0, 0, 0], [1.0, 0.0, 0.0, 0.0])
        }

        fn paint(mut self, colour: [f32; 4]) -> Self {
            self.colours = vec![colour; self.positions.len()];
            self
        }

        fn bone(mut self, joints: [u16; 4], weights: [f32; 4]) -> Self {
            self.joints = vec![joints; self.positions.len()];
            self.weights = vec![weights; self.positions.len()];
            self
        }

        fn material(mut self, material: usize) -> Self {
            self.material = material;
            self
        }

        fn view(&self) -> Primitive<'_> {
            let Self { positions, colours, joints, weights, indices, material, surface_only } = self;
            Primitive { positions, colours, joints, weights, indices, material: *material, surface_only: *surface_only }
        }
    }

    fn make(meshes: &[Mesh]) -> Figure {
        voxelize(&meshes.iter().map(Mesh::view).collect::<Vec<_>>(), 1.0)
    }

    fn faces_of(figure: &Figure) -> usize {
        figure.parts.iter().map(|part| part.indices.len() / 6).sum()
    }

    /// The cubes that show a face, found again from the middles of the faces.
    fn showing(figure: &Figure) -> HashSet<[i32; 3]> {
        let mut cells = HashSet::new();
        for part in &figure.parts {
            for (four, normal) in part.positions.as_chunks::<4>().0.iter().zip(part.normals.iter().step_by(4)) {
                let middle: [f32; 3] = std::array::from_fn(|a| four.iter().map(|p| p[a]).sum::<f32>() / 4.0);
                cells.insert(std::array::from_fn(|a| (middle[a] - normal[a] / 2.0).floor() as i32));
            }
        }
        cells
    }

    /// Every edge of a bone's faces is met by one going the other way.
    fn closed(figure: &Figure) -> bool {
        let mut edges: HashMap<([[i32; 3]; 2], u16), i32> = HashMap::new();
        for part in &figure.parts {
            for three in part.indices.as_chunks::<3>().0 {
                for i in 0..3 {
                    let ends = [three[i], three[(i + 1) % 3]].map(|n| part.positions[n as usize].map(|x| (x * 1e4).round() as i32));
                    let turned = ends[1] < ends[0];
                    let key = if turned { [ends[1], ends[0]] } else { ends };
                    *edges.entry((key, part.joints[three[0] as usize][0])).or_default() += if turned { -1 } else { 1 };
                }
            }
        }
        edges.values().all(|&n| n == 0)
    }

    #[test]
    fn a_closed_box_is_solid_and_rays_through_its_corners_count_once() {
        // The middle of every side and its diagonals lie on rays through cube centres.
        let figure = make(&[Mesh::cuboid([0.0, 0.0, 0.0], [5.0, 5.0, 5.0])]);
        assert_eq!(figure.voxels, 125);
        assert_eq!(faces_of(&figure), 6 * 25);
        assert!(closed(&figure));
    }

    #[test]
    fn faces_are_wound_outwards_with_flat_normals() {
        let figure = make(&[Mesh::cuboid([-2.0, 0.0, -2.0], [2.0, 4.0, 2.0])]);
        let part = &figure.parts[0];
        for three in part.indices.as_chunks::<3>().0 {
            let [a, b, c] = three.map(|i| part.positions[i as usize].map(f64::from));
            let normal = part.normals[three[0] as usize].map(f64::from);
            assert!(dot(cross(sub(b, a), sub(c, a)), normal) > 0.0);
            assert!(dot(sub(a, [0.0, 2.0, 0.0]), normal) > 0.0);
            assert_eq!(part.weights[three[0] as usize], [1.0, 0.0, 0.0, 0.0]);
        }
    }

    #[test]
    fn open_and_surface_only_boxes_are_hollow() {
        let mut open = Mesh::cuboid([0.2, 0.2, 0.2], [6.8, 6.8, 6.8]);
        open.indices.drain(..12);
        let mut glass = Mesh::cuboid([0.2, 0.2, 0.2], [6.8, 6.8, 6.8]);
        glass.surface_only = true;
        // A box of 7 has 125 cubes inside its shell; the open one lacks one side of it.
        assert_eq!(make(&[open]).voxels, 7 * 7 * 7 - 125 - 25);
        assert_eq!(make(&[glass]).voxels, 7 * 7 * 7 - 125);
    }

    #[test]
    fn shells_are_welded_across_primitives() {
        let mut one = Mesh::cuboid([0.0, 0.0, 0.0], [5.0, 5.0, 5.0]);
        let mut other = Mesh::cuboid([0.0, 0.0, 0.0], [5.0, 5.0, 5.0]).material(1);
        let half = one.indices.len() / 2;
        one.indices.truncate(half);
        other.indices.drain(..half);
        assert_eq!(make(&[one, other]).voxels, 125);
    }

    #[test]
    fn boxes_that_touch_at_a_corner_are_filled_apart() {
        // The corner of the small box is the middle of the big one's side.
        let big = Mesh::cuboid([0.0, 0.0, 0.0], [6.0, 6.0, 6.0]);
        assert_eq!(make(&[big, Mesh::cuboid([2.0, 2.0, 5.0], [3.0, 3.0, 6.0])]).voxels, 216);
    }

    #[test]
    fn a_rod_thinner_than_a_cube_stays() {
        // Between the centres, where no centre is inside it.
        let figure = make(&[Mesh::cuboid([1.8, 1.8, 0.1], [2.2, 2.2, 9.9])]);
        assert!((10..=40).contains(&figure.voxels), "{}", figure.voxels);
        let cells = showing(&figure);
        assert!((0..10).all(|z| cells.iter().any(|cell| cell[2] == z)));
        // Off the grid lines it is one cube thick.
        assert_eq!(make(&[Mesh::cuboid([2.3, 2.3, 0.1], [2.7, 2.7, 9.9])]).voxels, 10);
        // A plate with no centre inside it is one layer.
        assert_eq!(make(&[Mesh::cuboid([0.1, 0.1, 1.6], [3.9, 3.9, 1.9])]).voxels, 16);
    }

    #[test]
    fn the_smaller_shell_wins_on_its_own_bone() {
        let blue = [0.0, 0.0, 1.0, 1.0];
        let head = || Mesh::cuboid([0.0, 0.0, 0.0], [6.0, 6.0, 6.0]).paint([1.0, 0.0, 0.0, 1.0]);
        // Flush with the face, where the head's surface is as near as its own.
        let eye = || Mesh::cuboid([1.0, 1.0, 5.0], [2.0, 2.0, 6.0]).paint(blue).material(3);
        // The same with both boxes wound inside out.
        let turned = |mut mesh: Mesh| {
            mesh.indices.as_chunks_mut::<3>().0.iter_mut().for_each(|three| three.swap(0, 1));
            mesh
        };
        for figure in [make(&[head(), eye()]), make(&[eye(), head()]), make(&[turned(head()), turned(eye())])] {
            assert_eq!(figure.voxels, 6 * 6 * 6);
            let shown: Vec<_> = figure.parts.iter().map(|part| (part.material, part.indices.len() / 6)).collect();
            assert_eq!(shown, [(0, 6 * 36 - 1), (3, 1)]);
            assert!(figure.parts[1].colours.iter().all(|&colour| colour == blue));
        }
    }

    #[test]
    fn a_smaller_shell_takes_no_cube_that_it_only_just_reaches() {
        let head = Mesh::cuboid([0.0, 0.0, 0.0], [6.0, 6.0, 6.0]);
        // Over one cube of the front, and a quarter of the next.
        let eye = Mesh::cuboid([1.0, 1.0, 5.0], [2.25, 2.0, 6.0]).material(3);
        let figure = make(&[head, eye]);
        assert_eq!(figure.parts[1].normals.iter().filter(|&&normal| normal == [0.0, 0.0, 1.0]).count(), 4);
    }

    #[test]
    fn rays_through_the_corners_and_edges_of_slopes_keep_their_count() {
        // Eight triangles round the middle of a cube: the columns of centres run through their corners and along their edges.
        let middle = [3.5f32; 3];
        let corner = |axis: usize, way: f32| {
            let mut p = middle;
            p[axis] += way * 2.2;
            p
        };
        let mut mesh = Mesh::default();
        for n in 0..8 {
            let way = [0, 1, 2].map(|a| if n >> a & 1 == 0 { 1.0 } else { -1.0 });
            let base = mesh.positions.len() as u32;
            mesh.positions.extend([0, 1, 2].map(|a| corner(a, way[a])));
            let order = if way.iter().product::<f32>() > 0.0 { [0, 1, 2] } else { [0, 2, 1] };
            mesh.indices.extend(order.map(|i| base + i));
        }
        let (_, shells) = shells(&[mesh.view()]);
        assert!(shells.len() == 1 && shells[0].solid);
        let grid = Grid::around(shells[0].nodes[0].low, shells[0].nodes[0].high, 1.0);
        let (own, cells) = fill(&grid, &shells[0]);
        for (i, &filled) in cells.iter().enumerate() {
            let steps: isize = own.cell(i).iter().map(|&n| (n - 3).abs()).sum();
            assert_eq!(filled, steps <= 2, "{:?}", own.cell(i));
        }
    }

    #[test]
    fn a_shared_surface_puts_a_cube_on_both_bones() {
        let bent = make(&[Mesh::cuboid([0.0, 0.0, 0.0], [3.0, 3.0, 3.0]).bone([4, 7, 0, 0], [0.6, 0.4, 0.0, 0.0])]);
        assert_eq!((bent.voxels, faces_of(&bent)), (27, 2 * 54));
        assert!(closed(&bent));
        let joints: HashSet<u16> = bent.parts[0].joints.iter().map(|joints| joints[0]).collect();
        assert_eq!(joints, HashSet::from([4, 7]));
        // The two bones' coinciding faces are not in one plane.
        let part = &bent.parts[0];
        let tops = |bone| part.positions.iter().zip(&part.joints).filter(|(_, j)| j[0] == bone).map(|(p, _)| p[1]).fold(0.0, f32::max);
        assert!(tops(4) > tops(7) && tops(4) < 3.0 && tops(7) > 2.9);
        let stiff = make(&[Mesh::cuboid([0.0, 0.0, 0.0], [3.0, 3.0, 3.0]).bone([4, 7, 0, 0], [0.8, 0.2, 0.0, 0.0])]);
        assert_eq!(faces_of(&stiff), 54);
        assert!(stiff.parts[0].joints.iter().all(|&joints| joints == [4, 0, 0, 0]));
    }

    #[test]
    fn each_bone_is_capped() {
        let upper = Mesh::cuboid([0.0, 0.0, 0.0], [2.0, 3.0, 2.0]).bone([1, 0, 0, 0], [1.0, 0.0, 0.0, 0.0]);
        let lower = Mesh::cuboid([0.0, 3.0, 0.0], [2.0, 6.0, 2.0]).bone([2, 0, 0, 0], [1.0, 0.0, 0.0, 0.0]);
        let figure = make(&[upper, lower]);
        // Two solids of 2 by 3 by 2, ends and all.
        assert_eq!(faces_of(&figure), 2 * 32);
        assert!(closed(&figure));
    }

    #[test]
    fn a_lining_nobody_sees_gives_no_colour() {
        let red = [1.0, 0.0, 0.0, 1.0];
        let skin = Mesh::cuboid([0.0, 0.0, 0.0], [6.0, 6.0, 6.0]).paint(red);
        // Smaller, and just under the skin; then the same with the skin open at the bottom.
        let lining = || Mesh::cuboid([0.3, 0.3, 0.3], [5.7, 5.7, 5.7]).material(1);
        let mut open = Mesh::cuboid([0.0, 0.0, 0.0], [6.0, 6.0, 6.0]).paint(red);
        open.indices.drain(24..36);
        for figure in [make(&[skin, lining()]), make(&[open, lining()])] {
            let top = &figure.parts[0];
            let faces = top.normals.as_chunks::<4>().0.iter().filter(|normals| normals[0] == [0.0, 1.0, 0.0]).count();
            assert_eq!((top.material, faces), (0, 36));
        }
    }

    #[test]
    fn glass_does_not_hide_what_it_covers() {
        let inside = Mesh::cuboid([2.0, 2.0, 2.0], [4.0, 4.0, 4.0]);
        let mut glass = Mesh::cuboid([1.2, 1.2, 1.2], [4.8, 4.8, 4.8]).material(1);
        glass.surface_only = true;
        let figure = make(&[inside, glass]);
        assert_eq!(figure.parts.len(), 2);
        assert_eq!(figure.parts[0].indices.len(), 24 * 6);
    }

    /// One triangle, which is an open shell.
    fn triangle(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> Mesh {
        Mesh { positions: vec![a, b, c], indices: vec![0, 1, 2], ..Mesh::default() }
    }

    #[test]
    fn a_long_sliver_has_cubes_from_end_to_end() {
        let (left, right) = ([0.5, 0.5, 0.5], [30.5, 0.5, 0.5]);
        // The third corner over one end or the other, thin and not so thin.
        for apex in [[0.5, 0.6, 0.5], [30.5, 0.6, 0.5], [30.5, 3.5, 0.5], [0.5, 3.5, 0.5]] {
            let cells = showing(&make(&[triangle(left, right, apex)]));
            assert!((0..31).all(|x| cells.iter().any(|cell| cell[0] == x)), "{apex:?}");
        }
    }

    #[test]
    fn a_part_thinner_than_a_cube_has_no_holes_where_it_crosses_the_grid() {
        // A tilted plate: centres are inside it here and there only, with one column in between left out.
        for (thick, slope) in [(0.6, 0.25), (0.8, 0.3), (0.9, 0.4)] {
            let mut plate = Mesh::cuboid([0.0, 0.0, 0.0], [12.0, 4.0, thick]);
            plate.positions.iter_mut().for_each(|p| p[2] += 2.1 + p[0] * slope);
            let cells = showing(&make(&[plate]));
            assert!((0..12).all(|x| (0..4).all(|y| cells.iter().any(|c| c[0] == x && c[1] == y))), "plate {thick} {slope}");
        }
        for (wide, slope) in [(0.8, 0.13), (0.9, 0.1), (0.7, 0.2)] {
            let mut rod = Mesh::cuboid([0.0, 0.0, 0.0], [wide, wide, 20.0]);
            rod.positions.iter_mut().for_each(|p| (p[0], p[1]) = (p[0] + 0.2 + p[2] * slope, p[1] + 0.1 + p[2] * slope * 0.3));
            let cells = showing(&make(&[rod]));
            assert!((0..20).all(|z| cells.iter().any(|cell| cell[2] == z)), "rod {wide} {slope}");
        }
    }

    #[test]
    fn what_is_apart_takes_nothing_and_shows_where_it_lies_on_the_rest() {
        let red = [1.0, 0.0, 0.0, 1.0];
        let body = || Mesh::cuboid([0.0, 0.0, 0.0], [4.0, 4.0, 4.0]).bone([1, 0, 0, 0], [1.0, 0.0, 0.0, 0.0]);
        // A wound just over the front of the body, on a bone that is scaled away until the body dies.
        let wound = || Mesh::cuboid([1.0, 1.0, 3.5], [3.0, 3.0, 4.2]).bone([2, 0, 0, 0], [1.0, 0.0, 0.0, 0.0]).paint(red);
        let alone = make(&[body()]);
        let (one, two) = (body(), wound());
        let both = voxelize_apart(&[one.view(), two.view()], 1.0, &[2]);
        let of = |figure: &Figure, bone: u16| -> Vec<([f32; 3], [f32; 4])> {
            let part = &figure.parts[0];
            let vertices = part.positions.iter().zip(&part.colours).zip(&part.joints);
            vertices.filter(|(_, joints)| joints[0] == bone).map(|((&p, &c), _)| (p, c)).collect()
        };
        // Not a cube or a colour of the body is changed, and the wound has its four cubes besides.
        assert_eq!(of(&both, 1), of(&alone, 1));
        assert_eq!(both.voxels, alone.voxels + 4);
        assert!(closed(&both));
        assert!(of(&both, 2).iter().all(|&(_, colour)| colour == red));
        let front = |vertices: Vec<([f32; 3], [f32; 4])>| vertices.iter().map(|v| v.0[2]).fold(f32::MIN, f32::max);
        assert!(front(of(&both, 2)) > front(of(&both, 1)));
        // Without saying so, the wound takes its four cubes from the body.
        let merged = make(&[body(), wound()]);
        assert!(merged.voxels == alone.voxels && !of(&merged, 2).is_empty());
    }

    #[test]
    fn a_ray_in_the_side_of_a_box_still_meets_what_is_in_it() {
        let corner = |x, y| [x, y, 1.0];
        let points = [corner(0.0, 0.0), corner(2.0, 0.0), corner(0.0, 2.0)];
        let mut triangles = [Triangle { corners: [0, 1, 2], points, primitive: 0 }];
        let mut nodes = vec![Node { low: [0.0; 3], high: [0.0; 3], first: 0, count: 0 }];
        tree(&mut triangles, 0, &mut nodes, 0);
        for still in [0.0, -0.0] {
            let meets = |reach| through(&triangles, &nodes, [0.0, 1.0, 0.0], [still, still, 1.0], usize::MAX, false, reach);
            assert_eq!((meets(f64::MAX), meets(0.5)), (Some(1.0), None));
        }
    }

    #[test]
    fn nothing_and_nonsense_give_an_empty_figure() {
        assert_eq!(make(&[]).voxels, 0);
        let mut broken = Mesh::cuboid([0.0; 3], [2.0; 3]);
        broken.indices = vec![0, 1, 999, 0, 0, 0, 1];
        assert_eq!(make(&[broken]).voxels, 0);
        assert_eq!(voxelize(&[Mesh::cuboid([0.0; 3], [2.0; 3]).view()], 0.0).voxels, 0);
    }
}
