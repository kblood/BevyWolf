//! Offline rendering helpers built on `OplChip`.
//! Expects `opl` as a sibling module (`crate::opl::OplChip`).

use crate::opl::OplChip;

/// Instrument bytes 0..=9 map to these operator registers, in order.
const INSTRUMENT_REGS: [u8; 10] = [0x20, 0x23, 0x40, 0x43, 0x60, 0x63, 0x80, 0x83, 0xE0, 0xE3];

/// Renders a sound effect: a sequence of notes (one per tick), then a key-off and a
/// quarter-second tail that fades linearly to silence.
///
/// Output length is `notes.len() * (sample_rate / ticks_per_second) + sample_rate / 4`.
pub fn render_effect(
    instrument: &[u8; 16],
    block: u8,
    notes: &[u8],
    sample_rate: u32,
    ticks_per_second: u32,
) -> Vec<f32> {
    let mut chip = OplChip::new(sample_rate);
    for (reg, value) in INSTRUMENT_REGS.iter().zip(instrument.iter()) {
        chip.write(*reg, *value);
    }
    // Brief: 0xC0 is written as 0 (instrument byte 10 is not used here).
    chip.write(0xC0, 0);

    let samples_per_tick = if ticks_per_second == 0 {
        0
    } else {
        (sample_rate / ticks_per_second) as usize
    };
    let tail_len = (sample_rate / 4) as usize;

    let mut out = Vec::with_capacity(notes.len() * samples_per_tick + tail_len);
    for &note in notes {
        if note == 0 {
            chip.write(0xB0, 0x00);
        } else {
            chip.write(0xA0, note);
            chip.write(0xB0, ((block & 0x07) << 2) | 0x20);
        }
        for _ in 0..samples_per_tick {
            out.push(chip.sample());
        }
    }

    chip.write(0xB0, 0x00);
    for i in 0..tail_len {
        let gain = 1.0 - (i + 1) as f32 / tail_len as f32;
        out.push(chip.sample() * gain);
    }
    out
}

/// Renders a register-write stream (IMF-style). Each command is `(register, value, delay_ticks)`;
/// the write happens at the current time, then time advances by `delay / imf_hz` seconds.
/// Rendering stops at `max_seconds`.
pub fn render_song(
    commands: &[(u8, u8, u16)],
    sample_rate: u32,
    imf_hz: f64,
    max_seconds: u32,
) -> Vec<f32> {
    let mut out = Vec::new();
    if sample_rate == 0 || !(imf_hz > 0.0) || !imf_hz.is_finite() {
        return out;
    }

    let max_samples = u64::from(max_seconds) * u64::from(sample_rate);
    let samples_per_tick = f64::from(sample_rate) / imf_hz;
    let mut chip = OplChip::new(sample_rate);
    // Time in output samples at which the next command is issued.
    let mut time = 0.0f64;

    for &(register, value, delay) in commands {
        render_until(&mut chip, &mut out, time, max_samples);
        if out.len() as u64 >= max_samples {
            return out;
        }
        chip.write(register, value);
        time += f64::from(delay) * samples_per_tick;
    }
    render_until(&mut chip, &mut out, time, max_samples);
    out
}

/// Pushes samples until the output reaches `target` samples or `max_samples` is hit.
fn render_until(chip: &mut OplChip, out: &mut Vec<f32>, target: f64, max_samples: u64) {
    while (out.len() as f64) < target && (out.len() as u64) < max_samples {
        out.push(chip.sample());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effect_length_is_notes_times_tick_plus_quarter_second() {
        let instrument = [0u8; 16];
        let notes = [10u8, 0, 20, 30, 0];
        let out = render_effect(&instrument, 4, &notes, 44100, 140);
        assert_eq!(out.len(), notes.len() * (44100 / 140) + 44100 / 4);
    }

    #[test]
    fn effect_tail_ends_silent() {
        let mut instrument = [0u8; 16];
        instrument[0] = 0x01; // modulator MULT 1
        instrument[1] = 0x01; // carrier MULT 1
        instrument[4] = 0x40; // modulator AR 4 DR 0
        instrument[5] = 0xF0; // carrier AR 15
        instrument[7] = 0x07; // carrier RR 7
        let out = render_effect(&instrument, 4, &[0x40, 0x40], 22050, 140);
        assert!(out.iter().all(|s| s.is_finite() && (-1.0..=1.0).contains(s)));
        assert_eq!(*out.last().unwrap(), 0.0);
    }

    #[test]
    fn song_respects_max_seconds() {
        let commands = [(0xB0u8, 0x00u8, 700u16); 3000];
        let out = render_song(&commands, 8000, 700.0, 2);
        assert!(out.len() <= 16000);
    }
}
