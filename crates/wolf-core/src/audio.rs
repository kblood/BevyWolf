//! AUDIOHED/AUDIOT: AdLib sound effects and IMF music, rendered to samples through the OPL core.

use std::collections::HashMap;

use crate::render;
use crate::reader::Reader;
use crate::{Result, fail};

/// Rate at which AdLib effects and music are rendered; the mixer resamples on playback.
pub const RENDER_RATE: u32 = 22_050;
const IMF_HZ: f64 = 700.0;
const EFFECT_HZ: u32 = 140;
const LONGEST_SONG_SECONDS: u32 = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImfCommand {
    pub register: u8,
    pub value: u8,
    pub delay: u16,
}

/// IMF music: OPL register writes with delays at 700 Hz.
pub fn parse_imf(bytes: &[u8]) -> Result<Vec<ImfCommand>> {
    if bytes.len() < 4 {
        return Ok(Vec::new());
    }
    let declared = usize::from(Reader::new(bytes, 0).u16()?);
    let (start, length) = if declared == 0 { (0, bytes.len()) } else { (2, declared) };
    let Some(packets) = bytes.get(start..start + length).filter(|_| length % 4 == 0) else {
        fail!("IMF track has an invalid packet length.");
    };
    Ok(packets.chunks_exact(4).map(|p| ImfCommand { register: p[0], value: p[1], delay: u16::from_le_bytes([p[2], p[3]]) }).collect())
}

pub fn parse_audio_head(bytes: &[u8], audio_length: usize) -> Result<Vec<usize>> {
    if bytes.len() < 8 || bytes.len() % 4 != 0 {
        fail!("AUDIOHED has invalid offsets.");
    }
    let offsets: Vec<usize> = bytes.chunks_exact(4).map(|o| u32::from_le_bytes([o[0], o[1], o[2], o[3]]) as usize).collect();
    if offsets.iter().any(|offset| *offset > audio_length) || offsets.windows(2).any(|pair| pair[1] < pair[0]) {
        fail!("AUDIOHED contains invalid offsets.");
    }
    Ok(offsets)
}

/// An AdLib effect: one instrument and a frequency byte per 140 Hz tick (0 releases the key).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdlibSound {
    pub priority: u16,
    instrument: [u8; 16],
    block: u8,
    notes: Vec<u8>,
}

pub fn parse_adlib(bytes: &[u8]) -> Result<AdlibSound> {
    let mut reader = Reader::new(bytes, 0);
    let length = reader.u32()? as usize;
    let priority = reader.u16()?;
    let mut instrument = [0; 16];
    instrument.copy_from_slice(reader.take(16)?);
    let block = reader.u8()?;
    let notes = reader.take(length.min(bytes.len() - reader.offset))?.to_vec();
    Ok(AdlibSound { priority, instrument, block, notes })
}

impl AdlibSound {
    /// Renders this sound on a single OPL2 voice (channel 0), using the YM3812 register map.
    /// Playback is resampled by the mixer, as SDL audio streams are; see docs/LICENSING.md, section 7.
    pub fn render(&self) -> Vec<f32> {
        render::render_effect(&self.instrument, self.block, &self.notes, RENDER_RATE, EFFECT_HZ)
    }
}

/// Renders a whole song once, ready to be looped.
pub fn render_song(commands: &[ImfCommand]) -> Vec<f32> {
    let mut song = begin_song(commands);
    while !song.advance(usize::MAX) {}
    song.out
}

/// To render it a piece at a time.
pub fn begin_song(commands: &[ImfCommand]) -> render::SongRender {
    let tuples = commands.iter().map(|c| (c.register, c.value, c.delay)).collect();
    render::SongRender::new(tuples, RENDER_RATE, IMF_HZ, LONGEST_SONG_SECONDS)
}

#[derive(Debug, Clone, Default)]
pub struct AudioLibrary {
    /// Lower-case names, as with every sound and song lookup.
    pub songs: HashMap<String, Vec<ImfCommand>>,
    pub effects: HashMap<String, AdlibSound>,
}

pub fn parse_audio_library(
    head: &[u8],
    audio: &[u8],
    start_music: usize,
    songs: &HashMap<usize, String>,
    start_adlib: Option<usize>,
    effects: &HashMap<usize, String>,
) -> Result<AudioLibrary> {
    let offsets = parse_audio_head(head, audio.len())?;
    let chunk = |index: usize| -> Option<&[u8]> {
        let (start, end) = (*offsets.get(index)?, *offsets.get(index + 1)?);
        (end > start).then(|| &audio[start..end])
    };
    let mut library = AudioLibrary::default();
    for (number, name) in songs {
        if let Some(bytes) = chunk(start_music + number) {
            library.songs.insert(name.to_lowercase(), parse_imf(bytes)?);
        }
    }
    for (number, name) in effects {
        // A missing or odd effect only costs that one sound.
        if let Some(Ok(sound)) = start_adlib.and_then(|start| chunk(start + number)).map(parse_adlib) {
            library.effects.insert(name.to_lowercase(), sound);
        }
    }
    Ok(library)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_type_1_music_commands() {
        let commands = parse_imf(&[8, 0, 0xa0, 0x34, 2, 0, 0xb0, 0x21, 5, 0]).unwrap();
        assert_eq!(commands, [ImfCommand { register: 0xa0, value: 0x34, delay: 2 }, ImfCommand { register: 0xb0, value: 0x21, delay: 5 }]);
    }

    #[test]
    fn splits_audiot_and_names_the_tracks() {
        let head: Vec<u8> = [0u32, 4, 10].iter().flat_map(|offset| offset.to_le_bytes()).collect();
        let audio = [0, 0, 0, 0, 4, 0, 0xa0, 0x40, 1, 0];
        assert_eq!(parse_audio_head(&head, 10).unwrap(), [0, 4, 10]);
        let library = parse_audio_library(&head, &audio, 1, &HashMap::from([(0, "TEST_MUS".into())]), None, &HashMap::new()).unwrap();
        assert_eq!(library.songs["test_mus"], [ImfCommand { register: 0xa0, value: 0x40, delay: 1 }]);
    }

    #[test]
    fn songs_last_as_long_as_their_delays() {
        let commands = vec![ImfCommand { register: 0, value: 0, delay: 7 }; 100];
        assert_eq!(render_song(&commands).len(), RENDER_RATE as usize);
    }
}
