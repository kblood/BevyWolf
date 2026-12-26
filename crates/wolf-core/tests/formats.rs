//! The original file formats, on small hand-built files and on the bundled shareware release.

use std::collections::HashMap;
use std::io::Write;
use std::path::Path;

use flate2::Compression;
use flate2::write::DeflateEncoder;
use wolf_core::data::{DataSet, Files, available_data_sets, available_extensions, load};
use wolf_core::gamemap::{carmack_expand, parse_map_head, rlew_expand};
use wolf_core::reader::Reader;
use wolf_core::rng::Rng;
use wolf_core::voxels::parse_voxel_payload;
use wolf_core::vswap::{VSwap, VSwapOptions, decode_sprite, decode_square};
use wolf_core::world::{Event, Point, World};

fn words(values: &[u16]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_le_bytes()).collect()
}

fn longs(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_le_bytes()).collect()
}

fn map_head(offsets: &[u32]) -> Vec<u8> {
    [words(&[0xabcd]), longs(offsets), longs(&[0])].concat()
}

/// One map of a single tile: wall 7 and a player start.
fn game_maps() -> Vec<u8> {
    let mut name = b"Synthetic".to_vec();
    name.resize(20, 0);
    let header = [longs(&[46, 50, 54]), words(&[4, 4, 4, 1, 1]), name].concat();
    [longs(&[0]), header, words(&[2, 7, 2, 19, 2, 0])].concat()
}

/// A single 2×2 wall and no sprites.
fn vswap() -> Vec<u8> {
    [words(&[2, 1, 1]), longs(&[22, 26]), words(&[4, 0]), vec![0; 4], vec![1, 2, 3, 4]].concat()
}

#[test]
fn map_offsets_end_at_zero() {
    assert_eq!(parse_map_head(&map_head(&[42, 99])).unwrap(), [42, 99]);
    assert!(parse_map_head(&[0; 8]).is_err());
}

#[test]
fn rlew_runs_expand() {
    assert_eq!(rlew_expand(&[12, 1, 0xabcd, 3, 7, 2, 3], 6).unwrap(), [1, 7, 7, 7, 2, 3]);
}

#[test]
fn carmack_copies_and_escapes_expand() {
    let encoded = [10, 0, 1, 0, 2, 0, 2, 0xa7, 2, 0, 0xa7, 0x34];
    assert_eq!(carmack_expand(&mut Reader::new(&encoded, 0)).unwrap(), [1, 2, 1, 2, 0xa734]);
}

#[test]
fn walls_are_stored_by_column() {
    let palette = VSwapOptions::default().palette;
    let page = decode_square(&[1, 2, 3, 4], &palette, false).unwrap();
    let colors: Vec<_> = page.rgba.chunks(4).map(|pixel| [pixel[0], pixel[1], pixel[2]]).collect();
    assert_eq!(colors, [[0, 0, 168], [0, 168, 168], [0, 168, 0], [168, 0, 0]]);
    let sprite = decode_square(&[1, 255, 2, 3], &palette, true).unwrap();
    assert_eq!(sprite.rgba[..8], [0, 0, 168, 255, 0, 168, 0, 255]);
    assert_eq!(sprite.rgba[11], 0);
}

#[test]
fn sprites_are_stored_as_posts() {
    let raw = [words(&[0, 0, 7]), vec![1], words(&[2, 0, 0])].concat();
    let page = decode_sprite(&raw, 2, &VSwapOptions::default().palette).unwrap();
    assert_eq!(page.rgba[..4], [0, 0, 168, 255]);
    assert_eq!(page.rgba[7], 0);
}

