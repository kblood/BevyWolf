//! The native game loop presents the indexed picture through the platform's screen backend.
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use bevy_input::{ButtonInput, keyboard::KeyCode};
use retro_platform::{Button, Event, Key, PadButton, Picture, Wanted};
#[cfg(target_arch = "m68k")]
use retro_platform::Machine;
use wolf_core::data::WolfData;
use wolf_core::retro::{HEIGHT, Renderer, VIEW_HEIGHT, Viewport, WIDTH};

use crate::game::{self, Change, Game, Stage};
use crate::hud::Hud;
use crate::options::Options;
use crate::overlay::{CLEAR, Canvas};
use crate::script::{self, Action, Script};

pub fn run(options: &Options, data: WolfData) -> ExitCode {
    match run_game(options, data) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run_game(options: &Options, data: WolfData) -> Result<(), String> {
    let trial = &options.native;
    let begun = Instant::now();
    let mut log = trial.log.as_ref().map(std::fs::File::create).transpose().map_err(|error| error.to_string())?;
    let mut report = |line: &str| {
        println!("{line}");
        if let Some(log) = &mut log {
            let _ = writeln!(log, "{} ms {line}", begun.elapsed().as_millis());
        }
    };
    if trial.bench_opl {
        let commands = data.audio.songs.get("getthem_mus").or_else(|| data.audio.songs.values().next()).ok_or("No IMF track.")?;
        let mut render = wolf_core::audio::begin_song(commands);
        let start = Instant::now();
        render.advance(wolf_core::audio::RENDER_RATE as usize);
        report(&format!("opl_samples={} render_ms={}", render.out.len(), start.elapsed().as_millis()));
        return Ok(());
    }
    #[cfg(target_arch = "m68k")]
    let mut machine = retro_machine::Amiga::default();
    #[cfg(not(target_arch = "m68k"))]
    let mut machine = retro_machine::machine();
    let screen = machine.open(&Wanted {
        title: "BevyWolf".into(),
        width: WIDTH as u16,
        height: HEIGHT as u16,
        card: false,
        blind: trial.check,
    })?;
    if cfg!(target_arch = "m68k") && !trial.check && !screen.name.ends_with(", 8 bits") {
        machine.close();
        return Err(format!(
            "{}: BevyWolf needs a 256-colour screen. On AGA, run SetPatch before starting it.",
            screen.name
        ));
    }
    report(&format!("screen={}", screen.name));

    let mut game = Game::new(data, options);
    let mut script = options.script.as_deref().map(Script::new);
    let mut stage = game::boot(&mut game);
    let mut keys = ButtonInput::default();
    let mut mouse_held = false;
    let mut mouse_strafe = false;
    let mut events = Vec::new();
    #[cfg(target_arch = "m68k")]
    let mut audio = if !trial.check && (trial.frames.is_none() || trial.bench_audio) {
        let assets = crate::options::find(&options.data);
        crate::paula::Player::open(crate::paula_cache::folder(&assets, &game.data), &game.data)
    } else {
        None
    };
    #[cfg(not(target_arch = "m68k"))]
    if trial.bench_audio {
        eprintln!("Paula playback requires the Amiga build.");
    }
    let mut hud = Hud::default();
    let mut canvas = Canvas::default();
    let mut frame = vec![0; WIDTH * HEIGHT];
    let mut renderer = None;
    let mut floor = 0;
    let mut was_scene = false;
    let mut viewport = Viewport::new(game.profile.width, trial.coarse);
    let base_palette = std::array::from_fn(|i| {
        let [r, g, b, _] = game.data.vswap.options.palette.get(i).copied().unwrap_or([0; 4]);
        [r, g, b]
    });
    let mut palette = base_palette;
    let mut tint = (0, false);
    let mut frames = 0;
    let mut measured_from = None;
    let mut elapsed = [Duration::ZERO; 5];
    let mut game_time = Duration::ZERO;
    let timed = trial.frames.is_some() && !trial.check;
    #[cfg(target_arch = "m68k")]
    let mut display_time = [0u64; 4];
    #[cfg(target_arch = "m68k")]
    if timed && trial.bench_display {
        game.sim_timing = Some([0; 4]);
    }
    let mut previous = Instant::now();

    loop {
        let start = Instant::now();
        let delta = if script.is_some() { script::STEP } else { start.duration_since(previous) };
        previous = start;
        game_time += delta;
        keys.clear();
        let (mut mouse_x, mut mouse_y) = (0, 0);
        let mut mouse_click = false;
        machine.events(&mut events);
        for event in events.drain(..) {
            match event {
                Event::Quit => {
                    machine.close();
                    return Ok(());
                }
                Event::Key { key, down } => {
                    let quit =
                        (key == Key::KeyC && keys.pressed(KeyCode::ControlLeft)) || (key == Key::F4 && keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight]));
                    if down && quit {
                        machine.close();
                        return Ok(());
                    }
                    set_key(&mut keys, key_code(key), down);
                }
                Event::Move { x, y } => {
                    mouse_x += x;
                    mouse_y += y;
                }
                Event::Button { button: Button::Left, down } => {
                    mouse_click |= down && !mouse_held;
                    mouse_held = down;
                }
                Event::Button { button: Button::Right, down } => mouse_strafe = down,
                Event::Pad { button, down, .. } => {
                    let key = match button {
                        PadButton::Up => KeyCode::ArrowUp,
                        PadButton::Down => KeyCode::ArrowDown,
                        PadButton::Left => KeyCode::ArrowLeft,
                        PadButton::Right => KeyCode::ArrowRight,
                        PadButton::South => KeyCode::ControlRight,
                        PadButton::East => KeyCode::Space,
                        PadButton::Start => KeyCode::Escape,
                        _ => continue,
                    };
                    set_key(&mut keys, key, down);
                }
                _ => {}
            }
        }
        let sim = timed.then(Instant::now);
        if let Some(script) = &mut script {
            match script::advance(script, &mut game, &mut keys, stage) {
                Action::Wait => {}
                Action::Play => stage = Stage::Playing,
                Action::Exit => break,
                Action::Error => {
                    machine.close();
                    return Err("Script failed.".into());
                }
            }
        }
        let input = game::Input {
            shooting: mouse_held, strafing: mouse_strafe, accept: mouse_click,
            mouse_x: f64::from(mouse_x), mouse_y: f64::from(mouse_y),
        };
        let change = game::advance(&mut game, stage, &keys, input, delta.as_secs_f64());
        let audio_start = timed.then(Instant::now);
        #[cfg(target_arch = "m68k")]
        if let Some(player) = &mut audio {
            player.update(&mut game, stage);
        }
        game.heard.clear();
        let ui = timed.then(Instant::now);
        let dirty = hud.draw(&game, stage, game_time.as_secs_f64(), &mut canvas);
        let scene = stage.scene() && game.world.is_some();
        let hurt = game.pain > 0.0;
        let flash = if hurt { game.pain } else { game.bonus_flash };
        let amount = if scene { (flash.clamp(0.0, 1.0) * 5.0) as u16 } else { 0 };
        let new_palette = tint != (amount, hurt && amount > 0);
        if new_palette {
            tint = (amount, hurt && amount > 0);
            let target = if hurt { [204, 0, 0] } else { [255, 215, 32] };
            palette = if amount == 0 { base_palette } else {
                base_palette.map(|color| std::array::from_fn(|i| ((u16::from(color[i]) * (12 - amount) + target[i] * amount) / 12) as u8))
            };
        }
        let draw = timed.then(Instant::now);
        // Whether the view differs from the one the frame already holds.
        let mut changed = true;
        let picture = if let Some(world) = game.world.as_ref().filter(|_| scene) {
            let resize = viewport.width != game.profile.width;
            if floor != game.floor || resize {
                floor = game.floor;
                viewport = Viewport::new(game.profile.width, trial.coarse);
                renderer = Some(Renderer::new(world, viewport, &game.data.vswap));
            }
            // Anything that may have written into the view means drawing it again.
            let redraw = !was_scene || resize || dirty;
            if !was_scene || resize || (dirty && viewport.width < WIDTH) {
                // In a reduced view, reset any message drawn into the border.
                frame[..VIEW_HEIGHT * WIDTH].fill(0);
            }
            let renderer = renderer.as_mut().expect("level renderer");
            let (weapon, dead) = (game.weapon_page(), stage == Stage::Dead);
            if redraw {
                renderer.draw(world, &game.data.vswap, game.at, game.yaw, weapon, dead, &mut frame);
            } else {
                changed = renderer.draw_if_changed(world, &game.data.vswap, game.at, game.yaw, weapon, dead, &mut frame);
            }
            if dirty || !was_scene {
                frame[VIEW_HEIGHT * WIDTH..].copy_from_slice(&canvas.dots[VIEW_HEIGHT * WIDTH..]);
            }
            let (wide, high) = hud.message_bounds;
            for (dst, src) in frame[..high * WIDTH].chunks_exact_mut(WIDTH).zip(canvas.dots.chunks_exact(WIDTH)) {
                for (to, &from) in dst[..wide].iter_mut().zip(src) {
                    if from != CLEAR {
                        *to = from;
                    }
                }
            }
            &frame
        } else {
            &canvas.dots
        };
        let show = timed.then(Instant::now);
        // The Amiga keeps showing what it was last given; other windows want a picture every time round.
        let needed = changed || !cfg!(target_arch = "m68k");
        if !trial.check && ((scene && needed) || dirty || new_palette || trial.frames.is_some()) {
            let picture = Picture {
                pixels: picture,
                palette: &palette,
                new_palette,
                wait: false,
            };
            #[cfg(target_arch = "m68k")]
            if trial.coarse.0 == 2 {
                // Menu and HUD pixels are always full width. Message text can break
                // the horizontal pairs in the first few rows of the scene.
                machine.doubled_rows(if scene { hud.message_bounds.1..VIEW_HEIGHT } else { 0..0 });
            }
            #[cfg(target_arch = "m68k")]
            if trial.coarse.1 == 2 {
                // With half as many rows the view comes in equal pairs, each converted once. Message
                // text breaks them from the top down.
                let rows = if scene {
                    let below = hud.message_bounds.1.saturating_sub(viewport.top).next_multiple_of(2);
                    viewport.top + below..viewport.top + viewport.height
                } else {
                    0..0
                };
                machine.paired_rows(rows);
            }
            #[cfg(target_arch = "m68k")]
            if timed && trial.bench_display {
                if let Some(timing) = machine.measure_show(&picture, display_clock) && frames != 0 {
                    for (total, sample) in display_time.iter_mut().zip([timing.convert, timing.write, timing.safe, timing.swap]) {
                        *total += u64::from(sample);
                    }
                }
            } else {
                machine.show(&picture);
            }
            #[cfg(not(target_arch = "m68k"))]
            machine.show(&picture);
        }
        if timed && frames == 0 {
            report("first picture shown");
        }
        let end = timed.then(Instant::now);
        if let (Some(sim), Some(audio_start), Some(ui), Some(draw), Some(show), Some(end)) = (sim, audio_start, ui, draw, show, end) {
            if frames == 0 {
                measured_from = Some(end);
                #[cfg(target_arch = "m68k")]
                if let Some(timing) = &mut game.sim_timing {
                    *timing = [0; 4];
                }
            } else {
                elapsed[0] += audio_start.duration_since(sim);
                elapsed[1] += ui.duration_since(audio_start);
                elapsed[2] += draw.duration_since(ui);
                elapsed[3] += show.duration_since(draw);
                elapsed[4] += end.duration_since(show);
            }
        }
        frames += 1;
        was_scene = scene;
        if trial.frames.is_some_and(|count| frames >= count) {
            break;
        }
        match change {
            Change::Stay => {}
            Change::Stage(next) => stage = next,
            Change::Quit => break,
        }
        if !scene && !dirty && trial.frames.is_none() {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    let duration = measured_from.map(|time| time.elapsed());
    #[cfg(target_arch = "m68k")]
    if let Some(player) = audio {
        if timed {
            report(&format!("music_starts={} effects={} music_underruns={}", player.starts, player.effects, player.underruns));
        }
        drop(player);
    }
    machine.close();

    let pixels = if was_scene { &frame } else { &canvas.dots };
    if trial.frames.is_some() {
        report(&format!("pictures={frames}"));
        report(&format!(
            "view={}x{}, coarse={}",
            viewport.width,
            viewport.height,
            if trial.coarse == (1, 1) { "off" } else { "on" }
        ));
        if let Some(duration) = duration {
            let divisor = frames.saturating_sub(1).max(1) as f64;
            let ms = |time: Duration| time.as_secs_f64() * 1000.0 / divisor;
            report(&format!("fps={:.2}", divisor / duration.as_secs_f64().max(0.001)));
            for (label, time) in ["simulation", "audio", "ui", "draw", "show"].into_iter().zip(elapsed) {
                report(&format!("ms_{label}={:.2}", ms(time)));
            }
            report(&format!("ms_loop={:.2}", ms(duration.saturating_sub(elapsed.into_iter().sum::<Duration>()))));
            #[cfg(target_arch = "m68k")]
            if trial.bench_display {
                for (phase, micros) in ["convert", "chip_write", "wait_safe", "swap"].into_iter().zip(display_time) {
                    report(&format!("ms_{phase}={:.2}", micros as f64 / divisor / 1000.0));
                }
                for (phase, micros) in ["explore", "moving", "actors", "pickups"].into_iter().zip(game.sim_timing.unwrap_or_default()) {
                    report(&format!("ms_{phase}={:.2}", micros as f64 / divisor / 1000.0));
                }
            }
        }
        let hash = pixels
            .iter()
            .fold(0x811c_9dc5u32, |hash, &value| (hash ^ u32::from(value)).wrapping_mul(0x0100_0193));
        report(&format!("last_picture={hash:08x}"));
    }
    if let Some(path) = &trial.picture {
        save_bmp(path, pixels, &palette).map_err(|error| format!("{}: {error}", path.display()))?;
    }
    Ok(())
}

#[cfg(target_arch = "m68k")]
pub(crate) fn display_clock() -> u32 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_micros() as u32
}

