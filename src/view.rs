//! The floor as a player sees it: walls, doors, and everything that is a flat picture turned to the eye.
//!
//! North is -z, east is +x, as in the map. One tile is `TILE` units wide. The game's pictures were made for a screen whose dots
//! are higher than wide, so everything is `TALL` times as high as it is wide.
use std::collections::{BTreeMap, HashMap};

use bevy::asset::RenderAssetUsages;
use bevy::camera::{CameraProjection, CameraUpdateSystems, SubCameraView};
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::math::Vec3A;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use wolf_core::builtin::ROCKET;
use wolf_core::retro::{HEIGHT as ROWS, VIEW_HEIGHT as VIEW_ROWS};
use wolf_core::world::{Point, World};

use crate::game::{Course, Game, Stage};
use crate::sight::Sight;

pub const TILE: f32 = 4.0;
pub const TALL: f32 = 1.2;
const HEIGHT: f32 = TILE * TALL;
/// Half of what is seen one step ahead, up and down; 4/3 of it to the sides on an old screen: 74 degrees.
pub const HALF_HEIGHT: f32 = 0.565;
/// The view is what the status bar leaves of the screen, so straight ahead is in its middle and not in the screen's: half the
/// bar's height above that, as a share of the screen's height.
const RAISE: f32 = (ROWS - VIEW_ROWS) as f32 / 2.0 / ROWS as f32;
/// Walls are drawn or left out in squares of so many tiles.
const BLOCK: usize = 8;
/// Pages after the plain walls: the sides of a doorway.
const JAMB: usize = 100;

/// A character of the world, whether it is drawn as a picture or as a figure: by its number in the rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Who {
    Enemy(u32),
    Shot(u32),
    /// The other player of a duel.
    Rival,
}

/// The figures that are ready to be seen, each in place of a picture. Filled by `figures`; empty without it.
#[derive(Resource, Default)]
pub struct Standing(pub HashMap<Who, Entity>);

/// The systems that draw the floor.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct Pictures;

pub fn plugin(app: &mut App) {
    app.init_resource::<Looks>()
        .init_resource::<Seen>()
        .init_resource::<Standing>()
        .add_systems(Startup, |mut commands: Commands| {
            commands.spawn((Camera3d::default(), Projection::custom(Lens::default()), Eye));
        })
        .add_systems(PostStartup, warm)
        .add_systems(Update, (build, show).chain().in_set(Pictures).after(Course))
        .add_systems(PostUpdate, raise.before(CameraUpdateSystems));
    #[cfg(all(feature = "vr", not(target_arch = "wasm32")))]
    app.add_systems(Update, clear.after(show));
}

#[derive(Component)]
pub struct Eye;

/// The lens of the window's camera: a perspective with straight ahead raised above the middle of the screen. A shift and not a
/// tilt, so that upright things stay upright.
#[derive(Debug, Clone)]
pub struct Lens {
    lens: PerspectiveProjection,
    /// How far up, as a share of the screen's height.
    raise: f32,
}

impl Default for Lens {
    fn default() -> Self {
        let lens = PerspectiveProjection { fov: 2.0 * HALF_HEIGHT.atan(), near: 0.2, far: 64.0 * TILE * 1.5, ..default() };
        Self { lens, raise: RAISE }
    }
}

impl CameraProjection for Lens {
    fn get_clip_from_view(&self) -> Mat4 {
        let mut matrix = self.lens.get_clip_from_view();
        // The screen is 2 high here, and what is ahead is at -z.
        matrix.z_axis.y -= 2.0 * self.raise;
        matrix
    }

    fn get_clip_from_view_for_sub(&self, sub: &SubCameraView) -> Mat4 {
        let mut matrix = self.lens.get_clip_from_view_for_sub(sub);
        matrix.z_axis.y -= 2.0 * self.raise * sub.full_size.y as f32 / sub.size.y as f32;
        matrix
    }

    fn update(&mut self, width: f32, height: f32) {
        self.lens.update(width, height);
    }

    fn far(&self) -> f32 {
        self.lens.far
    }

    fn get_frustum_corners(&self, z_near: f32, z_far: f32) -> [Vec3A; 8] {
        let slant = 2.0 * self.raise * (self.lens.fov / 2.0).tan();
        self.lens.get_frustum_corners(z_near, z_far).map(|corner| corner - Vec3A::Y * slant * corner.z.abs())
    }
}

