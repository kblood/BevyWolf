//! Voxel figures for the original Wolfenstein 3-D sprites.
//!
//! The VSWAP sprite pages are the reference. Each opaque sprite pixel becomes a
//! column of voxels with the sprite's palette index, so the front view matches the
//! sprite pixel for pixel. Depth is a fixed rounded profile: fullest in the middle
//! columns, thinner towards the edges. The figure faces +Z.

use std::collections::{BTreeSet, HashMap};

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use wolf_core::data::WolfData;
use wolf_core::palette::Palette;

use crate::shared::{Actor, AppState, Textures};
use wolf_core::vswap::PixelPage;

/// Tallest a figure may be, in world units (one tile is 1.0).
pub const FIGURE_HEIGHT_MAX: f32 = 2.3;

/// Voxels along the depth axis. Odd, so the middle layer is centred.
pub const FIGURE_DEPTH: usize = 15;

/// A sprite as voxels.
///
/// Layout matches wolf-core's `VoxelModel`: x fastest, then y, then z.
/// Here y is height (row 0 = bottom, so y is "up"), and z is depth.
/// `index = (z * height + y) * width + x`. Value 0 is empty; otherwise it is a palette index.
///
/// Palette index 0 cannot be stored, because 0 means empty. Sprite pixels that
/// use palette index 0 (black) are stored as the nearest non-zero opaque palette colour.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoxelFigure {
    pub width: usize,
    pub height: usize,
    pub depth: usize,
    pub voxels: Vec<u8>,
}

impl VoxelFigure {
    /// Palette index at (x, y, z), or 0 when outside the figure.
    pub fn at(&self, x: usize, y: usize, z: usize) -> u8 {
        if x >= self.width || y >= self.height || z >= self.depth {
            return 0;
        }
        self.voxels[(z * self.height + y) * self.width + x]
    }

    fn filled(&self, x: i64, y: i64, z: i64) -> bool {
        x >= 0 && y >= 0 && z >= 0 && self.at(x as usize, y as usize, z as usize) != 0
    }
}

/// Turns one sprite page into a voxel figure.
///
/// Sprite rows run top-down. The figure stands on y = 0, so row `r` becomes y = size - 1 - r.
/// The full page is kept (no cropping), so the height of the figure is the height of the page.
pub fn sprite_to_voxels(page: &PixelPage, palette: &Palette) -> VoxelFigure {
    let size = page.size;
    let lookup = palette_lookup(palette);
    let mut voxels = vec![0u8; size * size * FIGURE_DEPTH];
    for row in 0..size {
        let y = size - 1 - row;
        for x in 0..size {
            let pixel = (row * size + x) * 4;
            let Some(rgba) = page.rgba.get(pixel..pixel + 4) else { continue };
            if rgba[3] == 0 {
                continue;
            }
            let rgb = [rgba[0], rgba[1], rgba[2]];
            let index = lookup.get(&rgb).copied().unwrap_or_else(|| nearest_index(palette, rgb));
            let (start, count) = depth_span(x, size);
            for z in start..start + count {
                voxels[(z * size + y) * size + x] = index;
            }
        }
    }
    VoxelFigure { width: size, height: size, depth: FIGURE_DEPTH, voxels }
}

/// Columns in the middle get the full depth. Columns near the edges get less, down to one voxel.
/// The shape is a half-ellipse across the page width.
fn depth_span(x: usize, width: usize) -> (usize, usize) {
    let t = ((x as f32 + 0.5) / width as f32) * 2.0 - 1.0;
    let round = (1.0 - t * t).max(0.0).sqrt();
    let count = ((FIGURE_DEPTH as f32 * round).round() as usize).clamp(1, FIGURE_DEPTH);
    ((FIGURE_DEPTH - count) / 2, count)
}

/// Opaque colours to palette index. Index 0 is skipped, as it means empty in a figure.
/// The first index wins when two entries share a colour.
fn palette_lookup(palette: &Palette) -> HashMap<[u8; 3], u8> {
    let mut map = HashMap::new();
    for (index, color) in palette.iter().enumerate().skip(1).take(255) {
        if color[3] != 0 {
            map.entry([color[0], color[1], color[2]]).or_insert(index as u8);
        }
    }
    map
}

