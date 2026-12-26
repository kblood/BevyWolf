//! Finds and loads a complete set of game files from any named byte source.

use std::borrow::Cow;
use std::collections::HashMap;

use crate::audio::{AudioLibrary, parse_audio_library};
use crate::builtin;
use crate::definition::{self, GameDefinition};
use crate::gamemap::Maps;
use crate::voxels::{VoxelAtlas, parse_voxel_atlas};
use crate::vga::VgaGraph;
use crate::vswap::{VSwap, VSwapOptions};
use crate::{Error, Result, fail};

/// Files keyed by upper-case name.
#[derive(Debug, Clone, Default)]
pub struct Files(pub HashMap<String, Vec<u8>>);

impl Files {
    pub fn insert(&mut self, name: &str, bytes: Vec<u8>) {
        self.0.insert(name.to_uppercase(), bytes);
    }

    pub fn get(&self, name: &str) -> Option<&[u8]> {
        self.0.get(&name.to_uppercase()).map(Vec::as_slice)
    }

    fn text(&self, name: &str) -> Option<String> {
        self.get(name).map(|bytes| String::from_utf8_lossy(bytes).into_owned())
    }
}

/// A selectable campaign. Several Spear campaigns can share one .SOD extension.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataSet {
    pub extension: String,
    pub definition_file: Option<String>,
    pub label: String,
}

pub struct WolfData {
    /// Identifies the exact files, so saves of different releases never mix.
    pub id: String,
    pub label: String,
    pub extension: String,
    pub maps: Maps,
    pub vswap: VSwap,
    pub definition: Option<GameDefinition>,
    pub audio: AudioLibrary,
    /// Cache identity of the source audio archives, independent of save compatibility.
    pub audio_id: String,
    pub weapons: Option<VoxelAtlas>,
    /// Status bar, title and fonts; empty when the files are missing or of another kind.
    pub graphics: VgaGraph,
}

/// Every extension with MAPHEAD, GAMEMAPS and VSWAP present.
pub fn available_extensions<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut found: HashMap<String, usize> = HashMap::new();
    for name in names {
        let name = name.to_uppercase();
        if let Some((stem, extension)) = name.split_once('.')
            && matches!(stem, "MAPHEAD" | "GAMEMAPS" | "VSWAP")
        {
            *found.entry(extension.to_owned()).or_default() += 1;
        }
    }
    let mut extensions: Vec<String> = found.into_iter().filter(|(_, count)| *count == 3).map(|(extension, _)| extension).collect();
    extensions.sort();
    extensions
}

pub fn available_data_sets(files: &Files) -> Vec<DataSet> {
    let mut sets = Vec::new();
    for extension in available_extensions(files.0.keys().map(String::as_str)) {
        let missions: Vec<&str> = ["M1.XML", "M2.XML", "M3.XML"].into_iter().filter(|name| extension == "SOD" && files.get(name).is_some()).collect();
        if missions.is_empty() {
            sets.push(DataSet { label: game_label(&extension), definition_file: None, extension });
            continue;
        }
        for mission in missions {
            let label = if mission == "M1.XML" { "Spear of Destiny".to_owned() } else { format!("Spear Mission {}", &mission[1..2]) };
            sets.push(DataSet { extension: extension.clone(), definition_file: Some(mission.to_owned()), label });
        }
    }
    sets
}

pub fn load(files: &Files, set: &DataSet) -> Result<WolfData> {
    let vswap = files.get(&format!("VSWAP.{}", set.extension)).map(Cow::Borrowed);
    assemble(files, vswap, set)
}

/// As `load`, for a machine short of memory: the page file becomes part of the result instead of being copied, and
/// everything else read is let go on return.
pub fn load_owned(mut files: Files, set: &DataSet) -> Result<WolfData> {
    let vswap = files.0.remove(&format!("VSWAP.{}", set.extension).to_uppercase()).map(Cow::Owned);
    assemble(&files, vswap, set)
}