#[test]
fn vswap_variants_and_sounds() {
    let night = vec![[0, 0, 0, 255], [12, 34, 56, 255]];
    let flat = [words(&[2, 1, 1]), longs(&[22, 26]), words(&[4, 0, 0, 0]), vec![1; 4]].concat();
    let options = VSwapOptions { wall_palettes: HashMap::from([(0, night)]), ..VSwapOptions::default() };
    assert_eq!(VSwap::parse(&flat, options).unwrap().page(0).unwrap().rgba[..4], [12, 34, 56, 255]);

    let wide = [words(&[2, 1, 1]), longs(&[22, 26, 4, 0]), vec![1, 2, 3, 4]].concat();
    let options = VSwapOptions { four_byte_page_lengths: true, ..VSwapOptions::default() };
    assert_eq!(VSwap::parse(&wide, options).unwrap().page(0).unwrap().size, 2);

    let talking = [words(&[3, 1, 1]), longs(&[24, 28, 31]), words(&[4, 3, 8]), vec![1, 2, 3, 4, 128, 129, 127], words(&[0, 3, 0, 0])].concat();
    let options = VSwapOptions { digital_sounds: HashMap::from([("sample".into(), 0)]), sample_rate: 11111, ..VSwapOptions::default() };
    let vswap = VSwap::parse(&talking, options).unwrap();
    assert_eq!(vswap.digital_sound_by_name("SAMPLE").unwrap(), [128, 129, 127]);
}

fn voxel_payload(metadata: &str, size: [u32; 3], voxels: &[u8]) -> Vec<u8> {
    [longs(&[metadata.len() as u32]), metadata.as_bytes().to_vec(), vec![0; 768], longs(&size), voxels.to_vec()].concat()
}

#[test]
fn voxel_models_are_found_by_sprite_name() {
    let metadata = r#"{"guard":{"XYZ":[1,0,0,2,1,1,1,0,0],"Sprites":{"SPR_GUARD":156}}}"#;
    let atlas = parse_voxel_payload(&voxel_payload(metadata, [3, 1, 1], &[0, 4, 5]), &HashMap::from([("SPR_GUARD".into(), 222)])).unwrap();
    let model = &atlas.models[&222];
    assert_eq!((model.width, model.depth, model.height, &model.voxels[..]), (2, 1, 1, &[4, 5][..]));
}

#[test]
fn only_complete_games_are_offered() {
    let names = ["maphead.wl6", "GAMEMAPS.WL6", "VSWAP.WL6", "MAPHEAD.WL1", "GAMEMAPS.WL1", "VSWAP.WL1", "VSWAP.SOD", "README.TXT"];
    assert_eq!(available_extensions(names), ["WL1", "WL6"]);
}

