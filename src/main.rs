//! Wolfenstein 3-D in Bevy. The rules, the file formats and the sounds are in `wolf-core`; here is what a player sees, hears and
//! presses. The PC uses the Bevy scene, and the Amiga uses an indexed framebuffer.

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
#[cfg(feature = "pc")]
mod duel;
#[cfg(all(feature = "figures", not(target_arch = "wasm32")))]
mod figures;
mod frontend;
mod hud;
mod options;
mod overlay;
mod profile;
#[cfg(any(target_arch = "m68k", all(feature = "pc", not(target_arch = "wasm32"))))]
mod paula_cache;
#[cfg(target_arch = "m68k")]
mod paula;
mod script;
#[cfg(feature = "pc")]
mod sight;
mod sound;
#[cfg(feature = "pc")]
mod view;
#[cfg(all(feature = "vr", not(target_arch = "wasm32")))]
mod vr;
#[cfg(not(feature = "pc"))]
mod native;
#[cfg(target_arch = "wasm32")]
mod web;

#[cfg(feature = "pc")]
use bevy::prelude::*;

fn main() -> impl std::process::Termination {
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
    #[cfg(all(feature = "pc", not(target_arch = "wasm32")))]
    if options.prepare_amiga_audio {
        let folder = options::find(&options.data);
        match paula_cache::prepare(&folder, &data) {
            Ok(()) => return AppExit::Success,
            Err(error) => {
                eprintln!("{error}");
                return AppExit::error();
            }
        }
    }
    #[cfg(feature = "pc")]
    return run(&options, data);
    #[cfg(not(feature = "pc"))]
    return native::run(&options, data);
}

#[cfg(feature = "pc")]
fn run(options: &options::Options, data: wolf_core::data::WolfData) -> AppExit {
    let window = Window { title: "BevyWolf".into(), resolution: (1280, 960).into(), ..default() };
    #[cfg(target_arch = "wasm32")]
    let window = Window { canvas: Some("#game".into()), fit_canvas_to_parent: true, ..window };
    // Unattended browser scripts have no gesture to unlock Web Audio.
    let audio = !cfg!(target_arch = "wasm32") || options.script.is_none();
    #[cfg(all(feature = "vr", not(target_arch = "wasm32")))]
    let real_headset = options.vr == Some(vr::Headset::Real);
    let window = WindowPlugin { primary_window: Some(window), ..default() };
    #[cfg(all(feature = "vr", not(target_arch = "wasm32")))]
    let plugins = if real_headset {
        vr::runtime::plugins(DefaultPlugins.build(), window)
    } else {
        DefaultPlugins.set(window)
    };
    #[cfg(not(all(feature = "vr", not(target_arch = "wasm32"))))]
    let plugins = DefaultPlugins.set(window);
    #[cfg(all(feature = "figures", not(target_arch = "wasm32")))]
    let models = figures::Models::find(options, &data);
    let mut game = game::Game::new(data, options);
    #[cfg(all(feature = "figures", not(target_arch = "wasm32")))]
    {
        game.models = models.is_some();
    }
    if let Some(at) = &options.duel {
        match at.open() {
            Ok(duel) => game.duel = Some(duel),
            Err(error) => {
                eprintln!("The duel cannot be begun: {error}");
                return AppExit::error();
            }
        }
    }
    #[cfg(target_arch = "wasm32")]
    let plugins = if audio { plugins } else { plugins.disable::<bevy::audio::AudioPlugin>() };
    let mut app = App::new();
    // A folder of files must be named before Bevy's own plugins are added.
    #[cfg(all(feature = "figures", not(target_arch = "wasm32")))]
    if let Some(models) = &models {
        models.register(&mut app);
    }
    app.add_plugins(plugins)
        .insert_resource(ClearColor(Color::BLACK))
        .insert_resource(game)
        .add_plugins((game::plugin, view::plugin, overlay::plugin, hud::plugin));
    #[cfg(all(feature = "figures", not(target_arch = "wasm32")))]
    if let Some(models) = models {
        app.add_plugins(figures::FiguresPlugin(models));
    }
    if audio {
        app.add_plugins(sound::plugin);
    }
    #[cfg(all(feature = "vr", not(target_arch = "wasm32")))]
    if let Some(headset) = options.vr {
        app.add_plugins(vr::VrPlugin { headset, scale: options.vr_scale });
    }
    // The other player must hear from this one also when the window is not in front.
    if options.duel.is_some() {
        app.insert_resource(bevy::winit::WinitSettings::continuous());
    }
    if let Some(text) = &options.script {
        script::install(&mut app, text);
    }
    #[cfg(target_arch = "wasm32")]
    app.add_plugins(web::plugin);
    app.run()
}
