//! Sound and music for the SID, from the game's own AdLib effects and IMF tracks. The C64 side is asm/sound.s.
//!
//! An effect is rendered as the sound chip of the PC game would play it (wolf-core's OPL2) and then fitted to one
//! voice of the SID, picture by picture. A track is converted from its register writes: which note sounds on which
//! of the nine channels is known, and three of them are chosen every 50th of a second.

use std::collections::HashMap;
use std::error::Error;

use wolf_core::audio::{ImfCommand, RENDER_RATE, parse_adlib, parse_audio_head, parse_imf};

use crate::chip::{curve, heard};
use crate::rom::{At, Rom};

/// Sounds in the game files, and where the AdLib ones and the music begin among the chunks of AUDIOT.
pub const SOUNDS: usize = 87;
const FIRST_ADLIB: usize = 87;
const FIRST_SONG: usize = 261;
pub const SONGS: usize = 27;
/// IMF ticks in a 50th of a second.
const TICKS: u64 = 14;
const VOICES: usize = 3;

pub struct Sound {
    /// Bank, address (two bytes) and priority of every effect; bank 0: none.
    pub effects: Vec<u8>,
    /// Bank and address of every track.
    pub songs: Vec<u8>,
    pub effect_bytes: usize,
    pub song_bytes: usize,
    /// How many tracks are there.
    pub kept: usize,
}

struct Chunks<'a> {
    head: Vec<usize>,
    data: &'a [u8],
}

impl Chunks<'_> {
    fn get(&self, n: usize) -> Option<&[u8]> {
        let (from, to) = (*self.head.get(n)?, *self.head.get(n + 1)?);
        (to > from).then(|| &self.data[from..to])
    }
}

/// One effect as the orders of asm/sound.s: a byte of how many 50ths (and 64: the pitch follows, 128: wave, envelope
/// and for a pulse its width follow), ended by a nought.
fn effect(samples: Vec<f32>) -> Vec<u8> {
    // At most four seconds.
    let samples: Vec<f32> = samples.into_iter().take(RENDER_RATE as usize * 4).collect();
    let mut curves = heard::hear(&samples, 1);
    let Some(mut ticks) = curves.pop() else { return vec![0] };
    let loud = ticks.iter().fold(0f32, |m, t| m.max(t.level));
    while ticks.last().is_some_and(|t| t.level < loud / 12.0) {
        ticks.pop();
    }
    if ticks.is_empty() {
        return vec![0];
    }
    // A last picture with the gate shut, so that it dies away.
    let mut end = *ticks.last().unwrap();
    end.level = 0.0;
    ticks.extend([end; 2]);
    let mut out = curve::orders(&curve::registers(&ticks)).concat();
    out.push(0);
    out
}

// ---- music ------------------------------------------------------------------

const MODULATOR: [usize; 9] = [0, 1, 2, 8, 9, 10, 16, 17, 18];

#[derive(Clone, Copy, Default)]
struct Channel {
    fnum: u16,
    block: u8,
    key: bool,
    /// A key went down during this 50th.
    struck: bool,
    /// 50ths since the key went down, and since it came up.
    held: u32,
    free: u32,
}

/// What one channel sounds like in one 50th.
#[derive(Clone, Copy)]
struct Tone {
    channel: usize,
    note: u8,
    /// Decibels down from the loudest the chip can.
    quiet: f64,
    instrument: [u8; 4],
    drum: bool,
    struck: bool,
}

const MULTIPLE: [f64; 16] = [0.5, 1., 2., 3., 4., 5., 6., 7., 8., 9., 10., 10., 12., 12., 15., 15.];

/// The SID's paces nearest to a time in milliseconds.
fn pace(times: &[f64; 16], ms: f64) -> u8 {
    (0..16).min_by(|&a, &b| (times[a] / ms).ln().abs().total_cmp(&(times[b] / ms).ln().abs())).unwrap() as u8
}
const ATTACK: [f64; 16] = [2., 8., 16., 24., 38., 56., 68., 80., 100., 250., 500., 800., 1000., 3000., 5000., 8000.];
const FALL: [f64; 16] = [6., 24., 48., 72., 114., 168., 204., 240., 300., 750., 1500., 2400., 3000., 9000., 15000., 24000.];

/// How long the OPL takes from full to silence at a rate, in milliseconds.
fn opl_fall(rate: u8) -> f64 {
    if rate == 0 { 1e9 } else { 39_280.0 / f64::from(1u32 << (rate - 1)) }
}

