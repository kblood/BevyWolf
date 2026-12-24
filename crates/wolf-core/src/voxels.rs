//! WolfSharp's W3DV voxel atlas, used for the first-person weapons (`VOXELS.W3D`).

use std::collections::HashMap;
use std::io::Read;

use serde::Deserialize;

use crate::reader::Reader;
use crate::{Error, Result, fail};

#[derive(Debug, Clone, PartialEq)]
pub struct VoxelModel {
    pub width: usize,
    pub depth: usize,
    pub height: usize,
    pub anchor: [i64; 3],
    /// Palette indices, x fastest, then y (depth), then z (up). 0 is empty.
    pub voxels: Vec<u8>,
}

impl VoxelModel {
    pub fn at(&self, x: i32, y: i32, z: i32) -> u8 {
        let inside = |value: i32, limit: usize| value >= 0 && (value as usize) < limit;
        if !inside(x, self.width) || !inside(y, self.depth) || !inside(z, self.height) {
            return 0;
        }
        self.voxels[(z as usize * self.depth + y as usize) * self.width + x as usize]
    }
}

#[derive(Debug, Clone)]
pub struct VoxelAtlas {
    /// Keyed by the VSWAP sprite page each model stands in for.
    pub models: HashMap<usize, VoxelModel>,
    pub palette: Vec<[u8; 3]>,
}

#[derive(Deserialize)]
struct Metadata {
    #[serde(rename = "XYZ")]
    xyz: Vec<i64>,
    #[serde(rename = "Sprites")]
    sprites: HashMap<String, usize>,
}

pub fn parse_voxel_atlas(bytes: &[u8], sprite_pages: &HashMap<String, usize>) -> Result<VoxelAtlas> {
    let mut reader = Reader::new(bytes, 0);
    if reader.take(4)? != b"W3DV" {
        fail!("Voxel atlas has invalid W3DV magic.");
    }
    let version = reader.u32()? as usize;
    reader.take(version)?;
    let length = reader.u32()? as usize;
    let mut payload = Vec::new();
    flate2::read::DeflateDecoder::new(reader.take(length)?)
        .read_to_end(&mut payload)
        .map_err(|error| Error(format!("Voxel atlas is damaged: {error}")))?;
    parse_voxel_payload(&payload, sprite_pages)
}

pub fn parse_voxel_payload(payload: &[u8], sprite_pages: &HashMap<String, usize>) -> Result<VoxelAtlas> {
    let mut reader = Reader::new(payload, 0);
    let length = reader.u32()? as usize;
    let metadata: HashMap<String, Metadata> =
        serde_json::from_slice(reader.take(length)?).map_err(|error| Error(format!("Voxel atlas metadata is damaged: {error}")))?;
    let palette = reader.take(768)?.chunks_exact(3).map(|color| [color[0] << 2, color[1] << 2, color[2] << 2]).collect();
    let size = [reader.u32()? as usize, reader.u32()? as usize, reader.u32()? as usize];
    let count = size[0].saturating_mul(size[1]).saturating_mul(size[2]);
    if count == 0 {
        fail!("Voxel atlas dimensions are invalid.");
    }
    let atlas = reader.take(count)?;
    let mut models = HashMap::new();
    for model in metadata.into_values() {
        let Ok(xyz) = <[i64; 9]>::try_from(model.xyz) else { continue };
        let [x, y, z, width, depth, height, anchor @ ..] = xyz;
        let fits = |start: i64, length: i64, limit: usize| start >= 0 && length > 0 && start + length <= limit as i64;
        if !fits(x, width, size[0]) || !fits(y, depth, size[1]) || !fits(z, height, size[2]) {
            continue;
        }
        let mut voxels = Vec::with_capacity((width * depth * height) as usize);
        for level in z..z + height {
            for row in y..y + depth {
                let start = (level as usize * size[1] + row as usize) * size[0] + x as usize;
                voxels.extend_from_slice(&atlas[start..start + width as usize]);
            }
        }
        let parsed = VoxelModel { width: width as usize, depth: depth as usize, height: height as usize, anchor, voxels };
        for (sprite, page) in model.sprites {
            models.insert(sprite_pages.get(&sprite).copied().unwrap_or(page), parsed.clone());
        }
    }
    Ok(VoxelAtlas { models, palette })
}
