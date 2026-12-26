//! Says of every floor what stands on it and how it can be left, and ends with an error if one has no way out: `floors <data folder>`.
use std::sync::Arc;
use wolf_core::data::{Files, available_data_sets, load};
use wolf_core::rng::Rng;
use wolf_core::world::{ItemKind, World};

fn main() {
    let folder = std::env::args().nth(1).expect("floors <data folder>");
    let mut files = Files::default();
    for entry in std::fs::read_dir(&folder).unwrap().flatten() {
        files.insert(&entry.file_name().to_string_lossy().to_uppercase(), std::fs::read(entry.path()).unwrap());
    }
    let data = load(&files, &available_data_sets(&files)[0]).unwrap();
    let rules = data.definition.map(Arc::new);
    let mut shut = 0;
    for map in data.maps.iter() {
        let world = World::new(map.clone(), 3, rules.clone(), Rng::seeded(1));
        let exits = world.items.iter().filter(|item| matches!(item.kind, ItemKind::Exit(_))).count();
        let bosses: Vec<&str> = world.enemies.iter().filter(|enemy| enemy.profile.victory_delay.is_some()).map(|enemy| enemy.profile.name.as_str()).collect();
        let switches = map.walls.iter().filter(|tile| **tile == 21).count();
        println!("{:2} {:16} enemies {:3} exits {exits} switches {switches} ending with {bosses:?}", map.number, map.name, world.enemies.len());
        shut += usize::from(exits + switches + bosses.len() == 0);
    }
    assert_eq!(shut, 0, "floors without a way out");
}