/// Closest opaque non-zero palette index to `rgb` (squared RGB distance).
fn nearest_index(palette: &Palette, rgb: [u8; 3]) -> u8 {
    let distance = |color: &[u8; 4]| -> i32 {
        (0..3)
            .map(|channel| {
                let d = i32::from(color[channel]) - i32::from(rgb[channel]);
                d * d
            })
            .sum()
    };
    palette
        .iter()
        .enumerate()
        .skip(1)
        .take(255)
        .filter(|(_, color)| color[3] != 0)
        .min_by_key(|(_, color)| distance(color))
        .map(|(index, _)| index as u8)
        .unwrap_or(1)
}

/// Each face: outward normal, then its four corners (unit-cube offsets), counter-clockwise seen from outside.
const FACES: [([i64; 3], [[i64; 3]; 4]); 6] = [
    ([1, 0, 0], [[1, 0, 0], [1, 1, 0], [1, 1, 1], [1, 0, 1]]),
    ([-1, 0, 0], [[0, 0, 1], [0, 1, 1], [0, 1, 0], [0, 0, 0]]),
    ([0, 1, 0], [[0, 1, 0], [0, 1, 1], [1, 1, 1], [1, 1, 0]]),
    ([0, -1, 0], [[0, 0, 0], [1, 0, 0], [1, 0, 1], [0, 0, 1]]),
    ([0, 0, 1], [[0, 0, 1], [1, 0, 1], [1, 1, 1], [0, 1, 1]]),
    ([0, 0, -1], [[0, 0, 0], [0, 1, 0], [1, 1, 0], [1, 0, 0]]),
];

/// One merged mesh with only the exposed faces. Vertex colours come from the palette (sRGB / 255).
///
/// The figure is centred on x and z and stands on y = 0. `height_units` is clamped to
/// `FIGURE_HEIGHT_MAX`. Each voxel is a cube of `height_units / height`.
pub fn voxel_figure_mesh(fig: &VoxelFigure, palette: &[[u8; 3]], height_units: f32) -> Mesh {
    let scale = height_units.clamp(0.0, FIGURE_HEIGHT_MAX) / fig.height.max(1) as f32;
    let half_width = fig.width as f32 * 0.5;
    let half_depth = fig.depth as f32 * 0.5;

    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut colors: Vec<[f32; 4]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    for z in 0..fig.depth {
        for y in 0..fig.height {
            for x in 0..fig.width {
                let index = fig.at(x, y, z);
                if index == 0 {
                    continue;
                }
                let rgb = palette.get(usize::from(index)).copied().unwrap_or([255, 0, 255]);
                let color = [f32::from(rgb[0]) / 255.0, f32::from(rgb[1]) / 255.0, f32::from(rgb[2]) / 255.0, 1.0];
                let (vx, vy, vz) = (x as i64, y as i64, z as i64);
                for (normal, corners) in FACES.iter() {
                    if fig.filled(vx + normal[0], vy + normal[1], vz + normal[2]) {
                        continue;
                    }
                    let base = positions.len() as u32;
                    for corner in corners {
                        let px = (vx + corner[0]) as f32 - half_width;
                        let py = (vy + corner[1]) as f32;
                        let pz = (vz + corner[2]) as f32 - half_depth;
                        positions.push([px * scale, py * scale, pz * scale]);
                        normals.push([normal[0] as f32, normal[1] as f32, normal[2] as f32]);
                        colors.push(color);
                    }
                    indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
                }
            }
        }
    }

    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

/// One voxel figure per sprite page used by actors and items, keyed by VSWAP page number.
#[derive(Resource, Default)]
pub struct FigureLibrary {
    figures: HashMap<usize, VoxelFigure>,
}

impl FigureLibrary {
    /// Builds the library from loaded game data. Pages come from the game definition
    /// (actor sprite and animation frames, object pages). Without a definition, every sprite page is used.
    pub fn from_data(data: &WolfData) -> Self {
        let palette = &data.vswap.options.palette;
        let figures = figure_pages(data)
            .into_iter()
            .filter_map(|page| {
                let pixels = data.vswap.page(page)?;
                Some((page, sprite_to_voxels(&pixels, palette)))
            })
            .collect();
        Self { figures }
    }

    /// The figure for a VSWAP sprite page, if that page is used by an actor or item.
    pub fn figure(&self, sprite_index: usize) -> Option<&VoxelFigure> {
        self.figures.get(&sprite_index)
    }

    pub fn len(&self) -> usize {
        self.figures.len()
    }

    pub fn is_empty(&self) -> bool {
        self.figures.is_empty()
    }
}

/// Sprite pages (in the VSWAP sprite range) used by actors and objects, sorted.
fn figure_pages(data: &WolfData) -> Vec<usize> {
    let sprites = data.vswap.sprite_page..data.vswap.sound_page;
    let mut pages: BTreeSet<usize> = BTreeSet::new();
    match &data.definition {
        Some(definition) => {
            for actor in definition.actors.values() {
                pages.extend(actor.sprite_page);
                let frames = actor
                    .walk_frames
                    .iter()
                    .chain(&actor.death_frames)
                    .chain(&actor.attack_frames)
                    .chain(&actor.pain_frames);
                pages.extend(frames.map(|frame| frame.page));
            }
            pages.extend(definition.objects.values().filter_map(|object| object.page));
        }
        None => pages.extend(sprites.clone()),
    }
    pages.into_iter().filter(|page| sprites.contains(page)).collect()
}

/// How figures are drawn. Sprites (the original VSWAP pictures on flat billboards) are the default and the
/// Amiga path. Voxels are for WebXR and are not spawned yet.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum FigureStyle {
    #[default]
    Sprite,
    Voxel,
}