/// In a headset the window shows what the head sees, and there is no status bar below that.
fn raise(game: Res<Game>, mut eye: Single<&mut Projection, With<Eye>>) {
    let by = if game.in_headset() { 0.0 } else { RAISE };
    let lens = |projection: &Projection| match projection {
        Projection::Custom(custom) => custom.get::<Lens>().map(|lens| lens.raise),
        _ => None,
    };
    if lens(&eye).is_some_and(|old| old != by)
        && let Projection::Custom(custom) = &mut **eye
        && let Some(lens) = custom.get_mut::<Lens>()
    {
        lens.raise = by;
    }
}

/// A wall and a door behind the title picture, gone when the first floor is built. A graphics card needs a second or so for the first
/// face of a kind, and that should not be the first second of the game.
fn warm(mut commands: Commands, game: Res<Game>, mut looks: ResMut<Looks>, (mut meshes, mut images, mut materials): (ResMut<Assets<Mesh>>, ResMut<Assets<Image>>, ResMut<Assets<StandardMaterial>>)) {
    let wall = looks.page(0, &game, &mut images, &mut materials);
    let mut door = materials.get(&wall).cloned().unwrap_or_default();
    (door.double_sided, door.cull_mode) = (true, None);
    for (x, material) in [(-0.1, wall), (0.1, materials.add(door))] {
        let mut face = Faces::default();
        face.add([Vec3::new(x - 0.1, -0.1, -2.0), Vec3::new(x + 0.1, -0.1, -2.0), Vec3::new(x + 0.1, 0.1, -2.0), Vec3::new(x - 0.1, 0.1, -2.0)], 1.0);
        commands.spawn((Thing::Block((0, 0), (0, 0)), Mesh3d(meshes.add(face.mesh())), MeshMaterial3d(material), Transform::default()));
    }
}

/// In a headset no page fills the whole view, so without a floor there is to be nothing but the panel: neither the two faces of
/// [`warm`], once they have been drawn, nor the floor of a game that has ended, whose walls could stand before the panel.
#[cfg(all(feature = "vr", not(target_arch = "wasm32")))]
fn clear(game: Res<Game>, mut drawn: Local<u32>, mut things: Query<&mut Visibility, With<Thing>>) {
    if !game.in_headset() || game.world.is_some() {
        return;
    }
    *drawn = drawn.saturating_add(1);
    if *drawn > 30 {
        things.iter_mut().for_each(|mut visible| {
            visible.set_if_neq(Visibility::Hidden);
        });
    }
}

/// Pictures and materials by page, made when first needed and then kept.
#[derive(Resource, Default)]
pub struct Looks {
    materials: HashMap<usize, Handle<StandardMaterial>>,
    square: Handle<Mesh>,
}

impl Looks {
    pub fn page(&mut self, page: usize, game: &Game, images: &mut Assets<Image>, materials: &mut Assets<StandardMaterial>) -> Handle<StandardMaterial> {
        let make = || {
            let flat = page >= game.data.vswap.sprite_page;
            let picture = game.data.vswap.page(page);
            let texture = picture.map(|mut picture| {
                if flat {
                    picture.rgba.as_chunks_mut().0.iter_mut().for_each(keep_blue);
                }
                images.add(image(picture.size as u32, picture.rgba))
            });
            materials.add(StandardMaterial {
                base_color: if texture.is_some() { Color::WHITE } else { Color::srgb(0.4, 0.4, 0.4) },
                base_color_texture: texture,
                alpha_mode: if flat { AlphaMode::Mask(0.5) } else { AlphaMode::Opaque },
                unlit: true,
                ..default()
            })
        };
        self.materials.entry(page).or_insert_with(make).clone()
    }
}

/// bevy-retro takes blue without any red and green for black in a picture with holes. A touch of green, which nobody sees, prevents that.
pub fn keep_blue(dot: &mut [u8; 4]) {
    if dot[0] < 8 && dot[1] < 4 && dot[2] >= 8 {
        dot[1] = 4;
    }
}

/// Nearest dots, and repeating, so that a long wall can be one face.
pub fn image(size: u32, rgba: Vec<u8>) -> Image {
    let extent = Extent3d { width: size, height: size, depth_or_array_layers: 1 };
    let mut image = Image::new(extent, TextureDimension::D2, rgba, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default());
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Nearest,
        min_filter: ImageFilterMode::Nearest,
        ..default()
    });
    image
}