fn assemble(files: &Files, vswap: Option<Cow<'_, [u8]>>, set: &DataSet) -> Result<WolfData> {
    let extension = set.extension.to_uppercase();
    let file = |stem: &str| {
        files.get(&format!("{stem}.{extension}")).ok_or_else(|| Error(format!("{stem}.{extension} is missing.")))
    };
    let (map_head, game_maps) = (file("MAPHEAD")?, file("GAMEMAPS")?);
    let vswap = vswap.ok_or_else(|| Error(format!("VSWAP.{extension} is missing.")))?;
    let definition_text = match &set.definition_file {
        Some(name) => Some(files.text(name).ok_or_else(|| Error(format!("{name} is missing.")))?),
        None => definition_names(&extension).iter().find_map(|name| files.text(name)),
    };
    let base_text = definition_text.as_deref().and_then(|text| files.text(&game_attribute(text, "Base")?));
    // The rules of Wolfenstein 3-D itself are built in; a definition file beside the data takes their place.
    let definition = build_definition(definition_text.as_deref(), base_text.as_deref(), &extension)?
        .or_else(|| matches!(extension.as_str(), "WL1" | "WL6").then(|| builtin::wolf3d(&extension, &game_label(&extension))));
    let mut options = VSwapOptions::default();
    if let Some(definition) = &definition {
        options = VSwapOptions {
            palette: definition.palette.clone(),
            wall_palettes: definition.wall_palettes.clone(),
            digital_sounds: definition.digital_sounds.clone(),
            sample_rate: definition.sample_rate,
            sprite_size: definition.sprite_size,
            four_byte_page_lengths: definition.four_byte_page_lengths,
            rle_sprites: definition.rle_sprites,
        };
    }
    let audio_files = definition
        .as_ref()
        .and_then(|definition| definition.audio.as_ref())
        .and_then(|audio| {
            let (head, data) = (files.get(&audio.audio_head)?, files.get(&audio.audio_t)?);
            Some((audio, head, data))
        });
    // Damaged music must not keep anyone from playing.
    let audio = audio_files
        .and_then(|(spec, head, data)| parse_audio_library(head, data, spec.start_music, &spec.songs, spec.start_adlib, &spec.effects).ok())
        .unwrap_or_default();
    let weapons = definition
        .as_ref()
        .filter(|definition| definition.voxel_weapons)
        .and_then(|definition| parse_voxel_atlas(files.get("VOXELS.W3D")?, &definition.sprite_pages).ok());
    let mut graphics = file("VGAHEAD")
        .and_then(|head| VgaGraph::parse(head, file("VGADICT")?, file("VGAGRAPH")?))
        .unwrap_or_default();
    if let Ok(help) = file("HELPART") {
        graphics.set_help(help);
    }
    let texts = [definition_text.unwrap_or_default(), base_text.unwrap_or_default()];
    let audio_id = audio_files.map_or_else(String::new, |(_, head, data)| identity(&extension, [head, data, texts[0].as_bytes(), texts[1].as_bytes()]));
    let id = identity(&extension, [map_head, game_maps, &vswap, texts[0].as_bytes(), texts[1].as_bytes()]);
    Ok(WolfData {
        id,
        label: definition.as_ref().map_or_else(|| game_label(&extension), |definition| definition.name.clone()),
        maps: Maps::parse(map_head, game_maps)?,
        vswap: VSwap::from_vec(vswap.into_owned(), options)?,
        definition,
        audio,
        audio_id,
        weapons,
        graphics,
        extension,
    })
}

/// FNV-1a over all parts; collisions would only mix up local saves.
fn identity<'a>(extension: &str, parts: impl IntoIterator<Item = &'a [u8]>) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for part in parts {
        for byte in part.iter().chain(&(part.len() as u64).to_le_bytes()) {
            hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{extension}-{hash:016x}")
}

/// File names in WolfSharp's catalog for a data extension, in order of preference.
fn definition_names(extension: &str) -> Vec<String> {
    let names: &[&str] = match extension {
        "SOD" => &["SOD.XML", "M1.XML", "M2.XML", "M3.XML"],
        "SD2" => &["SD2.XML", "M2.XML"],
        "SD3" => &["SD3.XML", "M3.XML"],
        _ => return vec![format!("{extension}.XML")],
    };
    names.iter().map(|name| (*name).to_owned()).collect()
}

fn build_definition(text: Option<&str>, base: Option<&str>, extension: &str) -> Result<Option<GameDefinition>> {
    let Some(text) = text else { return Ok(None) };
    if game_attribute(text, "Base").is_some() && base.is_none() {
        fail!("The mission definition needs {}, which is missing.", game_attribute(text, "Base").unwrap_or_default());
    }
    // A mission file holds only a title and a reference to the campaign it is based on.
    let mut definition = definition::parse(base.unwrap_or(text))?;
    if base.is_some() && let Some(name) = game_attribute(text, "Name") {
        definition.name = name;
        definition.extension = extension.to_owned();
    }
    Ok(Some(definition))
}

fn game_attribute(xml: &str, attribute: &str) -> Option<String> {
    let start = xml.find("<Game")?;
    let tag = &xml[start..start + xml[start..].find('>')?];
    let value = &tag[tag.find(&format!(" {attribute}=")).or_else(|| tag.find(&format!("\n{attribute}=")))? + attribute.len() + 2..];
    let quote = value.chars().next().filter(|quote| matches!(quote, '"' | '\''))?;
    value[1..].split_once(quote).map(|(value, _)| value.to_owned())
}

fn game_label(extension: &str) -> String {
    match extension {
        "WL1" => "Wolfenstein 3-D Shareware",
        "WL6" => "Wolfenstein 3-D",
        "SOD" => "Spear of Destiny",
        "SD1" => "Spear Mission 1",
        "SD2" => "Spear Mission 2",
        "SD3" => "Spear Mission 3",
        "N3D" => "Super 3-D Noah's Ark",
        _ => return format!("Wolf3D data ({extension})"),
    }
    .to_owned()
}
