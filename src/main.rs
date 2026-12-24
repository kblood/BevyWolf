// Logging without bevy_log, so the same code builds for bevy-retro (Amiga, DOS) and for the PC.
macro_rules! wlog_info { ($($t:tt)*) => { eprintln!("INFO  {}", format_args!($($t)*)) }; }
macro_rules! wlog_warn { ($($t:tt)*) => { eprintln!("WARN  {}", format_args!($($t)*)) }; }
macro_rules! wlog_error { ($($t:tt)*) => { eprintln!("ERROR {}", format_args!($($t)*)) }; }

mod shared;
mod loader;
mod world_mesh;
mod player;
mod enemies;
mod combat;
mod doors;
mod items_hud;
mod menu_flow;
mod figures;

use bevy::prelude::*;
use shared::AppState;

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "BevyWolf".into(),
                ..default()
            }),
            ..default()
        }))
        .init_state::<AppState>()
        .add_plugins((
            loader::LoaderPlugin,
            world_mesh::WorldMesh,
            player::Player,
            enemies::Enemies,
            combat::Combat,
            doors::Doors,
            items_hud::ItemsHud,
            menu_flow::MenuFlow,
            figures::FiguresPlugin,
        ))
        .run();
}
