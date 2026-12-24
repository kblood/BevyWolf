//! Builds the static level geometry (floors, ceilings and walls) when
//! `AppState::Playing` is entered, and removes it again on exit.
//!
//! Coordinates: Wolf tile (x, y) maps to world X = x * TILE, Z = y * TILE.
//! Y is up. Floor sits at Y = 0, ceiling and wall tops at Y = WALL_HEIGHT.
//!
//! Draw-call strategy: floors and ceilings are each one merged mesh with
//! per-vertex colour and one material. Walls are merged into one mesh per
//! wall texture page (the standard material holds exactly one texture), so the
//! draw count is roughly (distinct wall pages used) + 2.
use std::collections::BTreeMap;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use crate::shared::{AppState, Level, Textures, TILE};

/// Walls are one tile high, matching the tile width.
const WALL_HEIGHT: f32 = TILE;

/// Wall tile codes 1..=63 are plain walls. Codes 90..=101 are door tiles.
const FIRST_DOOR_CODE: u16 = 90;
const LAST_DOOR_CODE: u16 = 101;
/// First VSWAP wall page used by door faces (placeholder mapping, see `wall_page`).
const DOOR_PAGE_BASE: usize = 98;

/// Vertex-colour tints. Vertex colours are linear RGB.
/// Faces whose normal is along +/-X are drawn at full brightness and faces
/// whose normal is along +/-Z are darkened, giving the two-tone wall look.
const SHADE_X_FACE: f32 = 1.0;
const SHADE_Z_FACE: f32 = 0.6;
const FLOOR_COLOR: [f32; 4] = [0.13, 0.13, 0.13, 1.0];
const CEILING_COLOR: [f32; 4] = [0.08, 0.08, 0.10, 1.0];

/// Level geometry plugin. Builds on enter to `AppState::Playing`.
pub struct WorldMesh;

impl Plugin for WorldMesh {
    fn build(&self, app: &mut App) {
        app.init_resource::<WorldAssets>()
            .add_systems(OnEnter(AppState::Playing), build_level)
            .add_systems(OnExit(AppState::Playing), release_assets);
    }
}

/// Mesh and material handles created for the current level.
/// Entities are despawned by `DespawnOnExit`; these handles let us free the assets too.
#[derive(Resource, Default)]
struct WorldAssets {
    meshes: Vec<Handle<Mesh>>,
    materials: Vec<Handle<StandardMaterial>>,
}

/// Accumulates triangles for one merged mesh.
#[derive(Default)]
struct Batch {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl Batch {
    /// Adds a quad. `corners` must be in ring order (0-1-2-3). The triangle
    /// winding is chosen so the front face points along `normal`.
    fn quad(&mut self, corners: [Vec3; 4], uvs: [[f32; 2]; 4], normal: Vec3, color: [f32; 4]) {
        let base = self.positions.len() as u32;
        let facing = (corners[1] - corners[0]).cross(corners[2] - corners[0]);
        self.positions.extend(corners.iter().map(|c| c.to_array()));
        self.normals.extend([normal.to_array(); 4]);
        self.uvs.extend_from_slice(&uvs);
        self.colors.extend([color; 4]);
        if facing.dot(normal) >= 0.0 {
            self.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        } else {
            self.indices.extend([base, base + 2, base + 1, base, base + 3, base + 2]);
        }
    }

    /// Adds a vertical wall face between horizontal endpoints `a` and `b` (at Y = 0).
    /// The texture is oriented so it reads correctly from the open side of the face.
    fn wall_face(&mut self, a: Vec3, b: Vec3, normal: Vec3, shade: f32) {
        // Viewer looks along -normal; their right-hand direction is forward x up.
        let right = (-normal).cross(Vec3::Y);
        let (a, b) = if (b - a).dot(right) < 0.0 { (b, a) } else { (a, b) };
        let top = Vec3::Y * WALL_HEIGHT;
        let corners = [a, b, b + top, a + top];
        let uvs = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
        self.quad(corners, uvs, normal, [shade, shade, shade, 1.0]);
    }

    fn into_mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
            .with_inserted_indices(Indices::U32(self.indices))
    }
}

/// Picks the wall texture page for a wall code. Each wall has two pages:
/// the even page for faces seen along X and the odd page for faces seen along Z.
/// Door tiles use a placeholder mapping that starts at `DOOR_PAGE_BASE`.
fn wall_page(code: u16, x_facing: bool) -> usize {
    let side = if x_facing { 0 } else { 1 };
    match code {
        FIRST_DOOR_CODE..=LAST_DOOR_CODE => {
            DOOR_PAGE_BASE + ((code - FIRST_DOOR_CODE) as usize / 2) * 2 + side
        }
        _ => code.saturating_sub(1) as usize * 2 + side,
    }
}

