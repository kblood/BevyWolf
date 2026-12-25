//! Sounds and music. On the PC the game's own: digitized where there are such, or else the sound chip's, made in `wolf-core`.
//! An Amiga or a DOS machine gets a short tone from its four voices instead.
use bevy::prelude::*;
use wolf_core::world::{Cue, Effect, Event};

use crate::game::{Course, Game};

/// Beyond this many tiles nothing is heard.
const EARSHOT: f64 = 20.0;

pub fn plugin(app: &mut App) {
    #[cfg(feature = "pc")]
    app.init_resource::<pc::Sounds>().add_systems(Update, pc::music.after(Course));
    app.add_systems(Update, play.after(Course));
}

/// For cues without a name.
fn name(cue: &Cue) -> &str {
    match cue {
        Cue::Named(name) => name,
        Cue::Effect(Effect::Shot) => "ATKPISTOLSND",
        Cue::Effect(Effect::Open) => "OPENDOORSND",
        Cue::Effect(Effect::Locked) => "NOWAYSND",
        Cue::Effect(Effect::Pickup) => "GETAMMOSND",
        Cue::Effect(Effect::Hurt) => "TAKEDAMAGESND",
        Cue::Effect(Effect::Kill) => "DEATHSCREAM1SND",
    }
}

/// What is to be heard now, and how loud.
fn heard(game: &mut Game) -> Vec<(String, f32)> {
    let at = game.at;
    let events = std::mem::take(&mut game.heard);
    let sounds = events.iter().filter_map(|event| if let Event::Sound { cue, at } = event { Some((name(cue), *at)) } else { None });
    let loud = |from: Option<_>| from.map_or(1.0, |from| (1.0 - at.distance(from) / EARSHOT).clamp(0.0, 1.0) as f32);
    sounds.map(|(name, from)| (name.to_owned(), loud(from))).filter(|(_, volume)| *volume > 0.02).collect()
}

#[cfg(feature = "pc")]
use pc::play;

