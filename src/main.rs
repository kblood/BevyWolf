//! Wolfenstein 3-D in Bevy. The rules, the file formats and the sounds are in `wolf-core`; here is what a player sees, hears and
//! presses. The same source is built with Bevy itself for the PC and with `bevy-retro` for the Amiga, so it uses only what both have:
//! meshes with textures, one camera and keys. Status bar, weapon and menus are textured faces close before the camera.

// A browser has no standard output; the words go to its console.
#[cfg(target_arch = "wasm32")]
macro_rules! println {
    ($($words:tt)*) => { web_sys::console::log_1(&format!($($words)*).into()) };
}
#[cfg(target_arch = "wasm32")]
macro_rules! eprintln {
    ($($words:tt)*) => { web_sys::console::error_1(&format!($($words)*).into()) };
}

mod game;
mod hud;
mod options;
mod overlay;
mod script;
mod sight;
mod sound;
mod view;
#[cfg(target_arch = "wasm32")]
mod web;

use bevy::prelude::*;

fn main() -> AppExit {
    #[cfg(not(target_arch = "wasm32"))]
    let words = std::env::args().skip(1);
    #[cfg(target_arch = "wasm32")]
    let words = web::words();
    let options = options::Options::from_words(words);
    let data = match options::load_data(&options.data) {
        Ok(data) => data,
        Err(error) => {
            eprintln!("{error}\n\nPut the files of your own copy of Wolfenstein 3-D (MAPHEAD, GAMEMAPS, VSWAP, VGAGRAPH, ...) in the folder \
                `assets` beside the program, or name another one: bevywolf --data <folder>");
            #[cfg(target_arch = "wasm32")]
            wasm_bindgen::throw_str(&error);
            #[cfg(not(target_arch = "wasm32"))]
            std::process::exit(1);
        }
    };
    println!("{}: {} maps, {} pages", data.label, data.maps.len(), data.vswap.sound_page);
    let window = Window { title: "BevyWolf".into(), resolution: options.window.into(), ..default() };
    #[cfg(target_arch = "wasm32")]
    let window = Window { canvas: Some("#game".into()), fit_canvas_to_parent: true, ..window };
    // Unattended browser scripts have no gesture to unlock Web Audio.
    let audio = !cfg!(target_arch = "wasm32") || options.script.is_none();
    let plugins = DefaultPlugins.set(WindowPlugin { primary_window: Some(window), ..default() });
    #[cfg(target_arch = "wasm32")]
    let plugins = if audio { plugins } else { plugins.disable::<bevy::audio::AudioPlugin>() };
    let mut app = App::new();
    app.add_plugins(plugins)
        .insert_resource(ClearColor(Color::BLACK))
        .insert_resource(game::Game::new(data, &options))
        .add_plugins((game::plugin, view::plugin, overlay::plugin, hud::plugin));
    if audio {
        app.add_plugins(sound::plugin);
    }
    if let Some(text) = &options.script {
        script::install(&mut app, text);
    }
    #[cfg(target_arch = "wasm32")]
    app.add_plugins(web::plugin);
    app.run()
}
