//! Between Bevy's meshes and [`super::voxel`]: copies a model's triangles out, and makes meshes of the cubes, away from the
//! main thread.
use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};
use bevy::prelude::*;

use super::voxel::{Primitive, voxelize_apart};

/// The side of a cube in a model's metres: some 64 cubes to the height of a wall.
const SIZE: f32 = 0.0365;

/// One primitive of a model, copied out of its mesh, so that another thread can work on it.
pub struct Triangles {
    positions: Vec<[f32; 3]>,
    colours: Vec<[f32; 4]>,
    joints: Vec<[u16; 4]>,
    weights: Vec<[f32; 4]>,
    indices: Vec<u32>,
    glass: bool,
}

impl Triangles {
    /// `None` if the mesh is not a skinned one of triangles.
    pub fn of(mesh: &Mesh, glass: bool) -> Option<Self> {
        let positions = mesh.attribute(Mesh::ATTRIBUTE_POSITION)?.as_float3()?.to_vec();
        let colours = match mesh.attribute(Mesh::ATTRIBUTE_COLOR) {
            Some(VertexAttributeValues::Float32x4(colours)) => colours.clone(),
            Some(VertexAttributeValues::Float32x3(colours)) => colours.iter().map(|[r, g, b]| [*r, *g, *b, 1.0]).collect(),
            _ => Vec::new(),
        };
        let (joints, weights) = skin(mesh)?;
        let indices = mesh.indices()?.iter().map(|index| index as u32).collect();
        Some(Self { positions, colours, joints: joints.to_vec(), weights: weights.to_vec(), indices, glass })
    }
}

/// Whether cubes can be made of the mesh: it takes skin weights, to say which bone each cube goes with.
pub fn fits(mesh: &Mesh) -> bool {
    mesh.indices().is_some() && skin(mesh).is_some()
}

fn skin(mesh: &Mesh) -> Option<(&[[u16; 4]], &[[f32; 4]])> {
    let VertexAttributeValues::Uint16x4(joints) = mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX)? else { return None };
    let VertexAttributeValues::Float32x4(weights) = mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT)? else { return None };
    Some((joints, weights))
}

/// How high the mesh reaches, leaving out what follows a joint in `apart`: a muzzle flash does not make its bearer taller.
pub fn height(mesh: &Mesh, apart: &[u16]) -> f32 {
    let Some(positions) = mesh.attribute(Mesh::ATTRIBUTE_POSITION).and_then(VertexAttributeValues::as_float3) else { return 0.0 };
    let Some((joints, weights)) = skin(mesh) else { return 0.0 };
    let shown = positions.iter().zip(joints.iter().zip(weights)).filter(|(_, (joints, weights))| {
        let most = (1..4).fold(0, |best, i| if weights[i] > weights[best] { i } else { best });
        !apart.contains(&joints[most])
    });
    shown.map(|(position, _)| position[1]).fold(0.0, f32::max)
}

/// The cubes of a model, as one mesh for each of the primitives given; `None` for one of which no face is to be seen.
pub fn make(primitives: &[Option<Triangles>], apart: &[u16]) -> Vec<Option<Mesh>> {
    let given: Vec<Primitive> = primitives
        .iter()
        .enumerate()
        .filter_map(|(material, triangles)| {
            let t = triangles.as_ref()?;
            let (positions, colours, joints, weights, indices) = (&t.positions, &t.colours, &t.joints, &t.weights, &t.indices);
            Some(Primitive { positions, colours, joints, weights, indices, material, surface_only: t.glass })
        })
        .collect();
    let mut made: Vec<Option<Mesh>> = primitives.iter().map(|_| None).collect();
    for part in voxelize_apart(&given, SIZE, apart).parts {
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, part.positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, part.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, part.colours)
            .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_INDEX, VertexAttributeValues::Uint16x4(part.joints))
            .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, part.weights)
            .with_inserted_indices(Indices::U32(part.indices));
        // Without these the bounds would be those of the bind pose, and a fallen body could go unseen.
        if let Err(error) = mesh.generate_skinned_mesh_bounds() {
            warn!("No bounds for the cubes: {error}");
        }
        made[part.material] = Some(mesh);
    }
    made
}