fn mission(title: &str) -> Files {
    let base = r#"<Game Name="Base Spear" Extension="SOD"><VSwap Sqrt="2" RleSprites="false"><WallPlane MaxWallTiles="40" /></VSwap></Game>"#;
    let mut files = Files::default();
    files.insert("maphead.sod", map_head(&[4]));
    files.insert("GAMEMAPS.SOD", game_maps());
    files.insert("VSWAP.SOD", vswap());
    files.insert("M1.XML", base.into());
    files.insert("M2.XML", format!(r#"<Game Name="{title}" Base="M1.XML" />"#).into());
    files
}

#[test]
fn missions_inherit_from_their_campaign() {
    let files = mission("Mission Two");
    let sets = available_data_sets(&files);
    let set = |file: &str, label: &str| DataSet { extension: "SOD".into(), definition_file: Some(file.into()), label: label.into() };
    assert_eq!(sets, [set("M1.XML", "Spear of Destiny"), set("M2.XML", "Spear Mission 2")]);
    let data = load(&files, &sets[1]).unwrap();
    let definition = data.definition.as_ref().unwrap();
    assert_eq!((data.label.as_str(), definition.name.as_str(), definition.max_wall_tiles), ("Mission Two", "Mission Two", 40));
    let first = data.maps.get(0).unwrap();
    assert_eq!((first.name.as_str(), &first.walls[..]), ("Synthetic", &[7][..]));
    assert_eq!(data.vswap.page(0).unwrap().size, 2);
    assert!(data.weapons.is_none());

    // Saves are kept apart by content, not only by extension.
    assert_eq!(load(&files, &sets[1]).unwrap().id, data.id);
    assert_ne!(load(&mission("Another"), &sets[1]).unwrap().id, data.id);
    assert_ne!(load(&files, &sets[0]).unwrap().id, data.id);
}

#[test]
fn voxel_weapons_load_only_where_authored() {
    let payload = voxel_payload(r#"{"pistol":{"XYZ":[0,0,0,1,1,1,0,0,0],"Sprites":{"SPR_PISTOLREADY":999}}}"#, [1, 1, 1], &[5]);
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(&payload).unwrap();
    let compressed = encoder.finish().unwrap();
    let atlas = [b"W3DV".to_vec(), longs(&[1]), b"1".to_vec(), longs(&[compressed.len() as u32]), compressed].concat();
    for authored in [true, false] {
        let mut files = Files::default();
        files.insert("MAPHEAD.WL6", map_head(&[4]));
        files.insert("GAMEMAPS.WL6", game_maps());
        files.insert("VSWAP.WL6", vswap());
        files.insert("VOXELS.W3D", atlas.clone());
        let sprites = r#"<Sprites><Sprite Name="SPR_PISTOLREADY" Page="1" /></Sprites>"#;
        files.insert("WL6.XML", format!(r#"<Game Name="Test" Extension="WL6"><VSwap Sqrt="2" VoxelWeapons="{authored}">{sprites}</VSwap></Game>"#).into());
        let data = load(&files, &available_data_sets(&files)[0]).unwrap();
        assert_eq!(data.weapons.is_some_and(|weapons| weapons.models.contains_key(&1)), authored);
    }
}

/// The freely distributable first episode ships with the game, so it must load completely.
#[test]
fn the_shareware_release_is_playable() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/data");
    if !folder.is_dir() {
        // Shareware data is not in the repository. Put it in `assets/data` to run this test.
        eprintln!("skipped: no shareware data in {}", folder.display());
        return;
    }
    let mut files = Files::default();
    for entry in std::fs::read_dir(folder).unwrap().map(Result::unwrap) {
        files.insert(&entry.file_name().to_string_lossy(), std::fs::read(entry.path()).unwrap());
    }
    let data = load(&files, &available_data_sets(&files)[0]).unwrap();
    assert_eq!((data.extension.as_str(), data.maps.len()), ("WL1", 10));
    let definition = std::sync::Arc::new(data.definition.unwrap());
    let guard = &definition.actors["guard"];
    assert!(guard.rotates && guard.walk_frames.len() >= 4 && guard.death_frames.len() == 4 && guard.pain_frames.len() == 2);
    assert!(data.weapons.is_some_and(|weapons| weapons.models.len() >= 4));
    assert!(data.audio.songs.contains_key("getthem_mus"));
    for sound in ["getkeysnd", "dogattacksnd", "leveldonesnd"] {
        assert!(data.audio.effects.contains_key(sound), "{sound}");
    }
    for map in data.maps.iter() {
        let number = map.number;
        let mut world = World::new(map, 3, Some(definition.clone()), Rng::seeded(7));
        assert!(!world.enemies.is_empty() && !world.doors.is_empty(), "map {number}");
        for page in world.fixtures.iter().map(|fixture| fixture.page).chain(world.enemies.iter().filter_map(|enemy| enemy.sprite()).map(|sprite| sprite.page)) {
            assert!(data.vswap.page(page).is_some(), "map {number}, page {page}");
        }
        let start = world.spawn.position;
        assert!(world.player_fits(start), "map {number}");
        // Nobody wakes up staring at a wall: there is always open floor or a door ahead.
        let ahead = start.along(Point::new(-world.spawn.yaw.sin(), -world.spawn.yaw.cos()), 1.0);
        assert!(!world.is_wall(ahead.x as i32, ahead.z as i32), "map {number}");
        for _ in 0..200 {
            world.update(1.0 / 60.0, start);
        }
        assert!(!world.events.contains(&Event::LevelComplete(None)));
    }
}
