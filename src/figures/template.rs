//! What all the figures of one model share, read from its file: the scene, the animation graph, what the clips are like and
//! the meshes.
use bevy::animation::AnimationTargetId;
use bevy::gltf::{Gltf, GltfMesh, gltf};
use bevy::prelude::*;

use super::motion::{Clip, MODEL_TILE, Timing, Track, strike_of, turned, upper_body};

/// The mask groups of the two halves of a body.
const UPPER: u32 = 0;
const LOWER: u32 = 1;
/// A bone scaled to less than this is out of sight.
const SHOWN: f32 = 0.5;

/// One run of triangles with one material.
pub struct Part {
    pub mesh: Handle<Mesh>,
    /// Seen through: its cubes are a surface only, and hide nothing behind them.
    pub glass: bool,
    /// Without skin weights no cubes can be made of it, so among cubes it is worn as it is.
    pub rigid: bool,
}

pub struct Template {
    pub scene: Handle<WorldAsset>,
    pub graph: Handle<AnimationGraph>,
    /// The graph's node of each clip, for the upper and for the lower half of the body. A model without a waist has only the
    /// first.
    pub nodes: [[Option<AnimationNodeIndex>; Clip::ALL.len()]; 2],
    pub timing: Timing,
    /// The model is drawn this much smaller, so that the tallest keep their heads under the ceiling.
    pub shrink: f32,
    pub parts: Vec<Part>,
    /// The joints whose cubes are made by themselves: those `Idle` hides by scaling them away (muzzle flashes, blood, a gun
    /// not yet drawn) and the helmet, which comes off. See `voxel::voxelize_apart`.
    pub apart: Vec<u16>,
}

impl Template {
    /// `None` if the file has not all it takes.
    pub fn new(
        gltf: &Gltf,
        files: &Assets<GltfMesh>,
        meshes: &Assets<Mesh>,
        clips: &Assets<AnimationClip>,
        graphs: &mut Assets<AnimationGraph>,
    ) -> Option<Self> {
        let source = gltf.source.as_ref()?;
        let scene = gltf.scenes.first()?.clone();
        let mut parts = Vec::new();
        for file in &gltf.meshes {
            let file = files.get(file)?;
            for primitive in &file.primitives {
                let glass = source
                    .meshes()
                    .nth(file.index)
                    .and_then(|mesh| mesh.primitives().nth(primitive.index))
                    .is_some_and(|primitive| primitive.material().alpha_mode() == gltf::material::AlphaMode::Blend);
                let rigid = !super::cubes::fits(meshes.get(&primitive.mesh)?);
                parts.push(Part { mesh: primitive.mesh.clone(), glass, rigid });
            }
        }
        let apart = apart(source);
        let height = parts.iter().filter_map(|part| meshes.get(&part.mesh)).map(|mesh| super::cubes::height(mesh, &apart));
        let height = height.fold(0.0, f32::max);
        let shrink = if height > MODEL_TILE { MODEL_TILE / height } else { 1.0 };

        // Each half of the body is a group of bones that the clips of the other half leave alone.
        let names: Vec<&str> = source.nodes().map(|node| node.name().unwrap_or_default()).collect();
        let mut parents = vec![None; names.len()];
        for node in source.nodes() {
            for child in node.children() {
                parents[child.index()] = Some(node.index());
            }
        }
        let mut graph = AnimationGraph::new();
        let upper = upper_body(&names, &parents);
        for (bone, upper) in upper.iter().flatten().enumerate() {
            let up = std::iter::successors(Some(bone), |bone| parents[*bone]).take(names.len());
            let mut path: Vec<Name> = up.map(|bone| Name::new(names[bone].to_owned())).collect();
            path.reverse();
            graph.add_target_to_mask_group(AnimationTargetId::from_names(path.iter()), if *upper { UPPER } else { LOWER });
        }
        let stride = source.nodes().find_map(|node| stride(&node)).unwrap_or(0.0);
        let mut timing = Timing::new(stride * shrink / MODEL_TILE, upper.is_some(), strike(source));
        let mut nodes = [[None; Clip::ALL.len()]; 2];
        let root = graph.root;
        for clip in Clip::ALL {
            let Some(handle) = gltf.named_animations.get(clip.track()) else { continue };
            timing.set_length(clip, clips.get(handle)?.duration());
            // A node's mask names the groups it leaves alone.
            if timing.split {
                nodes[0][clip as usize] = Some(graph.add_clip_with_mask(handle.clone(), 1 << LOWER, 1.0, root));
                nodes[1][clip as usize] = Some(graph.add_clip_with_mask(handle.clone(), 1 << UPPER, 1.0, root));
            } else {
                nodes[0][clip as usize] = Some(graph.add_clip(handle.clone(), 1.0, root));
            }
        }
        Some(Self { scene, graph: graphs.add(graph), nodes, timing, shrink, parts, apart })
    }
}