/// The note, loudness and SID instrument of a channel, or nothing if it is not to be heard.
fn tone(regs: &[u8; 256], number: usize, c: &Channel) -> Option<Tone> {
    if c.fnum == 0 || (!c.key && c.free > 40 && !c.struck) || c.held == u32::MAX {
        return None;
    }
    let m = MODULATOR[number];
    let car = m + 3;
    let (flags, level) = (regs[0x20 + car], regs[0x40 + car] & 63);
    let (ar, dr) = (regs[0x60 + car] >> 4, regs[0x60 + car] & 15);
    let (sl, rr) = (regs[0x80 + car] >> 4, regs[0x80 + car] & 15);
    let holds = flags & 0x20 != 0;
    let feedback = regs[0xc0 + number] >> 1 & 7;
    let added = regs[0xc0 + number] & 1 != 0;
    let (mod_level, mod_multiple) = (regs[0x40 + m] & 63, regs[0x20 + m] & 15);
    let sustain_db = if sl == 15 { 93.0 } else { f64::from(sl) * 3.0 };
    // The envelope, roughly: down to the sustain level, on from there if the voice does not hold.
    let seconds = |ticks: u32| f64::from(ticks) / 50.0;
    let fallen = |rate: u8, t: f64| 96.0 * t * 1000.0 / opl_fall(rate);
    let mut env = fallen(dr, seconds(c.held)).min(sustain_db);
    if !holds && env >= sustain_db {
        env = sustain_db + fallen(rr, (seconds(c.held) - sustain_db * opl_fall(dr) / 96_000.0).max(0.0));
    }
    if !c.key && !c.struck {
        env += fallen(rr, seconds(c.free));
    }
    let base = f64::from(level) * 0.75;
    if base + env > 40.0 {
        return None;
    }
    let hz = f64::from(c.fnum) * 49_716.0 / f64::from(1u32 << (20 - u32::from(c.block)));
    let heard = hz * MULTIPLE[usize::from(flags & 15)];
    // Noise: a modulator fed back hard and driving far, or one many times as high as its carrier.
    let harsh = !added && (mod_level < 14 && feedback >= 6 || mod_level < 10 && mod_multiple >= 7);
    let drum = harsh && (!holds || dr >= 6);
    let note = (12.0 * (heard / 16.351_6).log2()).round().clamp(0.0, 95.0) as u8;
    let loud = 10f64.powf(-base / 20.0);
    let instrument = if drum {
        let fast = pace(&FALL, (opl_fall(dr.max(rr)) / 2.0).clamp(24.0, 750.0));
        [0x80, fast, fast, 0]
    } else {
        let bright = !added && (mod_level < 24 || feedback >= 5);
        let (wave, width) = if bright && feedback >= 4 {
            (0x20, 0)
        } else if bright {
            (0x40, 4)
        } else if !added && mod_level < 36 {
            (0x40, 8)
        } else {
            (0x10, 0)
        };
        let attack = pace(&ATTACK, (opl_fall(ar) / 14.0).clamp(2.0, 3000.0));
        // A triangle sounds softer than the others.
        let most = if wave == 0x10 { 14.0 } else { 10.0 };
        let (decay, sustain) = if holds {
            let s = (most * loud * 10f64.powf(-sustain_db / 20.0)).round().clamp(0.0, 15.0) as u8;
            (pace(&FALL, (opl_fall(dr) * (sustain_db / 96.0).max(0.1)).clamp(6.0, 9000.0)), s.max(u8::from(sl < 8) * 2))
        } else {
            (pace(&FALL, (opl_fall(rr.max(1)) / 2.0).clamp(48.0, 3000.0)), 0)
        };
        let release = pace(&FALL, (opl_fall(rr) / 2.0).clamp(6.0, 3000.0));
        [wave, attack << 4 | decay, sustain << 4 | release, width]
    };
    Some(Tone { channel: number, note, quiet: base + env, instrument, drum, struck: c.struck })
}