fn set_key(keys: &mut ButtonInput<KeyCode>, key: KeyCode, down: bool) {
    if down {
        keys.press(key);
    } else {
        keys.release(key);
    }
}

macro_rules! key_codes {
    ($($name:ident)*) => {
        fn key_code(key: Key) -> KeyCode {
            match key { $(Key::$name => KeyCode::$name),* }
        }
    };
}
retro_platform::all_keys!(key_codes);

fn save_bmp(path: &Path, pixels: &[u8], palette: &[[u8; 3]; 256]) -> io::Result<()> {
    let mut file = io::BufWriter::new(std::fs::File::create(path)?);
    let offset = 14 + 40 + 256 * 4;
    file.write_all(b"BM")?;
    for word in [
        (offset + WIDTH * HEIGHT) as u32,
        0,
        offset as u32,
        40,
        WIDTH as u32,
        HEIGHT as u32,
        1 | (8 << 16),
        0,
        (WIDTH * HEIGHT) as u32,
        0,
        0,
        256,
        0,
    ] {
        file.write_all(&word.to_le_bytes())?;
    }
    let colors = palette.map(|[r, g, b]| [b, g, r, 0]);
    file.write_all(colors.as_flattened())?;
    for row in pixels.chunks_exact(WIDTH).rev() {
        file.write_all(row)?;
    }
    file.flush()
}
