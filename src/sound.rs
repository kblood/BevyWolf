//! Shared selection of game audio. PCM comes from VSWAP or the AUDIOT renderer.
#[cfg(feature = "pc")]
use bevy::prelude::*;
#[cfg(any(feature = "pc", target_arch = "m68k"))]
use wolf_core::world::{Cue, Effect};
#[cfg(feature = "pc")]
use wolf_core::world::Event;

#[cfg(feature = "pc")]
use crate::game::Course;
#[cfg(any(feature = "pc", target_arch = "m68k"))]
use crate::game::{Game, Stage};

/// Beyond this many tiles nothing is heard.
#[cfg(any(feature = "pc", target_arch = "m68k"))]
const EARSHOT: f64 = 20.0;

#[cfg(any(feature = "pc", target_arch = "m68k"))]
pub fn song(game: &Game, stage: Stage) -> Option<&str> {
    if !game.profile.music {
        return None;
    }
    let name = match stage {
        Stage::SignOn | Stage::Title | Stage::Credits => "nazi_nor_mus",
        Stage::Scores | Stage::ScoreEntry => "roster_mus",
        Stage::Help if !game.data.graphics.help.is_empty() => "corner_mus",
        Stage::Help => "wonderin_mus",
        Stage::Menu | Stage::Episode | Stage::Skill | Stage::Sound | Stage::Controls | Stage::View | Stage::Save | Stage::Load | Stage::Confirm => "wonderin_mus",
        Stage::Tally => "endlevel_mus",
        Stage::Victory => "victors_mus",
        Stage::Dead => return None,
        Stage::Ready | Stage::Playing => return Some(game.rules.as_ref()?.maps.get(&game.world.as_ref()?.map.number)?.music.as_deref()?),
    };
    Some(name)
}

#[cfg(any(feature = "pc", target_arch = "m68k"))]
pub fn digitized<'a>(data: &'a wolf_core::data::WolfData, name: &str) -> Option<&'a [u8]> {
    let lookup = |name| data.vswap.digital_sound_by_name(name);
    lookup(name).or_else(|| name.starts_with("deathscream").then(|| lookup("deathscream1snd")).flatten())
}

#[cfg(target_arch = "m68k")]
pub fn levels(at: wolf_core::world::Point, yaw: f64, source: Option<wolf_core::world::Point>) -> (u16, u16) {
    let Some(source) = source else { return (58, 58) };
    let offset = at.towards(source);
    let distance = offset.x.hypot(offset.z);
    let f = wolf_core::retro::heading(yaw);
    let right = wolf_core::world::Point::new(-f.z, f.x);
    let pan = (offset.dot(right) / distance.max(1.0)).clamp(-1.0, 1.0);
    let volume = (1.0 - distance / EARSHOT).clamp(0.0, 1.0) * 58.0;
    ((volume * (1.0 - pan.max(0.0))) as u16, (volume * (1.0 + pan.min(0.0))) as u16)
}

#[cfg(feature = "pc")]
pub fn plugin(app: &mut App) {
    app.init_resource::<pc::Sounds>().add_systems(Update, pc::music.after(Course));
    app.add_systems(Update, play.after(Course));
}

/// For cues without a name.
#[cfg(any(feature = "pc", target_arch = "m68k"))]
pub fn name(cue: &Cue) -> &str {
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
#[cfg(feature = "pc")]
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
        switches: (bool, bool),
        song: String,
        coming: Option<Coming>,
    }

    #[derive(Component)]
    pub struct Music;

    #[derive(Component)]
    pub struct EffectVoice;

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

    pub fn play(mut commands: Commands, mut game: ResMut<Game>, mut sounds: ResMut<Sounds>, mut sources: ResMut<Assets<AudioSource>>, playing: Query<Entity, With<EffectVoice>>) {
        let (effects, digital) = (game.profile.effects, game.profile.digitized);
        // What was made for a name depends on the two switches.
        if sounds.switches != (effects, digital) {
            sounds.switches = (effects, digital);
            sounds.made.clear();
        }
        if !effects && !digital {
            game.bypass_change_detection().heard.clear();
            playing.iter().for_each(|entity| commands.entity(entity).despawn());
            return;
        }
        for (name, volume) in heard(game.bypass_change_detection()) {
            let source = sounds.made.entry(name).or_insert_with_key(|name| {
                let vswap = &game.data.vswap;
                let name = name.to_ascii_lowercase();
                let bytes = digitized(&game.data, &name).filter(|_| digital).map(|samples| wav(vswap.options.sample_rate, 8, samples))
                    .or_else(|| game.data.audio.effects.get(&name).filter(|_| effects).map(|sound| chip(&sound.render())));
                if bytes.is_none() && effects && digital {
                    warn!("no sound {name}");
                }
                bytes.map(|bytes| sources.add(AudioSource { bytes: bytes.into() }))
            });
            if let Some(source) = source {
                commands.spawn((AudioPlayer::new(source.clone()), PlaybackSettings::DESPAWN.with_volume(Volume::Linear(volume)), EffectVoice));
            }
        }
    }

    /// The song of the floor.
    pub fn music(
        mut commands: Commands,
        game: Res<Game>,
        stage: Res<State<Stage>>,
        mut sounds: ResMut<Sounds>,
        playing: Query<Entity, With<Music>>,
        mut sources: ResMut<Assets<AudioSource>>,
    ) {
        let selected = super::song(&game, *stage.get()).unwrap_or_default();
        if !sounds.song.eq_ignore_ascii_case(selected) {
            let song = selected.to_ascii_lowercase();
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