/// Standing-sprite VSWAP page for each actor object code, taken from the game definition.
#[derive(Resource, Default)]
pub struct ActorSprites {
    /// VSWAP page of sprite index 0 (`Textures.sprites[page - sprite_base]`).
    pub sprite_base: usize,
    pub pages: HashMap<u16, usize>,
}

impl ActorSprites {
    pub fn from_data(data: &WolfData) -> Self {
        let mut pages = HashMap::new();
        if let Some(definition) = &data.definition {
            for (&code, object) in &definition.objects {
                let Some(name) = &object.actor else { continue };
                let Some(actor) = definition.actors.get(name) else { continue };
                if let Some(page) = actor.sprite_page {
                    pages.insert(code, page);
                }
            }
        }
        Self { sprite_base: data.vswap.sprite_page, pages }
    }
}

/// Marks an actor that already has its billboard, so it is attached once.
#[derive(Component)]
struct Sprited;

/// The flat quad that shows a sprite. It is a child of the actor and turns to face the camera.
#[derive(Component)]
pub struct Billboard;

fn attach_billboards(
    mut commands: Commands,
    style: Res<FigureStyle>,
    sprites: Res<ActorSprites>,
    textures: Res<Textures>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    actors: Query<(Entity, &Actor), Without<Sprited>>,
) {
    if *style != FigureStyle::Sprite {
        return;
    }
    let quad = meshes.add(Rectangle::new(FIGURE_HEIGHT_MAX, FIGURE_HEIGHT_MAX));
    for (entity, actor) in &actors {
        commands.entity(entity).insert(Sprited);
        let Some(&page) = sprites.pages.get(&actor.code) else { continue };
        let Some(index) = page.checked_sub(sprites.sprite_base) else { continue };
        let Some(image) = textures.sprites.get(index) else { continue };
        let material = materials.add(StandardMaterial {
            base_color_texture: Some(image.clone()),
            alpha_mode: AlphaMode::Mask(0.5),
            unlit: true,
            double_sided: true,
            cull_mode: None,
            ..default()
        });
        // The actor's transform sits at y = 0.5, so the feet are 0.5 below it.
        commands.entity(entity).with_child((
            Billboard,
            Mesh3d(quad.clone()),
            MeshMaterial3d(material),
            Transform::from_xyz(0.0, FIGURE_HEIGHT_MAX * 0.5 - 0.5, 0.0),
        ));
    }
}

fn face_camera(
    style: Res<FigureStyle>,
    camera: Query<&GlobalTransform, With<Camera3d>>,
    mut billboards: Query<&mut Transform, With<Billboard>>,
) {
    if *style != FigureStyle::Sprite {
        return;
    }
    let Ok(camera) = camera.single() else { return };
    let (yaw, _, _) = camera.rotation().to_euler(EulerRot::YXZ);
    for mut transform in &mut billboards {
        transform.rotation = Quat::from_rotation_y(yaw);
    }
}

pub struct FiguresPlugin;

impl Plugin for FiguresPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FigureStyle>()
            .init_resource::<ActorSprites>()
            .add_systems(
                Update,
                (attach_billboards, face_camera).run_if(in_state(AppState::Playing)),
            );
    }
}
