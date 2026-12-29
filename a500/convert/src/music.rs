//! The songs of the user's game, written for an FM chip, turned into notes for Paula's four voices.
//!
//! Every instrument a song sets up is played once through the game's own FM chip code: one stretch of its wave is
//! kept as a loop (in five lengths, so that high notes stay within Paula's fastest rate) and its loudness over time as
//! a short table. A song becomes a list of notes; the voices are given to the busiest parts first, so that a player
//! with only two voices free still has the parts that matter.

use std::collections::HashMap;

use wolf_core::audio::ImfCommand;
use wolf_core::opl::OplChip;

/// The registers of an instrument: five for each operator, and how the two are joined.
type Instrument = [u8; 11];

const PAULA_CLOCK: f64 = 3_546_895.0;
/// Samples in one period of the longest wave.
const LONGEST: usize = 128;
/// Levels of the loudness table, one for every second tick of 50 a second.
const LEVELS: usize = 32;
const SLOTS: [u8; 9] = [0, 1, 2, 8, 9, 10, 16, 17, 18];

fn frequency(fnum: u16, block: u8) -> f64 {
    f64::from(fnum) * 49_716.0 / f64::from(1u32 << (20 - u32::from(block)))
}

struct Note {
    from: u32,
    to: u32,
    channel: usize,
    frequency: f64,
    instrument: usize,
    volume: f64,
}

/// The notes of a song, in ticks of 50 a second.
fn notes(commands: &[ImfCommand], instruments: &mut Vec<Instrument>, known: &mut HashMap<Instrument, usize>) -> (Vec<Note>, u32) {
    let mut registers = [0u8; 256];
    let mut notes = Vec::new();
    let mut open: [Option<Note>; 9] = Default::default();
    let mut time = 0u64;
    let ticks = |time: u64| (time * 50 / 700) as u32;
    for command in commands {
        let (register, value) = (command.register, command.value);
        registers[usize::from(register)] = value;
        if (0xb0..0xb9).contains(&register) {
            let channel = usize::from(register - 0xb0);
            let on = value & 0x20 != 0;
            // A repeated key-on closes the previous note too.
            if let Some(mut note) = open[channel].take() {
                note.to = ticks(time);
                notes.push(note);
            }
            if on {
                let m = usize::from(SLOTS[channel]);
                let c = m + 3;
                let r = |base: usize| registers[base];
                let instrument = [
                    r(0x20 + m),
                    r(0x40 + m),
                    r(0x60 + m),
                    r(0x80 + m),
                    r(0xe0 + m),
                    r(0x20 + c),
                    r(0x40 + c),
                    r(0x60 + c),
                    r(0x80 + c),
                    r(0xe0 + c),
                    r(0xc0 + channel),
                ];
                let number = *known.entry(instrument).or_insert_with(|| {
                    instruments.push(instrument);
                    instruments.len() - 1
                });
                let fnum = u16::from(registers[0xa0 + channel]) | u16::from(value & 3) << 8;
                open[channel] = Some(Note {
                    from: ticks(time),
                    to: 0,
                    channel,
                    frequency: frequency(fnum, value >> 2 & 7),
                    instrument: number,
                    // Carrier TL occupies bits 0..5. Bits 6..7 control key scaling.
                    volume: 10f64.powf(-0.75 * f64::from(instrument[6] & 63) / 20.0),
                });
            }
        }
        time += u64::from(command.delay);
    }
    let end = ticks(time).max(1);
    for note in open.into_iter().flatten() {
        notes.push(Note { to: end, ..note });
    }
    notes.retain(|n| n.frequency > 20.0);
    (notes, end)
}

struct Voice {
    wave: Vec<u8>,
    levels: [f64; LEVELS],
    release: u8,
}

/// Plays one instrument and keeps its wave and its loudness.
// Windowed sinc low-pass before reducing the sample rate. Instrument loops wrap,
// while one-shot sounds stop at the edge. All filtering happens on the host.
pub fn reduce(input: &[f32], count: usize, cyclic: bool) -> Vec<f32> {
    use std::f64::consts::PI;
    let stride = input.len() as f64 / count as f64;
    let radius = 8.0 * stride;
    (0..count).map(|i| {
        let centre = (i as f64 + 0.5) * stride - 0.5;
        let (mut sum, mut weight) = (0.0, 0.0);
        for j in (centre - radius).ceil() as isize..=(centre + radius).floor() as isize {
            let at = if cyclic { j.rem_euclid(input.len() as isize) } else { j };
            let Some(&v) = input.get(at as usize) else { continue };
            let angle = PI * (j as f64 - centre) / stride;
            let x = 0.90 * angle;
            let w = if x.abs() < 1e-10 { 1.0 } else { x.sin() / x } * (1.0 + (angle / 8.0).cos());
            sum += f64::from(v) * w;
            weight += w;
        }
        (sum / weight) as f32
    }).collect()
}