/// A thing in the world, by its place in the lists of the simulation.
#[derive(Component, Clone, Copy)]
enum Thing {
    /// Walls and ground between two tiles, corners included.
    Block((i32, i32), (i32, i32)),
    Door(usize),
    Secret(usize),
    Fixture(usize),
    Item(usize),
    Enemy(usize),
    Shot(usize),
    /// The other player of a duel.
    Rival,
}

#[derive(Resource, Default)]
struct Seen {
    floor: u32,
    sight: Sight,
    /// So many of each already have their entity.
    enemies: usize,
    items: usize,
    shots: usize,
    door_open: Vec<f32>,
}

#[derive(Default)]
pub struct Faces {
    places: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    order: Vec<u32>,
}

impl Faces {
    /// Counter-clockwise from the lower left, seen from the front; `across` is how often the picture repeats.
    pub fn add(&mut self, corners: [Vec3; 4], across: f32) {
        let first = self.places.len() as u32;
        let normal = (corners[1] - corners[0]).cross(corners[3] - corners[0]).normalize();
        self.places.extend(corners.map(|corner| corner.to_array()));
        self.normals.extend([normal.to_array(); 4]);
        self.uvs.extend([[0.0, 1.0], [across, 1.0], [across, 0.0], [0.0, 0.0]]);
        self.order.extend([0, 1, 2, 0, 2, 3].map(|corner| first + corner));
    }

    /// Upright, from its left lower corner to its right one as seen from the front.
    fn wall(&mut self, left: Vec3, right: Vec3) {
        let up = Vec3::Y * HEIGHT;
        self.add([left, right, right + up, left + up], left.distance(right) / TILE);
    }

    fn panel(&mut self, left: Vec3, right: Vec3, u: [f32; 2]) {
        let up = Vec3::Y * HEIGHT;
        self.add([left, right, right + up, left + up], 1.0);
        let end = self.uvs.len();
        self.uvs[end - 4..].copy_from_slice(&[[u[0], 1.0], [u[1], 1.0], [u[1], 0.0], [u[0], 0.0]]);
    }

    pub fn mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.places)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
            .with_inserted_indices(Indices::U32(self.order))
    }
}

fn door_panel(vertical: bool, open: f32) -> Faces {
    let axis = if vertical { Vec3::Z } else { Vec3::X };
    let low = axis * (open - 0.5) * TILE;
    let high = axis * 0.5 * TILE;
    let mut faces = Faces::default();
    for positive in [false, true] {
        // Unlike a wall, a door is not turned to face the viewer: its picture starts at the west or north end from both sides (as
        // in WolfSharp), so it is seen mirrored from the north and the east.
        if wolf_core::retro::texture_reversed(vertical, positive) {
            faces.panel(high, low, [1.0 - open, 0.0]);
        } else {
            faces.panel(low, high, [0.0, 1.0 - open]);
        }
    }
    faces
}

fn spot(at: Point) -> Vec3 {
    Vec3::new(at.x as f32 * TILE, 0.0, at.z as f32 * TILE)
}

/// Where a face stands: its page, whether it looks east or west, the line it lies on, which way it looks, and its block.
type Strip = (usize, bool, usize, bool, usize);

/// The faces of all walls that never move, by strip: the tiles along it.
fn strips(world: &World) -> BTreeMap<Strip, Vec<usize>> {
    let (width, depth) = (world.map.width, world.map.depth);
    let solid = |x: usize, z: usize| world.is_wall_tile(world.map.walls[z * width + x]) && !world.is_pushwall_origin(x as i32, z as i32);
    let mut strips: BTreeMap<Strip, Vec<usize>> = BTreeMap::new();
    for z in 0..depth {
        for x in 0..width {
            if solid(x, z) {
                continue;
            }
            let door = world.doors.iter().find(|door| door.tile == (x as i32, z as i32));
            let neighbours = [
                (x > 0).then(|| (x - 1, z, true, x, true)),
                (x + 1 < width).then(|| (x + 1, z, true, x + 1, false)),
                (z > 0).then(|| (x, z - 1, false, z, true)),
                (z + 1 < depth).then(|| (x, z + 1, false, z + 1, false)),
            ];
            for (wall_x, wall_z, upright, line, positive) in neighbours.into_iter().flatten().filter(|n| solid(n.0, n.1)) {
                let tile = usize::from(world.map.walls[wall_z * width + wall_x]);
                // The darker of a wall's two pictures is on its east and west sides.
                let page = match door {
                    Some(door) if door.vertical != upright => JAMB,
                    _ => (tile - 1) * 2,
                } + usize::from(upright);
                let block = z / BLOCK * width.div_ceil(BLOCK) + x / BLOCK;
                strips.entry((page, upright, line, positive, block)).or_default().push(if upright { z } else { x });
            }
        }
    }
    strips
}