#[cfg(feature = "pc")]
mod pc {
    use super::*;
    use bevy::audio::Volume;
    use std::collections::HashMap;
    #[cfg(not(target_arch = "wasm32"))]
    use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};
    use wolf_core::audio::{ImfCommand, RENDER_RATE};

    /// A song on its way. A few minutes of it take a moment to make, so that happens on the side.
    #[cfg(not(target_arch = "wasm32"))]
    struct Coming(Task<Vec<u8>>);
    #[cfg(not(target_arch = "wasm32"))]
    impl Coming {
        fn new(song: Vec<ImfCommand>) -> Self {
            Self(AsyncComputeTaskPool::get().spawn(async move { chip(&wolf_core::audio::render_song(&song)) }))
        }
        fn done(&mut self) -> Option<Vec<u8>> {
            block_on(poll_once(&mut self.0))
        }
    }

    /// A browser has no side; there a little is made between every two pictures.
    #[cfg(target_arch = "wasm32")]
    struct Coming(wolf_core::render::SongRender);
    #[cfg(target_arch = "wasm32")]
    impl Coming {
        fn new(song: Vec<ImfCommand>) -> Self {
            Self(wolf_core::audio::begin_song(&song))
        }
        fn done(&mut self) -> Option<Vec<u8>> {
            use bevy::platform::time::Instant;
            let start = Instant::now();
            while start.elapsed().as_millis() < 5 {
                if self.0.advance(2_000) {
                    return Some(chip(&self.0.out));
                }
            }
            None
        }
    }

    #[derive(Resource, Default)]
    pub struct Sounds {
        made: HashMap<String, Option<Handle<AudioSource>>>,
        song: String,
        coming: Option<Coming>,
    }

    #[derive(Component)]
    pub struct Music;

    fn wav(rate: u32, bits: u16, data: &[u8]) -> Vec<u8> {
        let each = u32::from(bits / 8);
        let length = data.len() as u32;
        let mut file = Vec::with_capacity(data.len() + 44);
        file.extend(b"RIFF");
        file.extend((36 + length).to_le_bytes());
        file.extend(b"WAVEfmt ");
        file.extend(16u32.to_le_bytes());
        file.extend(1u16.to_le_bytes());
        file.extend(1u16.to_le_bytes());
        file.extend(rate.to_le_bytes());
        file.extend((rate * each).to_le_bytes());
        file.extend((each as u16).to_le_bytes());
        file.extend(bits.to_le_bytes());
        file.extend(b"data");
        file.extend(length.to_le_bytes());
        file.extend(data);
        file
    }

    fn chip(samples: &[f32]) -> Vec<u8> {
        let data: Vec<u8> = samples.iter().flat_map(|sample| ((sample.clamp(-1.0, 1.0) * 32_767.0) as i16).to_le_bytes()).collect();
        wav(RENDER_RATE, 16, &data)
    }

    pub fn play(mut commands: Commands, mut game: ResMut<Game>, mut sounds: ResMut<Sounds>, mut sources: ResMut<Assets<AudioSource>>) {
        for (name, volume) in heard(game.bypass_change_detection()) {
            let source = sounds.made.entry(name).or_insert_with_key(|name| {
                let vswap = &game.data.vswap;
                let known = |name: &str| vswap.digital_sound_by_name(name);
                // The shareware has fewer screams.
                let digitized = known(name).or_else(|| known("DEATHSCREAM1SND").filter(|_| name.starts_with("DEATHSCREAM"))).map(|samples| wav(vswap.options.sample_rate, 8, samples));
                let bytes = digitized.or_else(|| game.data.audio.effects.get(&name.to_lowercase()).map(|sound| chip(&sound.render())));
                if bytes.is_none() {
                    warn!("no sound {name}");
                }
                bytes.map(|bytes| sources.add(AudioSource { bytes: bytes.into() }))
            });
            if let Some(source) = source {
                commands.spawn((AudioPlayer::new(source.clone()), PlaybackSettings::DESPAWN.with_volume(Volume::Linear(volume))));
            }
        }
    }

    /// The song of the floor.
    pub fn music(
        mut commands: Commands,
        game: Res<Game>,
        mut sounds: ResMut<Sounds>,
        playing: Query<Entity, With<Music>>,
        mut sources: ResMut<Assets<AudioSource>>,
    ) {
        let floor = game.world.as_ref().and_then(|world| game.rules.as_ref()?.maps.get(&world.map.number)?.music.clone());
        let song = floor.unwrap_or_else(|| "WONDERIN_MUS".into()).to_lowercase();
        if song != sounds.song {
            playing.iter().for_each(|entity| commands.entity(entity).despawn());
            sounds.coming = game.data.audio.songs.get(&song).cloned().map(Coming::new);
            sounds.song = song;
        }
        if let Some(bytes) = sounds.coming.as_mut().and_then(Coming::done) {
            sounds.coming = None;
            let source = sources.add(AudioSource { bytes: bytes.into() });
            commands.spawn((Music, AudioPlayer::new(source), PlaybackSettings::LOOP.with_volume(Volume::Linear(0.5))));
        }
    }
}

#[cfg(not(feature = "pc"))]
fn play(mut game: ResMut<Game>, mut sound: ResMut<Sound>, mut turn: Local<u8>) {
    for (name, volume) in heard(game.bypass_change_detection()) {
        let has = |part: &str| name.contains(part);
        let (wave, from_hz, to_hz, seconds) = if has("ATK") || has("FIRE") || has("MISSILEHIT") {
            (Wave::Noise, 3000.0, 500.0, 0.2)
        } else if has("DOOR") || has("PUSHWALL") {
            (Wave::Saw, 90.0, 60.0, 0.5)
        } else if has("BONUS") || has("GET") || has("HEALTH") {
            (Wave::Square, 600.0, 1200.0, 0.15)
        } else if has("NOWAY") || has("NOITEM") {
            (Wave::Square, 120.0, 100.0, 0.15)
        } else if has("DAMAGE") || has("DEATH") {
            (Wave::Saw, 400.0, 100.0, 0.4)
        } else {
            (Wave::Saw, 300.0, 200.0, 0.3)
        };
        sound.play(*turn, Beep { wave, from_hz, to_hz, volume: volume * 0.8, seconds });
        *turn = (*turn + 1) % 4;
    }
}