fn play(instrument: &Instrument) -> Voice {
    let tone = frequency(0x200, 3);
    let rate = (tone * LONGEST as f64).round() as u32;
    let mut chip = OplChip::new(rate);
    chip.write(0x01, 0x20);
    let registers = [0x20, 0x40, 0x60, 0x80, 0xe0, 0x23, 0x43, 0x63, 0x83, 0xe3, 0xc0];
    for (register, &value) in registers.into_iter().zip(instrument) {
        chip.write(register, value);
    }
    chip.write(0xa0, 0x00);
    chip.write(0xb0, 0x20 | 3 << 2 | 2);
    let window = rate as usize / 25;
    let held: Vec<f32> = (0..window * LEVELS).map(|_| chip.sample()).collect();
    let loud = |w: &[f32]| (w.iter().map(|&s| f64::from(s) * f64::from(s)).sum::<f64>() / w.len() as f64).sqrt();
    let mut levels = [0.0; LEVELS];
    for (i, w) in held.chunks(window).enumerate().take(LEVELS) {
        levels[i] = loud(w);
    }
    chip.write(0xb0, 3 << 2 | 2);
    let start = levels[LEVELS - 1];
    let mut windows = 1;
    while windows < 16 {
        let w: Vec<f32> = (0..window).map(|_| chip.sample()).collect();
        if loud(&w) <= start * 0.15 {
            break;
        }
        windows += 1;
    }
    let release = (64 / (windows * 2)).clamp(2, 32) as u8;

    // The loudest stretch, starting where the wave rises through nothing.
    let loudest = (0..LEVELS).max_by(|&a, &b| levels[a].total_cmp(&levels[b])).unwrap_or(0);
    let mut at = (loudest.min(LEVELS - 2)) * window + 8;
    while at + 1 < held.len() - 2 * LONGEST && !(held[at] <= 0.0 && held[at + 1] > 0.0) {
        at += 1;
    }
    let at = at.min(held.len() - 2 * LONGEST);
    let long = &held[at..at + 2 * LONGEST];
    let middle = long.iter().sum::<f32>() / long.len() as f32;
    let peak = long.iter().fold(1e-6f32, |m, s| m.max((s - middle).abs()));
    let mut wave = Vec::new();
    for halving in 0..5 {
        let by = 1 << halving;
        let samples = if by == 1 { long.to_vec() } else { reduce(long, long.len() / by, true) };
        wave.extend(samples.iter().map(|&v| ((v - middle) / peak * 127.0).round() as i8 as u8));
    }
    Voice { wave, levels, release }
}

/// The longest wave Paula can play this note with (as halvings of the longest), and its period.
fn wave_for(frequency: f64) -> (u16, u16) {
    let mut length = LONGEST;
    while length > 8 && PAULA_CLOCK / (frequency * length as f64) < 124.0 {
        length /= 2;
    }
    let period = (PAULA_CLOCK / (frequency * length as f64)).round().clamp(124.0, 65535.0) as u16;
    ((LONGEST / length).trailing_zeros() as u16, period)
}

/// Bytes of one instrument: loudness table, release, padding and waves.
pub const INSTRUMENT_BYTES: usize = LEVELS + 4 + 2 * (128 + 64 + 32 + 16 + 8);