fn build(
    mut commands: Commands,
    game: Res<Game>,
    mut seen: ResMut<Seen>,
    mut looks: ResMut<Looks>,
    old: Query<Entity, With<Thing>>,
    (mut meshes, mut images, mut materials): (ResMut<Assets<Mesh>>, ResMut<Assets<Image>>, ResMut<Assets<StandardMaterial>>),
) {
    if seen.floor == game.floor {
        return;
    }
    let Some(world) = &game.world else { return };
    old.iter().for_each(|entity| commands.entity(entity).despawn());
    let (width, depth) = (world.map.width, world.map.depth);
    let solid = (0..width * depth).map(|tile| world.is_wall_tile(world.map.walls[tile]) && !world.is_pushwall_origin((tile % width) as i32, (tile / width) as i32));
    *seen = Seen { floor: game.floor, sight: Sight::new(width, solid.collect()), ..default() };

    // A picture as wide as a tile, standing on the ground, looking south.
    if looks.square == Handle::default() {
        let mut face = Faces::default();
        face.wall(Vec3::new(-TILE / 2.0, 0.0, 0.0), Vec3::new(TILE / 2.0, 0.0, 0.0));
        looks.square = meshes.add(face.mesh());
    }

    let across = width.div_ceil(BLOCK);
    let block = |number: usize| {
        let (x, z) = (number % across * BLOCK, number / across * BLOCK);
        Thing::Block((x as i32, z as i32), ((x + BLOCK - 1) as i32, (z + BLOCK - 1) as i32))
    };
    let mut parts: BTreeMap<(usize, usize), Faces> = BTreeMap::new();
    for ((page, upright, line, positive, number), tiles) in strips(world) {
        let faces = parts.entry((number, page)).or_default();
        let mut tiles = &tiles[..];
        while let Some(&first) = tiles.first() {
            let run = tiles.iter().enumerate().take_while(|(index, tile)| **tile == first + index).count();
            tiles = &tiles[run..];
            let place = |along: usize| if upright { Vec3::new(line as f32, 0.0, along as f32) * TILE } else { Vec3::new(along as f32, 0.0, line as f32) * TILE };
            let (low, high) = (place(first), place(first + run));
            // Seen from the east, south is to the left; seen from the south, west is.
            if wolf_core::retro::texture_reversed(upright, positive) { faces.wall(high, low) } else { faces.wall(low, high) }
        }
    }
    for ((number, page), faces) in parts {
        let material = looks.page(page, &game, &mut images, &mut materials);
        commands.spawn((block(number), Mesh3d(meshes.add(faces.mesh())), MeshMaterial3d(material), Transform::default()));
    }

    // Ground and ceiling: one face of one colour for each block that has any room in it.
    let palette = &game.data.vswap.options.palette;
    let floor = game.rules.as_ref().and_then(|rules| rules.maps.get(&world.map.number)).map_or((25, 29), |map| (map.floor.unwrap_or(25), map.ceiling.unwrap_or(29)));
    let mut plain = |index: u8| {
        let [red, green, blue, _] = palette[usize::from(index)];
        materials.add(StandardMaterial { base_color: Color::srgb_u8(red, green, blue), unlit: true, ..default() })
    };
    let (ground, ceiling) = (plain(floor.0), plain(floor.1));
    let size = BLOCK as f32 * TILE;
    let [mut below, mut above] = [Faces::default(), Faces::default()];
    let (far, near) = (Vec3::X * size, Vec3::Z * size);
    below.add([near, near + far, far, Vec3::ZERO], 1.0);
    above.add([Vec3::ZERO, far, far + near, near], 1.0);
    let (below, above) = (meshes.add(below.mesh()), meshes.add(above.mesh()));
    for number in 0..across * depth.div_ceil(BLOCK) {
        let thing = block(number);
        let Thing::Block((x0, z0), (x1, z1)) = thing else { continue };
        let open = |x: i32, z: i32| world.tile_index(x, z).is_some_and(|tile| !world.is_wall_tile(world.map.walls[tile]));
        if (z0..=z1).any(|z| (x0..=x1).any(|x| open(x, z))) {
            let at = Vec3::new(x0 as f32, 0.0, z0 as f32) * TILE;
            commands.spawn((thing, Mesh3d(below.clone()), MeshMaterial3d(ground.clone()), Transform::from_translation(at)));
            commands.spawn((thing, Mesh3d(above.clone()), MeshMaterial3d(ceiling.clone()), Transform::from_translation(at + Vec3::Y * HEIGHT)));
        }
    }

    // Both sides use their own winding and U coordinates. Only the part
    // of the moving panel still inside the opening is drawn.
    for (index, door) in world.doors.iter().enumerate() {
        let look = looks.page(door.page + usize::from(door.vertical), &game, &mut images, &mut materials);
        let open = door.openness as f32;
        seen.door_open.push(open);
        let mesh = Mesh3d(meshes.add(door_panel(door.vertical, open.min(0.999)).mesh()));
        commands.spawn((Thing::Door(index), mesh, MeshMaterial3d(look), Transform::from_translation(spot(door.center()))));
    }
    // A secret wall is a block with its two pictures.
    for (index, wall) in world.pushwalls.iter().enumerate() {
        for side in 0..2 {
            let mut faces = Faces::default();
            let h = TILE / 2.0;
            let corner = |x: f32, z: f32| Vec3::new(x * h, 0.0, z * h);
            if side == 0 {
                faces.wall(corner(-1.0, 1.0), corner(1.0, 1.0));
                faces.wall(corner(1.0, -1.0), corner(-1.0, -1.0));
            } else {
                faces.wall(corner(1.0, 1.0), corner(1.0, -1.0));
                faces.wall(corner(-1.0, -1.0), corner(-1.0, 1.0));
            }
            let material = looks.page(wall.page + side, &game, &mut images, &mut materials);
            commands.spawn((Thing::Secret(index), Mesh3d(meshes.add(faces.mesh())), MeshMaterial3d(material), Transform::from_translation(spot(wall.position))));
        }
    }
    for (index, fixture) in world.fixtures.iter().enumerate() {
        let material = looks.page(fixture.page, &game, &mut images, &mut materials);
        commands.spawn((Thing::Fixture(index), Mesh3d(looks.square.clone()), MeshMaterial3d(material), Transform::from_translation(spot(fixture.position)), Visibility::Hidden));
    }
    commands.spawn((Thing::Rival, Mesh3d(looks.square.clone()), MeshMaterial3d::<StandardMaterial>(Handle::default()), Transform::default(), Visibility::Hidden));
}