fn build_level(
    mut commands: Commands,
    level: Res<Level>,
    textures: Res<Textures>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut assets: ResMut<WorldAssets>,
) {
    if level.width == 0 || level.height == 0 {
        return;
    }

    let mut floor = Batch::default();
    let mut ceiling = Batch::default();
    let mut walls: BTreeMap<usize, Batch> = BTreeMap::new();

    for y in 0..level.height {
        for x in 0..level.width {
            if level.wall(x as i32, y as i32) != 0 {
                continue;
            }
            let x0 = x as f32 * TILE;
            let z0 = y as f32 * TILE;
            let x1 = x0 + TILE;
            let z1 = z0 + TILE;

            floor.quad(
                [
                    Vec3::new(x0, 0.0, z0),
                    Vec3::new(x0, 0.0, z1),
                    Vec3::new(x1, 0.0, z1),
                    Vec3::new(x1, 0.0, z0),
                ],
                [[0.0; 2]; 4],
                Vec3::Y,
                FLOOR_COLOR,
            );
            ceiling.quad(
                [
                    Vec3::new(x0, WALL_HEIGHT, z0),
                    Vec3::new(x1, WALL_HEIGHT, z0),
                    Vec3::new(x1, WALL_HEIGHT, z1),
                    Vec3::new(x0, WALL_HEIGHT, z1),
                ],
                [[0.0; 2]; 4],
                Vec3::NEG_Y,
                CEILING_COLOR,
            );

            // Each neighbour that is a wall gets a face on the shared boundary,
            // facing into this open tile. The face belongs to the wall's page.
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let code = level.wall(x as i32 + dx, y as i32 + dy);
                if code == 0 {
                    continue;
                }
                let x_facing = dx != 0;
                let page = wall_page(code, x_facing);
                let batch = walls.entry(page).or_default();
                let (a, b, normal, shade) = match (dx, dy) {
                    // Wall at x+1: face on x1, facing -X.
                    (1, 0) => (Vec3::new(x1, 0.0, z0), Vec3::new(x1, 0.0, z1), Vec3::NEG_X, SHADE_X_FACE),
                    // Wall at x-1: face on x0, facing +X.
                    (-1, 0) => (Vec3::new(x0, 0.0, z0), Vec3::new(x0, 0.0, z1), Vec3::X, SHADE_X_FACE),
                    // Wall at y+1 (world +Z): face on z1, facing -Z.
                    (0, 1) => (Vec3::new(x0, 0.0, z1), Vec3::new(x1, 0.0, z1), Vec3::NEG_Z, SHADE_Z_FACE),
                    // Wall at y-1 (world -Z): face on z0, facing +Z.
                    _ => (Vec3::new(x0, 0.0, z0), Vec3::new(x1, 0.0, z0), Vec3::Z, SHADE_Z_FACE),
                };
                batch.wall_face(a, b, normal, shade);
            }
        }
    }

    // Floor and ceiling: one merged mesh each, flat colour via vertex colour.
    for batch in [floor, ceiling] {
        if batch.indices.is_empty() {
            continue;
        }
        let mesh = meshes.add(batch.into_mesh());
        let material = materials.add(StandardMaterial {
            base_color: Color::WHITE,
            unlit: true,
            ..default()
        });
        commands.spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            DespawnOnExit(AppState::Playing),
        ));
        assets.meshes.push(mesh);
        assets.materials.push(material);
    }

    // Walls: one merged mesh per texture page.
    for (page, batch) in walls {
        if batch.indices.is_empty() {
            continue;
        }
        let texture = textures.walls.get(page).cloned();
        let base_color = if texture.is_some() { Color::WHITE } else { Color::srgb(0.5, 0.5, 0.5) };
        let mesh = meshes.add(batch.into_mesh());
        let material = materials.add(StandardMaterial {
            base_color,
            base_color_texture: texture,
            unlit: true,
            ..default()
        });
        commands.spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            DespawnOnExit(AppState::Playing),
        ));
        assets.meshes.push(mesh);
        assets.materials.push(material);
    }
}

/// Frees the mesh and material assets. The entities are despawned by `DespawnOnExit`.
fn release_assets(mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>, mut assets: ResMut<WorldAssets>) {
    for handle in assets.meshes.drain(..) {
        meshes.remove(handle.id());
    }
    for handle in assets.materials.drain(..) {
        materials.remove(handle.id());
    }
}