/// What each of the three voices is to do in each 50th.
fn voices(commands: &[ImfCommand], continuity: bool) -> Vec<[Option<(u8, [u8; 4], bool)>; VOICES]> {
    let mut regs = [0u8; 256];
    let mut channels = [Channel { held: u32::MAX, ..Channel::default() }; 9];
    let mut out = Vec::new();
    let mut had: [usize; VOICES] = [usize::MAX; VOICES];
    let (mut at, mut next) = (0u64, 0);
    let length: u64 = commands.iter().map(|c| u64::from(c.delay)).sum();
    let frames = length.div_ceil(TICKS).min(50 * 300);
    for frame in 0..frames {
        while next < commands.len() && at < (frame + 1) * TICKS {
            let c = commands[next];
            next += 1;
            at += u64::from(c.delay);
            let r = usize::from(c.register);
            regs[r] = c.value;
            if (0xa0..0xa9).contains(&r) {
                let ch = &mut channels[r - 0xa0];
                ch.fnum = ch.fnum & 0x300 | u16::from(c.value);
            } else if (0xb0..0xb9).contains(&r) {
                let ch = &mut channels[r - 0xb0];
                ch.fnum = ch.fnum & 0xff | u16::from(c.value & 3) << 8;
                ch.block = c.value >> 2 & 7;
                let key = c.value & 0x20 != 0;
                if key && !ch.key {
                    ch.struck = true;
                    ch.held = 0;
                }
                if !key && ch.key {
                    ch.free = 0;
                }
                ch.key = key;
            }
        }
        let tones: Vec<Tone> = (0..9).filter_map(|n| tone(&regs, n, &channels[n])).collect();
        let mut chosen: [Option<Tone>; VOICES] = [None; VOICES];
        let melody: Vec<&Tone> = tones.iter().filter(|t| !t.drum).collect();
        // Whoever had a voice keeps it unless another is clearly ahead.
        let keep = |voice: usize, t: &Tone| {
            if had[voice] != t.channel { 0.0 } else if continuity && voice < 2 { 24.0 } else { 6.0 }
        };
        // The bass, then the tune on top.
        chosen[0] = melody.iter().filter(|t| t.note < 44 || (continuity && had[0] == t.channel)).max_by(|a, b| {
            let score = |t: &Tone| -f64::from(t.note) - t.quiet / 3.0 + keep(0, t);
            score(a).total_cmp(&score(b))
        }).map(|t| **t);
        let taken = |chosen: &[Option<Tone>; VOICES], t: &Tone| chosen.iter().flatten().any(|c| c.channel == t.channel || c.note == t.note);
        let top = |voice: usize, chosen: &[Option<Tone>; VOICES]| {
            melody.iter().filter(|t| !taken(chosen, t)).max_by(|a, b| {
                let score = |t: &Tone| f64::from(t.note) / 2.0 - t.quiet + keep(voice, t);
                score(a).total_cmp(&score(b))
            }).map(|t| **t)
        };
        chosen[1] = top(1, &chosen);
        if continuity && chosen[0].is_none() {
            chosen[0] = top(0, &chosen);
        }
        let hit = tones.iter().filter(|t| t.drum && channels[t.channel].held < 7).min_by(|a, b| a.quiet.total_cmp(&b.quiet)).copied();
        chosen[2] = hit.or_else(|| top(2, &chosen));
        if chosen[0].is_none() {
            chosen[0] = top(0, &chosen);
        }
        let line = std::array::from_fn(|v| {
            chosen[v].map(|t| (t.note, t.instrument, t.struck || had[v] != t.channel && had[v] != usize::MAX))
        });
        for v in 0..VOICES {
            had[v] = chosen[v].map_or(had[v], |t| t.channel);
        }
        out.push(line);
        for c in &mut channels {
            c.struck = false;
            c.held = c.held.saturating_add(1);
            c.free = c.free.saturating_add(1);
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Token {
    Instrument(u8),
    Note(u8, u8),
    Rest(u8),
}

impl Token {
    fn bytes(self, out: &mut Vec<u8>) {
        match self {
            Token::Instrument(i) => out.push(0x80 | i),
            Token::Note(n, d) => out.extend([n, d]),
            Token::Rest(d) => out.push(0x5f + d),
        }
    }
    fn size(self) -> usize {
        if matches!(self, Token::Note(..)) { 2 } else { 1 }
    }
}

const INSTRUMENTS: usize = 32;

fn tokens(line: &[Option<(u8, [u8; 4], bool)>], instruments: &mut Vec<[u8; 4]>) -> Vec<Token> {
    // Runs of the same; a key struck again gets the gate shut for a 50th first.
    let mut runs: Vec<(Option<(u8, u8)>, u32)> = Vec::new();
    for &picture in line {
        let now = picture.map(|(note, wanted, _)| {
            let number = instruments.iter().position(|&i| i == wanted).unwrap_or_else(|| {
                if instruments.len() < INSTRUMENTS {
                    instruments.push(wanted);
                    instruments.len() - 1
                } else {
                    // The nearest of the same wave.
                    (0..INSTRUMENTS)
                        .min_by_key(|&i| {
                            let have = instruments[i];
                            u32::from(have[0] != wanted[0]) * 1000 + u32::from(have[1].abs_diff(wanted[1])) + u32::from(have[2].abs_diff(wanted[2]))
                        })
                        .unwrap()
                }
            });
            (note, number as u8)
        });
        if picture.is_some_and(|p| p.2) && runs.last().is_some_and(|r| r.0.is_some()) {
            let last = runs.last_mut().unwrap();
            last.1 -= 1;
            if last.1 == 0 {
                runs.pop();
            }
            runs.push((None, 1));
            runs.push((now, 1));
        } else if runs.last().is_some_and(|r| r.0 == now) {
            runs.last_mut().unwrap().1 += 1;
        } else {
            runs.push((now, 1));
        }
    }
    let mut out = Vec::new();
    let mut current = u8::MAX;
    for (what, mut length) in runs {
        match what {
            None => {
                while length > 0 {
                    let part = length.min(32);
                    out.push(Token::Rest(part as u8));
                    length -= part;
                }
            }
            Some((note, instrument)) => {
                if instrument != current {
                    out.push(Token::Instrument(instrument));
                    current = instrument;
                }
                while length > 0 {
                    let part = length.min(255);
                    out.push(Token::Note(note, part as u8));
                    length -= part;
                }
            }
        }
    }
    out
}

/// The tokens with what has been said before said by reference: $c0, where (from the start of the track), how many.
/// A passage referred to holds no reference itself.
fn squeezed(tokens: &[Token], start: usize) -> Vec<u8> {
    let mut out = Vec::new();
    // The tokens written out as they are: what, at which byte, with which instrument set before.
    let mut plain: Vec<(Token, usize, u8)> = Vec::new();
    let mut instrument = u8::MAX;
    let mut firsts: HashMap<u8, Vec<usize>> = HashMap::new();
    let key = |t: Token| match t {
        Token::Instrument(i) => i,
        Token::Note(n, _) => 64 + n,
        Token::Rest(d) => 160 + d,
    };
    let mut i = 0;
    while i < tokens.len() {
        let (mut best, mut from, mut size) = (0, 0, 0);
        for &s in firsts.get(&key(tokens[i])).map_or(&[][..], Vec::as_slice) {
            if plain[s].2 != instrument {
                continue;
            }
            let (mut n, mut bytes) = (0, 0);
            while n < 255 && i + n < tokens.len() && s + n < plain.len() && plain[s + n].0 == tokens[i + n]
                && (n == 0 || plain[s + n].1 == plain[s + n - 1].1 + plain[s + n - 1].0.size())
            {
                bytes += tokens[i + n].size();
                n += 1;
            }
            if bytes > size {
                (best, from, size) = (n, plain[s].1, bytes);
            }
        }
        if size > 5 {
            out.extend([0xc0, from as u8, (from >> 8) as u8, best as u8]);
            for t in &tokens[i..i + best] {
                if let Token::Instrument(n) = *t {
                    instrument = n;
                }
            }
            i += best;
        } else {
            let t = tokens[i];
            firsts.entry(key(t)).or_default().push(plain.len());
            plain.push((t, start + out.len(), instrument));
            t.bytes(&mut out);
            if let Token::Instrument(n) = t {
                instrument = n;
            }
            i += 1;
        }
    }
    out.push(0xff);
    out
}

/// A track: how many instruments, four bytes of each (wave, attack and decay, sustain and release, pulse width),
/// where the three voices begin, and their orders.
fn song(commands: &[ImfCommand]) -> Vec<u8> {
    let continuity = std::env::var_os("BEVYWOLF_SID_CONTINUITY").is_some_and(|v| v == "1");
    let pictures = voices(commands, continuity);
    let mut instruments = Vec::new();
    let lines: Vec<Vec<Token>> = (0..VOICES).map(|v| tokens(&pictures.iter().map(|p| p[v]).collect::<Vec<_>>(), &mut instruments)).collect();
    let mut out = vec![instruments.len() as u8];
    out.extend(instruments.concat());
    let offsets = out.len();
    out.extend([0; VOICES * 2]);
    for (v, line) in lines.iter().enumerate() {
        let start = out.len();
        out[offsets + 2 * v] = start as u8;
        out[offsets + 2 * v + 1] = (start >> 8) as u8;
        let bytes = squeezed(line, start);
        out.extend(bytes);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As asm/sound.s reads a voice: references followed, up to the end.
    fn said(blob: &[u8], start: usize) -> Vec<u8> {
        let (mut out, mut at) = (Vec::new(), start);
        let one = |out: &mut Vec<u8>, at: &mut usize| {
            let n = if blob[*at] < 0x60 { 2 } else { 1 };
            out.extend_from_slice(&blob[*at..*at + n]);
            *at += n;
        };
        while blob[at] != 0xff {
            if blob[at] == 0xc0 {
                let mut from = usize::from(blob[at + 1]) | usize::from(blob[at + 2]) << 8;
                for _ in 0..blob[at + 3] {
                    assert_ne!(blob[from], 0xc0, "a reference to a reference");
                    one(&mut out, &mut from);
                }
                at += 4;
            } else {
                one(&mut out, &mut at);
            }
        }
        out
    }

    #[test]
    fn a_squeezed_voice_says_the_same() {
        let bar: Vec<Token> = (0..12).flat_map(|n| [Token::Note(30 + n % 5, 7), Token::Rest(3)]).collect();
        let mut line = vec![Token::Instrument(0)];
        for i in 0..6 {
            line.extend(&bar);
            line.push(Token::Instrument(i % 2));
        }
        let mut plain = Vec::new();
        line.iter().for_each(|t| t.bytes(&mut plain));
        let mut blob = vec![0; 100];
        blob.extend(squeezed(&line, 100));
        assert!(blob.len() - 100 < plain.len());
        assert_eq!(said(&blob, 100), plain);
    }
}

/// Effects and tracks into the cartridge. `order`: the tracks, the most wanted first. Those that would take the data
/// past `limit` bytes are left out, and one of the others plays in their place.
pub fn convert(head: Option<&[u8]>, audio: Option<&[u8]>, rom: &mut Rom, order: &[usize], limit: usize) -> Result<Sound, Box<dyn Error>> {
    let mut sound = Sound { effects: vec![0; SOUNDS * 4], songs: vec![0; SONGS * 3], effect_bytes: 0, song_bytes: 0, kept: 0 };
    let (Some(head), Some(audio)) = (head, audio) else { return Ok(sound) };
    let chunks = Chunks { head: parse_audio_head(head, audio.len())?, data: audio };
    let parsed: Vec<_> = (0..SOUNDS).map(|n| chunks.get(FIRST_ADLIB + n).and_then(|b| parse_adlib(b).ok())).collect();
    // The fitting takes a while: all at once.
    let streams: Vec<Option<(Vec<u8>, u16)>> = std::thread::scope(|s| {
        let work: Vec<_> = parsed.iter().map(|p| s.spawn(move || p.as_ref().map(|p| (effect(p.render()), p.priority)))).collect();
        work.into_iter().map(|w| w.join().expect("an effect")).collect()
    });
    let place = |at: At| [at.bank, at.address as u8, (at.address >> 8) as u8];
    for (n, stream) in streams.iter().enumerate() {
        let Some((bytes, priority)) = stream else { continue };
        let at = rom.whole(bytes);
        sound.effect_bytes += bytes.len();
        sound.effects[n * 4..n * 4 + 3].copy_from_slice(&place(at));
        sound.effects[n * 4 + 3] = (*priority).min(255) as u8;
    }
    let (mut kept, mut left) = (Vec::new(), Vec::new());
    for &n in order {
        let Some(bytes) = chunks.get(FIRST_SONG + n) else { continue };
        let bytes = song(&parse_imf(bytes)?);
        if bytes.len() > crate::rom::BANK {
            return Err(format!("track {n} takes {} bytes, more than a bank", bytes.len()).into());
        }
        // A bank may have to be begun for it, and the tables follow.
        if rom.data.len() + 2 * bytes.len() + 1024 > limit {
            left.push(n);
            continue;
        }
        let at = rom.whole(&bytes);
        sound.song_bytes += bytes.len();
        sound.songs[n * 3..n * 3 + 3].copy_from_slice(&place(at));
        kept.push(n);
    }
    for (i, &n) in left.iter().enumerate() {
        if let Some(&instead) = kept.get(i % kept.len().max(1)) {
            sound.songs.copy_within(instead * 3..instead * 3 + 3, n * 3);
        }
    }
    sound.kept = kept.len();
    Ok(sound)
}