/// Which of eight views shows an actor: 0 from the front, 2 when it looks to the viewer's left.
fn view_of(facing: Option<Point>, from: Point, eye: Point) -> usize {
    let Some(facing) = facing else { return 0 };
    let angle = |way: Point| way.x.atan2(way.z);
    let eighths = (angle(from.towards(eye)) - angle(facing)) / std::f64::consts::FRAC_PI_4;
    eighths.round().rem_euclid(8.0) as usize % 8
}

fn show(
    mut commands: Commands,
    mut game: ResMut<Game>,
    stage: Res<State<Stage>>,
    mut seen: ResMut<Seen>,
    mut looks: ResMut<Looks>,
    mut eye: Query<(&mut Transform, &Projection), With<Eye>>,
    mut things: Query<(&Thing, &Mesh3d, &mut Transform, &mut Visibility, &mut MeshMaterial3d<StandardMaterial>), Without<Eye>>,
    (standing, mut figures): (Res<Standing>, Query<&mut Visibility, Without<Thing>>),
    (mut meshes, mut images, mut materials): (ResMut<Assets<Mesh>>, ResMut<Assets<Image>>, ResMut<Assets<StandardMaterial>>),
    #[cfg(all(feature = "vr", not(target_arch = "wasm32")))] headset: crate::vr::Looker,
) {
    let game = &*game.bypass_change_detection();
    let Some(world) = &game.world else { return };
    if !matches!(stage.get(), Stage::Playing | Stage::Dead) {
        return;
    }
    let Ok((mut camera, projection)) = eye.single_mut() else { return };
    let turn = Quat::from_rotation_y(game.yaw as f32);
    // In a headset the camera is where the head is, on the map here, and it is not for this system to move. The head can turn faster
    // than a list of what is in sight can follow, so then everything is shown and left to the camera to cull.
    #[cfg(all(feature = "vr", not(target_arch = "wasm32")))]
    let head = headset.head(game);
    #[cfg(not(all(feature = "vr", not(target_arch = "wasm32"))))]
    let head: Option<Point> = None;
    let seen = &mut *seen;
    if head.is_none() {
        // The dead lie on the ground.
        let height = if *stage.get() == Stage::Dead { 0.15 } else { 0.5 };
        *camera = Transform::from_translation(spot(game.at) + Vec3::Y * HEIGHT * height).with_rotation(turn);
        let lens = if let Projection::Custom(custom) = projection { custom.get::<Lens>() } else { None };
        let aspect = lens.map_or(4.0 / 3.0, |lens| lens.lens.aspect_ratio.max(4.0 / 3.0));
        seen.sight.look(world, game.at, game.yaw, HALF_HEIGHT * aspect * 1.05);
    }
    let from = head.unwrap_or(game.at);

    // What has come since the last picture.
    let mut new = |things: std::ops::Range<usize>, kind: fn(usize) -> Thing| {
        for index in things {
            commands.spawn((kind(index), Mesh3d(looks.square.clone()), MeshMaterial3d::<StandardMaterial>(Handle::default()), Transform::default(), Visibility::Hidden));
        }
    };
    new(seen.enemies..world.enemies.len(), Thing::Enemy);
    new(seen.items..world.items.len(), Thing::Item);
    new(seen.shots..world.projectiles.len(), Thing::Shot);
    (seen.enemies, seen.items, seen.shots) = (world.enemies.len(), world.items.len(), seen.shots.max(world.projectiles.len()));

    let sight = &seen.sight;
    let in_sight = |from: (i32, i32), to: (i32, i32)| head.is_some() || sight.any(from, to);
    let door_open = &mut seen.door_open;
    // Where there is a figure it is shown or left out as the picture would be, and the picture is not.
    let mut stands = |who: Who, at: Point| {
        let Some(&figure) = standing.0.get(&who) else { return false };
        if let Ok(mut visible) = figures.get_mut(figure) {
            visible.set_if_neq(if in_sight(at.tile(), at.tile()) { Visibility::Inherited } else { Visibility::Hidden });
        }
        true
    };
    for (thing, mesh, mut place, mut visible, mut material) in &mut things {
        let mut flat = |at: Point, page: Option<usize>| {
            let shown = page.filter(|_| in_sight(at.tile(), at.tile()));
            if let Some(page) = shown {
                // Flat pictures are turned as the screen is, or, in a headset, each one to the head.
                let turn = head.map_or(turn, |head| Quat::from_rotation_y((head.x - at.x).atan2(head.z - at.z) as f32));
                let there = Transform::from_translation(spot(at)).with_rotation(turn);
                if *place != there {
                    *place = there;
                }
                let look = looks.page(page, game, &mut images, &mut materials);
                if material.0 != look {
                    material.0 = look;
                }
            }
            shown.is_some()
        };
        let now = match *thing {
            Thing::Block(from, to) => in_sight(from, to),
            Thing::Fixture(index) => world.fixtures.get(index).is_some_and(|fixture| flat(fixture.position, Some(fixture.page))),
            Thing::Item(index) => world.items.get(index).filter(|item| !item.collected).is_some_and(|item| flat(item.position, item.page)),
            Thing::Enemy(index) => world.enemies.get(index).is_some_and(|enemy| {
                let page = enemy.sprite().map(|sprite| sprite.page + if sprite.rotates { view_of(enemy.facing, enemy.position, from) } else { 0 });
                flat(enemy.position, page.filter(|_| !stands(Who::Enemy(enemy.id), enemy.position)))
            }),
            Thing::Rival => game.duel.as_ref().and_then(|duel| duel.figure()).is_some_and(|enemy| {
                let page = enemy.sprite().map(|sprite| sprite.page + if sprite.rotates { view_of(enemy.facing, enemy.position, from) } else { 0 });
                flat(enemy.position, page.filter(|_| !stands(Who::Rival, enemy.position)))
            }),
            Thing::Shot(index) => world.projectiles.get(index).is_some_and(|shot| {
                let page = shot.page.map(|page| if page == ROCKET { page + view_of(Some(shot.direction), shot.position, from) } else { page });
                let drawn = stands(Who::Shot(shot.id), shot.position);
                flat(shot.position, page.filter(|_| !drawn))
            }),
            Thing::Door(index) => world.doors.get(index).is_some_and(|door| {
                let open = door.openness as f32;
                if open < 1.0 && door_open[index] != open && let Some(mut panel) = meshes.get_mut(&mesh.0) {
                    *panel = door_panel(door.vertical, open).mesh();
                    door_open[index] = open;
                }
                open < 1.0 && in_sight(door.tile, door.tile)
            }),
            Thing::Secret(index) => world.pushwalls.get(index).is_some_and(|wall| {
                let there = spot(wall.position);
                if place.translation != there {
                    place.translation = there;
                }
                in_sight(wall.position.tile(), wall.position.tile())
            }),
        };
        visible.set_if_neq(if now { Visibility::Inherited } else { Visibility::Hidden });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opposite_door_faces_are_culled_and_keep_their_uvs_while_sliding() {
        for vertical in [false, true] {
            let closed = door_panel(vertical, 0.0);
            let open = door_panel(vertical, 0.375);
            let axis = if vertical { 2 } else { 0 };
            for (face, positive) in [false, true].into_iter().enumerate() {
                let first = face * 4;
                let u = |panel: &Faces, corner: usize| panel.uvs[first + corner][0];
                let reverse = vertical == positive;
                assert_eq!([u(&closed, 0), u(&closed, 1)], if reverse { [1.0, 0.0] } else { [0.0, 1.0] });
                assert_eq!([u(&open, 0), u(&open, 1)], if reverse { [0.625, 0.0] } else { [0.0, 0.625] });
                let along = |corner: usize| open.places[first + corner][axis];
                assert_eq!([along(0), along(1)], if reverse { [2.0, -0.5] } else { [-0.5, 2.0] });
                let normal = open.normals[first][if vertical { 0 } else { 2 }];
                assert_eq!(normal.signum(), if positive { 1.0 } else { -1.0 });
            }
        }
    }

    #[test]
    fn straight_ahead_is_in_the_middle_of_the_view_above_the_status_bar() {
        let mut lens = Lens::default();
        for (width, height) in [(1280.0, 960.0), (1600.0, 900.0), (800.0, 900.0)] {
            lens.update(width, height);
            let seen = lens.get_clip_from_view();
            // Rows of the 320 x 200 screen, from the top.
            let row = |ahead: f32, up: f32| (1.0 - seen.project_point3(Vec3::new(0.0, up, -ahead)).y) * 100.0;
            for ahead in [1.0, 7.0, 90.0] {
                assert!((row(ahead, 0.0) - 80.0).abs() < 1e-3);
            }
            // As much above as below, and as large as with no bar: 100 rows are `HALF_HEIGHT` of one step.
            assert!((row(1.0, HALF_HEIGHT * 0.8) - 0.0).abs() < 1e-3);
            assert!((row(1.0, -HALF_HEIGHT * 0.8) - 160.0).abs() < 1e-3);
            // What is culled and shadowed is what is seen.
            for (index, corner) in lens.get_frustum_corners(-1.0, -50.0).into_iter().enumerate() {
                let at = seen.project_point3(corner.into());
                let [right, up] = [[1.0, -1.0], [1.0, 1.0], [-1.0, 1.0], [-1.0, -1.0]][index % 4];
                assert!((at.x - right).abs() < 1e-3 && (at.y - up).abs() < 1e-3, "{index}: {at}");
            }
        }
    }

    #[test]
    fn views_go_around_the_actor() {
        let (enemy, south) = (Point::new(5.0, 5.0), Point::new(5.0, 9.0));
        let sees = |x: f64, z: f64| view_of(Some(Point::new(x, z)), enemy, south);
        // To us, to our left, away, to our right.
        assert_eq!([sees(0.0, 1.0), sees(-1.0, 0.0), sees(0.0, -1.0), sees(1.0, 0.0)], [0, 2, 4, 6]);
    }
}