/// `u16` songs, `u16` instruments, `u32` offset of every song and of the instruments; then the songs and instruments.
///
/// A song is a list of 8-byte records: ticks to wait, voice (255: begin again), loudness (0: let go), period, wave
/// (instrument in the low 10 bits, length of its period as 0..4 above).
pub fn convert(songs: &[&[ImfCommand]]) -> Vec<u8> {
    let mut instruments = Vec::new();
    let mut known = HashMap::new();
    let parsed: Vec<(Vec<Note>, u32)> = songs.iter().map(|s| notes(s, &mut instruments, &mut known)).collect();
    let voices: Vec<Voice> = instruments.iter().map(play).collect();
    let top = voices.iter().flat_map(|v| v.levels).fold(1e-6, f64::max);

    let mut bodies = Vec::new();
    for (song, (notes, end)) in parsed.iter().enumerate() {
        // Both Amiga targets reserve the first four songs for four-voice playback.
        let budget = if song < 4 { 4 } else { 2 };
        // The parts that sound the most come first.
        let mut weight = [0.0f64; 9];
        for n in notes {
            weight[n.channel] += f64::from(n.to.saturating_sub(n.from).min(50)) * n.volume.sqrt() + 4.0;
        }
        // (tick, order, record): letting go comes before the next note of the same tick.
        let mut events: Vec<(u32, u8, [u8; 6])> = Vec::new();
        // Reserve simultaneous attacks in priority order. Otherwise a later write can
        // replace a note before Paula has played even one sample of it.
        // Try a displaced attack again 40 to 80 ms later if still held.
        // On-time notes always win over these short arpeggios.
        let mut ordered = Vec::new();
        for (i, n) in notes.iter().enumerate() {
            for delay in [0, 2, 3, 4] {
                if delay == 0 || n.from + delay < n.to {
                    ordered.push((n.from + delay, delay, i));
                }
            }
        }
        ordered.sort_by(|&(t, d, i), &(u, e, j)| {
            (t, d).cmp(&(u, e))
                .then_with(|| weight[notes[j].channel].total_cmp(&weight[notes[i].channel]))
                .then_with(|| notes[j].volume.total_cmp(&notes[i].volume))
        });
        let mut played = vec![false; notes.len()];
        let mut held: [Option<(u32, &Note)>; 4] = [None; 4];
        for (tick, delay, i) in ordered {
            if played[i] {
                continue;
            }
            let n = &notes[i];
            let free = (0..budget).find(|&v| held[v].is_none_or(|(start, old)| start < tick && old.to <= tick));
            let steal = || (0..budget).filter(|&v| {
                let (start, old) = held[v].unwrap();
                // Protect fresh attacks, especially against delayed chord tones.
                tick - start >= 2 || (tick > start && delay == 0 &&
                    (weight[old.channel] < weight[n.channel] || old.to <= tick + 1))
            }).min_by(|&a, &b| {
                let ((_, a), (_, b)) = (held[a].unwrap(), held[b].unwrap());
                (a.to > tick + 1).cmp(&(b.to > tick + 1))
                    .then_with(|| weight[a.channel].total_cmp(&weight[b.channel]))
            });
            let Some(voice) = free.or_else(steal) else { continue };
            played[i] = true;
            events.retain(|e| !(e.1 == 0 && e.2[0] == voice as u8 && e.0 > tick));
            held[voice] = Some((tick, n));
            let (halving, period) = wave_for(n.frequency);
            let wave = (n.instrument.min(1023) as u16) | halving << 10;
            // The sampled envelope already includes carrier level and key scaling.
            let volume = 56;
            let p = period.to_be_bytes();
            let w = wave.to_be_bytes();
            events.push((tick, 1, [voice as u8, volume, p[0], p[1], w[0], w[1]]));
            events.push((n.to.max(tick + 1), 0, [voice as u8, 0, 0, 0, 0, 0]));
        }
        events.sort_by_key(|e| (e.0, e.1));
        let mut body = Vec::new();
        let mut at = 0;
        for (tick, _, record) in events {
            body.extend(((tick - at).min(65535) as u16).to_be_bytes());
            body.extend(record);
            at = tick;
        }
        body.extend((end.saturating_sub(at).max(1).min(65535) as u16).to_be_bytes());
        body.extend([255, 0, 0, 0, 0, 0]);
        bodies.push(body);
    }

    let mut out = Vec::new();
    out.extend((bodies.len() as u16).to_be_bytes());
    out.extend((voices.len() as u16).to_be_bytes());
    let mut at = 4 + (bodies.len() + 1) * 4;
    for body in &bodies {
        out.extend((at as u32).to_be_bytes());
        at += body.len();
    }
    out.extend((at as u32).to_be_bytes());
    for body in &bodies {
        out.extend(body);
    }
    for voice in &voices {
        // An instrument's own loudness, lifted a little so the quiet ones are heard.
        let scale = |l: f64| ((l / top).sqrt() * 64.0).round().clamp(0.0, 64.0) as u8;
        out.extend(voice.levels.iter().map(|&l| scale(l)));
        out.extend([voice.release, 0, 0, 0]);
        out.extend(&voice.wave);
    }
    out
}