/// Metres travelled in one walk cycle, as the scene's root says in its extras.
fn stride(node: &gltf::Node) -> Option<f32> {
    let extras: serde_json::Value = serde_json::from_str(node.extras().as_ref()?.get()).ok()?;
    Some(extras.get("stride")?.as_f64()? as f32)
}

/// What one channel of an animation does: the keys' times, and either the largest of the three scales or, for a rotation,
/// the angle turned since the first key.
fn keys(source: &gltf::Gltf, channel: &gltf::animation::Channel) -> Option<(Vec<f32>, Vec<f32>)> {
    use gltf::animation::util::ReadOutputs;
    let reader = channel.reader(|buffer| match buffer.source() {
        gltf::buffer::Source::Bin => source.blob.as_deref(),
        gltf::buffer::Source::Uri(_) => None,
    });
    let values = match reader.read_outputs()? {
        ReadOutputs::Scales(scales) => scales.map(|scale| scale.into_iter().fold(0.0, |most: f32, x| most.max(x.abs()))).collect(),
        ReadOutputs::Rotations(rotations) => {
            let all: Vec<[f32; 4]> = rotations.into_f32().collect();
            all.iter().map(|rotation| turned(all[0], *rotation)).collect()
        }
        _ => return None,
    };
    Some((reader.read_inputs()?.collect(), values))
}

/// Seconds into `Attack` at which the blow shows.
fn strike(source: &gltf::Gltf) -> Option<f32> {
    use gltf::animation::Property;
    let attack = source.animations().find(|animation| animation.name() == Some("Attack"))?;
    let tracks: Vec<(&str, Vec<f32>, Vec<f32>)> = attack
        .channels()
        .filter_map(|channel| {
            let bone = channel.target().node().name()?;
            // The jaws are read by how far they open, all else by its size.
            let telling = if bone == "jaw" { Property::Rotation } else { Property::Scale };
            let (times, values) = (channel.target().property() == telling).then(|| keys(source, &channel)).flatten()?;
            Some((bone, times, values))
        })
        .collect();
    strike_of(tracks.iter().map(|(bone, times, values)| Track { bone, times, values }))
}

/// The joints, by their number in the skin, of which the cubes are made by themselves.
fn apart(source: &gltf::Gltf) -> Vec<u16> {
    let Some(skin) = source.skins().next() else { return Vec::new() };
    let resting = source.animations().find(|animation| matches!(animation.name(), Some("Idle" | "Fly")));
    let hidden = |joint: &gltf::Node| {
        let mut channels = resting.iter().flat_map(|animation| animation.channels());
        channels.any(|channel| {
            channel.target().node().index() == joint.index()
                && channel.target().property() == gltf::animation::Property::Scale
                && keys(source, &channel).and_then(|(_, sizes)| sizes.first().copied()).is_some_and(|size| size < SHOWN)
        })
    };
    let joints = skin.joints().enumerate().filter(|(_, joint)| joint.name() == Some("helmet") || hidden(joint));
    joints.map(|(number, _)| number as u16).collect()
}
