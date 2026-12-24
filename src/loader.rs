//! Startup loader: reads a Wolf3D data directory, fills `Level` and `Textures`, then enters `AppState::Menu`.
//!
//! Command line: `--data <dir>` (default `assets` beside the program) and `--map <n>` (default 0).
//! Nothing here is hard-coded map content; every level and texture comes from the files at runtime.
use std::path::{Path, PathBuf};

use bevy::asset::RenderAssetUsages;
use bevy::image::{Image, ImageSampler};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use wolf_core::data::{self, DataSet, Files, WolfData};
use wolf_core::vswap::PixelPage;

use crate::shared::{AppState, Level, Textures};

pub struct LoaderPlugin;

impl Plugin for LoaderPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Level>()
            .init_resource::<Textures>()
            .add_systems(Startup, load_game_data);
    }
}

struct LoadOptions {
    data_dir: PathBuf,
    map: usize,
}

fn parse_args() -> LoadOptions {
    let mut options = LoadOptions {
        // Beside the program, on every machine. Never a build path: that would be in the program.
        data_dir: PathBuf::from("assets"),
        map: 0,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if let Some(value) = arg.strip_prefix("--data=") {
            options.data_dir = PathBuf::from(value);
        } else if arg == "--data" {
            match args.next() {
                Some(value) => options.data_dir = PathBuf::from(value),
                None => wlog_warn!("--data needs a path; keeping {}", options.data_dir.display()),
            }
        } else if let Some(value) = arg.strip_prefix("--map=") {
            options.map = parse_map_number(value);
        } else if arg == "--map" {
            match args.next() {
                Some(value) => options.map = parse_map_number(&value),
                None => wlog_warn!("--map needs a number; using map 0"),
            }
        }
    }
    options
}

fn parse_map_number(value: &str) -> usize {
    value.parse().unwrap_or_else(|_| {
        wlog_warn!("--map value '{value}' is not a number; using map 0");
        0
    })
}

/// Reads every regular file in the directory into a case-insensitive map.
fn read_directory(dir: &Path) -> std::io::Result<Files> {
    let mut files = Files::default();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        files.insert(&name, std::fs::read(entry.path())?);
    }
    Ok(files)
}

fn load_game_data(
    mut level: ResMut<Level>,
    mut textures: ResMut<Textures>,
    mut images: ResMut<Assets<Image>>,
    mut actor_sprites: ResMut<crate::figures::ActorSprites>,
    mut next_state: ResMut<NextState<AppState>>,
) {
    let options = parse_args();
    wlog_info!("Loading Wolf3D data from {}", options.data_dir.display());

    let files = match read_directory(&options.data_dir) {
        Ok(files) => files,
        Err(error) => {
            wlog_error!("Cannot read data directory {}: {error}", options.data_dir.display());
            return;
        }
    };
    let Some(set) = pick_data_set(&files) else {
        wlog_error!("No complete MAPHEAD/GAMEMAPS/VSWAP set found in {}", options.data_dir.display());
        return;
    };
    let wolf = match data::load(&files, &set) {
        Ok(wolf) => wolf,
        Err(error) => {
            wlog_error!("Failed to parse {}: {error}", set.label);
            return;
        }
    };
    wlog_info!("Loaded {} ({} maps)", wolf.label, wolf.maps.len());

    fill_level(&mut level, &wolf, options.map);
    fill_textures(&mut textures, &mut images, &wolf);
    *actor_sprites = crate::figures::ActorSprites::from_data(&wolf);

    next_state.set(AppState::Menu);
}

/// Prefers the retail WL6 set; otherwise takes the first complete set in the directory.
fn pick_data_set(files: &Files) -> Option<DataSet> {
    let sets = data::available_data_sets(files);
    sets.iter()
        .find(|set| set.extension.eq_ignore_ascii_case("WL6"))
        .or_else(|| sets.first())
        .cloned()
}

fn fill_level(level: &mut Level, data: &WolfData, requested: usize) {
    let index = if requested < data.maps.len() {
        requested
    } else {
        wlog_warn!("Map {requested} does not exist ({} maps); using map 0", data.maps.len());
        0
    };
    let Some(map) = data.maps.get(index) else {
        wlog_error!("The data set has no maps");
        return;
    };
    *level = Level {
        name: map.name.clone(),
        width: map.width,
        height: map.depth,
        walls: map.walls.clone(),
        objects: map.objects.clone(),
    };
    wlog_info!("Level {index}: '{}' {}x{}", level.name, level.width, level.height);
}

fn fill_textures(textures: &mut Textures, images: &mut Assets<Image>, data: &WolfData) {
    let vswap = &data.vswap;

    // Wall index == VSWAP page number. Sprite index == VSWAP page - sprite_page.
    // Missing pages get a placeholder so every index stays aligned with the page numbers.
    let walls = (0..vswap.sprite_page)
        .map(|page| page_to_image(images, vswap.page(page)))
        .collect();
    let sprites = (vswap.sprite_page..vswap.sound_page)
        .map(|page| page_to_image(images, vswap.page(page)))
        .collect();

    // HUD graphics are not stored in VSWAP (they live in VGAGRAPH), so this stays empty.
    *textures = Textures { walls, sprites, hud: Vec::new() };
    wlog_info!("Textures: {} walls, {} sprites", textures.walls.len(), textures.sprites.len());
}

fn page_to_image(images: &mut Assets<Image>, page: Option<PixelPage>) -> Handle<Image> {
    let mut image = match page {
        Some(page) => {
            let side = page.size as u32;
            Image::new(
                Extent3d { width: side, height: side, depth_or_array_layers: 1 },
                TextureDimension::D2,
                page.rgba,
                TextureFormat::Rgba8UnormSrgb,
                RenderAssetUsages::default(),
            )
        }
        // Magenta, so a missing page is obvious on screen.
        None => Image::new(
            Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            TextureDimension::D2,
            vec![255, 0, 255, 255],
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        ),
    };
    image.sampler = ImageSampler::nearest();
    images.add(image)
}
