//! Clean-room OPL2 (YM3812) FM core for the nine melodic channels.
//!
//! Based on the register map in the Yamaha YM3812 application manual and `docs/OPL2-SPEC.md`.
//! Envelope and modulation approximations are marked as project choices.

use std::f64::consts::{PI, TAU};

// ---------------------------------------------------------------------------
// Values taken from the spec
// ---------------------------------------------------------------------------

/// Spec 3.1 / 3.2: native chip rate (14.31818 MHz / 4 / 72), used as 49716 Hz.
const NATIVE_RATE_HZ: f64 = 49716.0;

/// Spec 4.3: MULT field (index 0..15) to frequency multiplier.
/// Indices 11, 13 and 15 are as listed in S1 and are unverified (spec 12, uncertain 3).
const MULT_TABLE: [f64; 16] = [0.5, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 10.0, 12.0, 12.0, 15.0, 15.0];

/// Spec 4.2: total level step, 0.75 dB per TL unit.
const TL_STEP_DB: f64 = 0.75;

/// Spec 4.2: sustain level step, 3 dB per SL unit (SL 15 is special, see below).
const SL_STEP_DB: f64 = 3.0;

/// Spec 4.4: key-scale attenuation in dB per octave, indexed by KSL.
const KSL_DB_PER_OCTAVE: [f64; 4] = [0.0, 3.0, 1.5, 6.0];

/// Spec 4.6: tremolo depth in dB, indexed by BD bit 7 (set = deep).
const TREMOLO_DEPTH_DB: [f64; 2] = [1.0, 4.8];

/// Spec 4.6: vibrato depth as a fraction of base frequency, indexed by BD bit 6 (set = deep).
const VIBRATO_DEPTH: [f64; 2] = [0.07, 0.14];

// ---------------------------------------------------------------------------
// Project choices (not defined by the spec)
// ---------------------------------------------------------------------------

/// project choice: output scale. One full-scale operator is amplitude 1.0 before this gain.
/// Replaces spec 6 / 12.3 (absolute output scale UNSPECIFIED).
const MASTER_GAIN: f64 = 0.25;

/// project choice: envelope rate 1 = 1 s for a full-level swing, rate 14 = 10 ms.
/// Log-spaced in between; rate 15 is slightly faster still. Replaces spec 12.1 (rate tables UNSPECIFIED).
const RATE_SLOWEST_S: f64 = 1.0;
/// project choice: see RATE_SLOWEST_S.
const RATE_FASTEST_S: f64 = 0.01;

/// project choice: AR 15 is immediate (spec 4.2). With key scaling, the effective attack rate is
/// capped here so that only a base AR of 15 is immediate.
const ATTACK_MAX_RATE: u8 = 14;

/// project choice: key-scale rate. Rates are raised by the key-scale value
/// (block * 2 + fnum bit 9) with KSR set, or by a quarter of it with KSR clear.
/// Replaces spec 4.2 / 12.1 (key-scale rate formula UNSPECIFIED). Rate 0 stays 0.
const KSR_SHIFT_CLEAR: u8 = 2;

/// project choice: tremolo LFO rate (spec 4.6 / 12.2 UNSPECIFIED).
const TREMOLO_RATE_HZ: f64 = 3.7;
/// project choice: vibrato LFO rate (spec 4.6 / 12.2 UNSPECIFIED).
const VIBRATO_RATE_HZ: f64 = 6.1;

/// project choice: a modulator output of 1.0 shifts the carrier phase by this many radians.
/// Replaces spec 5 / 12.5 (FM index not defined by the sources).
const FM_PHASE_SCALE: f64 = PI;

/// project choice: feedback FB = n scales the previous modulator output by PI/16 * 2^(n-1) radians,
/// giving PI/16 .. 4*PI (spec 5 lists this scale; the per-step values are unconfirmed, spec 12.5).
fn feedback_radians(fb: u8) -> f64 {
    if fb == 0 { 0.0 } else { PI / 16.0 * f64::from(1u32 << (fb - 1)) }
}

/// project choice: sustain level for SL 15 (the special near-silent value, spec 12.7 approx. -93 dB).
const SUSTAIN_SL15_DB: f64 = 93.0;

/// project choice: block at which key-scale attenuation starts (spec 4.4 gives dB per octave only).
const KSL_REFERENCE_BLOCK: u8 = 4;

/// project choice: size of the sine table. The top 10 bits of the 32-bit phase index it.
const SINE_LEN: usize = 1024;

// ---------------------------------------------------------------------------
// Envelope helpers
// ---------------------------------------------------------------------------

/// Seconds for a full-level swing at envelope rate `rate` (1..=15). See RATE_SLOWEST_S.
fn rate_seconds(rate: u8) -> f64 {
    let t = (14.0 - f64::from(rate)) / 13.0;
    RATE_FASTEST_S * (RATE_SLOWEST_S / RATE_FASTEST_S).powf(t)
}

/// Per-sample envelope step for a given effective rate, covering `distance` of level.
/// Rate 0 means the stage never moves (spec 4.2).
fn step_for_rate(rate: u8, sample_rate: f64, distance: f64) -> f64 {
    if rate == 0 { 0.0 } else { distance / (rate_seconds(rate) * sample_rate) }
}

/// Effective envelope rate after key scaling. Base rate 0 is never changed by key scaling.
fn effective_rate(base: u8, ksr: bool, key_scale: u8) -> u8 {
    if base == 0 {
        return 0;
    }
    let add = if ksr { key_scale } else { key_scale >> KSR_SHIFT_CLEAR };
    (base + add).min(15)
}

/// Sustain attenuation in dB for an SL field value.
fn sustain_db(sl: u8) -> f64 {
    if sl == 15 { SUSTAIN_SL15_DB } else { SL_STEP_DB * f64::from(sl) }
}

// ---------------------------------------------------------------------------
// Phase and waveform helpers
// ---------------------------------------------------------------------------

/// Converts a phase in cycles (any sign) into the 32-bit accumulator domain.
fn cycles_to_phase(cycles: f64) -> u32 {
    let frac = cycles - cycles.floor();
    ((frac * 4_294_967_296.0) as u64) as u32
}

/// Waveform shape for the WS field. Shapes 1-3 are project choices (spec 4.5, 12.4).
fn wave(sine: &[f64; SINE_LEN], phase: u32, ws: u8) -> f64 {
    let s = sine[(phase >> 22) as usize];
    match ws {
        // 1: half-sine (positive half-cycles only)
        1 => s.max(0.0),
        // 2: absolute sine
        2 => s.abs(),
        // 3: pulse-like sine: positive half-cycles, flattened toward a square top
        3 => (2.0 * s.max(0.0)).min(1.0),
        // 0: sine (default)
        _ => s,
    }
}

// ---------------------------------------------------------------------------
// Operator state
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Stage {
    #[default]
    Off,
    Attack,
    Decay,
    Sustain,
    Release,
}

#[derive(Clone, Copy, Debug, Default)]
struct Operator {
    // Register fields (spec 2.1)
    am: bool,
    vib: bool,
    egt: bool,
    ksr: bool,
    mult_index: u8,
    ksl: u8,
    tl: u8,
    ar: u8,
    dr: u8,
    sl: u8,
    rr: u8,
    ws: u8,

    // Phase accumulator: top 10 bits index the sine table.
    phase: u32,

    // Envelope
    stage: Stage,
    level: f64,

    // Values derived from registers in `refresh`
    cycles_per_sample: f64,
    attack_step: f64,
    decay_step: f64,
    release_step: f64,
    sustain_level: f64,
    tl_gain: f64,
    ksl_gain: f64,
}

fn advance_envelope(op: &mut Operator) {
    match op.stage {
        Stage::Off | Stage::Sustain => {}
        Stage::Attack => {
            op.level = (op.level + op.attack_step).min(1.0);
            if op.level >= 1.0 {
                op.stage = Stage::Decay;
            }
        }
        Stage::Decay => {
            if op.level > op.sustain_level {
                op.level = (op.level - op.decay_step).max(op.sustain_level);
            }
            if op.level <= op.sustain_level {
                // Spec 4.2: with EGT set the note holds at sustain; with EGT clear it continues to release.
                op.stage = if op.egt { Stage::Sustain } else { Stage::Release };
            }
        }
        Stage::Release => {
            op.level = (op.level - op.release_step).max(0.0);
            if op.level <= 0.0 {
                op.stage = Stage::Off;
            }
        }
    }
}

/// Combined linear gain of an operator (envelope, TL, KSL, and optional tremolo).
fn gain(op: &Operator, tremolo: f64) -> f64 {
    let am = if op.am { tremolo } else { 1.0 };
    op.level * op.tl_gain * op.ksl_gain * am
}

// ---------------------------------------------------------------------------
// Chip
// ---------------------------------------------------------------------------

/// Two operators and their common frequency, routing and key settings.
#[derive(Clone, Copy, Default)]
struct Channel {
    ops: [Operator; 2],
    fnum: u16,
    block: u8,
    key_on: bool,
    feedback: u8,
    additive: bool,
    feedback_prev: f64,
}

impl Channel {
    fn key(&mut self, down: bool) {
        if self.key_on == down {
            return;
        }
        self.key_on = down;
        for op in &mut self.ops {
            if down {
                op.stage = Stage::Attack;
            } else if op.stage != Stage::Off {
                op.stage = Stage::Release;
            }
        }
    }

    fn sample(&mut self, sine: &[f64; SINE_LEN], waveform_enable: bool, trem_gain: f64, vib_factor: f64) -> f64 {
        for op in &mut self.ops {
            let freq_scale = if op.vib { vib_factor } else { 1.0 };
            op.phase = op.phase.wrapping_add(cycles_to_phase(op.cycles_per_sample * freq_scale));
            advance_envelope(op);
        }
        let [m, c] = self.ops;
        if m.stage == Stage::Off && c.stage == Stage::Off {
            return 0.0;
        }
        let ws_of = |op: &Operator| if waveform_enable { op.ws } else { 0 };
        let fb_cycles = self.feedback_prev * feedback_radians(self.feedback) / TAU;
        let m_out = wave(sine, m.phase.wrapping_add(cycles_to_phase(fb_cycles)), ws_of(&m)) * gain(&m, trem_gain);
        self.feedback_prev = m_out;
        let c_level = gain(&c, trem_gain);
        if self.additive {
            m_out + wave(sine, c.phase, ws_of(&c)) * c_level
        } else {
            let fm_cycles = m_out * FM_PHASE_SCALE / TAU;
            wave(sine, c.phase.wrapping_add(cycles_to_phase(fm_cycles)), ws_of(&c)) * c_level
        }
    }

    fn write_operator(&mut self, slot: usize, base: u8, value: u8) {
        let op = &mut self.ops[slot];
        match base {
            0x20 => {
                op.am = value & 0x80 != 0;
                op.vib = value & 0x40 != 0;
                op.egt = value & 0x20 != 0;
                op.ksr = value & 0x10 != 0;
                op.mult_index = value & 0x0F;
            }
            0x40 => {
                op.ksl = value >> 6;
                op.tl = value & 0x3F;
            }
            0x60 => {
                op.ar = value >> 4;
                op.dr = value & 0x0F;
            }
            0x80 => {
                op.sl = value >> 4;
                op.rr = value & 0x0F;
            }
            0xE0 => op.ws = value & 0x03,
            _ => {}
        }
    }

    /// Recomputes all register-derived values. Called after every write.
    fn refresh(&mut self, sr: f64) {
        let key_scale = self.block * 2 + ((self.fnum >> 9) & 1) as u8;
        let hz_per_fnum = f64::from(self.fnum) * NATIVE_RATE_HZ * 2f64.powi(i32::from(self.block) - 20);
        let above_ref = f64::from(self.block.saturating_sub(KSL_REFERENCE_BLOCK));

        for op in self.ops.iter_mut() {
            // Spec 3.3: cycles per output sample = fnum * 49716 * 2^(block-20) * MULT / R.
            op.cycles_per_sample = hz_per_fnum * MULT_TABLE[usize::from(op.mult_index)] / sr;

            // AR 15 is immediate (spec 4.2); other AR values use the rate curve.
            op.attack_step = if op.ar == 15 {
                1.0
            } else {
                let rate = effective_rate(op.ar, op.ksr, key_scale).min(ATTACK_MAX_RATE);
                step_for_rate(rate, sr, 1.0)
            };

            op.sustain_level = 10f64.powf(-sustain_db(op.sl) / 20.0);
            op.decay_step = step_for_rate(effective_rate(op.dr, op.ksr, key_scale), sr, 1.0 - op.sustain_level);
            op.release_step = step_for_rate(effective_rate(op.rr, op.ksr, key_scale), sr, 1.0);

            // Spec 4.2: TL step 0.75 dB.
            op.tl_gain = 10f64.powf(-TL_STEP_DB * f64::from(op.tl) / 20.0);
            // Spec 4.4: KSL dB per octave above the reference block.
            op.ksl_gain = 10f64.powf(-KSL_DB_PER_OCTAVE[usize::from(op.ksl)] * above_ref / 20.0);
        }
    }
}

/// Nine melodic channels sharing the chip's waveform selection and LFOs.
pub struct OplChip {
    sample_rate: f64,
    sine: Box<[f64; SINE_LEN]>,
    channels: [Channel; 9],
    tremolo_deep: bool,
    vibrato_deep: bool,
    waveform_enable: bool,
    trem_phase: f64,
    vib_phase: f64,
}

impl OplChip {
    pub fn new(sample_rate: u32) -> Self {
        let mut sine = Box::new([0.0f64; SINE_LEN]);
        for (i, s) in sine.iter_mut().enumerate() {
            *s = (TAU * i as f64 / SINE_LEN as f64).sin();
        }
        Self {
            sample_rate: f64::from(sample_rate.max(1)),
            sine,
            channels: [Channel::default(); 9],
            tremolo_deep: false,
            vibrato_deep: false,
            waveform_enable: false,
            trem_phase: 0.0,
            vib_phase: 0.0,
        }
    }

    pub fn write(&mut self, register: u8, value: u8) {
        let index = usize::from(register & 0x0F);
        match register {
            0x01 => self.waveform_enable = value & 0x20 != 0,
            0xBD => {
                self.tremolo_deep = value & 0x80 != 0;
                self.vibrato_deep = value & 0x40 != 0;
            }
            0xA0..=0xA8 => {
                let channel = &mut self.channels[index];
                channel.fnum = (channel.fnum & 0x300) | u16::from(value);
                channel.refresh(self.sample_rate);
            }
            0xB0..=0xB8 => {
                let channel = &mut self.channels[index];
                channel.block = (value >> 2) & 0x07;
                channel.fnum = (channel.fnum & 0xFF) | (u16::from(value & 3) << 8);
                channel.key(value & 0x20 != 0);
                channel.refresh(self.sample_rate);
            }
            0xC0..=0xC8 => {
                self.channels[index].feedback = (value >> 1) & 7;
                self.channels[index].additive = value & 1 != 0;
            }
            _ => {
                if let Some((channel, slot, base)) = decode_operator(register) {
                    self.channels[channel].write_operator(slot, base, value);
                    self.channels[channel].refresh(self.sample_rate);
                }
            }
        }
    }

    pub fn sample(&mut self) -> f32 {
        let sr = self.sample_rate;
        self.trem_phase = (self.trem_phase + TREMOLO_RATE_HZ / sr).fract();
        self.vib_phase = (self.vib_phase + VIBRATO_RATE_HZ / sr).fract();
        let trem_db = TREMOLO_DEPTH_DB[usize::from(self.tremolo_deep)] * 0.5 * (1.0 - (TAU * self.trem_phase).cos());
        let trem_gain = 10f64.powf(-trem_db / 20.0);
        let vib_factor = 1.0 + VIBRATO_DEPTH[usize::from(self.vibrato_deep)] * (TAU * self.vib_phase).sin();
        let total: f64 = self
            .channels
            .iter_mut()
            .map(|channel| channel.sample(&self.sine, self.waveform_enable, trem_gain, vib_factor))
            .sum();
        (total * MASTER_GAIN).clamp(-1.0, 1.0) as f32
    }
}

/// Operator numbering uses groups of three channels separated by two unused offsets.
fn decode_operator(register: u8) -> Option<(usize, usize, u8)> {
    let base = register & 0xE0;
    if !matches!(base, 0x20 | 0x40 | 0x60 | 0x80 | 0xE0) {
        return None;
    }
    let offset = usize::from(register - base);
    let slot = offset % 8;
    (offset < 22 && slot < 6).then_some((offset / 8 * 3 + slot % 3, slot / 3, base))
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 49716;

    /// Modulator silent (AR 0). Carrier: MULT 1, EGT set, TL 0, AR 15, DR 0, SL 0, given RR.
    fn carrier_tone(chip: &mut OplChip, carrier_rr: u8) {
        chip.write(0x20, 0x00);
        chip.write(0x23, 0x21);
        chip.write(0x40, 0x3F);
        chip.write(0x43, 0x00);
        chip.write(0x60, 0x00);
        chip.write(0x63, 0xF0);
        chip.write(0x80, 0x00);
        chip.write(0x83, carrier_rr);
        chip.write(0xE0, 0x00);
        chip.write(0xE3, 0x00);
        chip.write(0xC0, 0x00);
    }

    #[test]
    fn fnum_0x16b_block4_is_about_275_hz() {
        let mut chip = OplChip::new(RATE);
        carrier_tone(&mut chip, 0x00);
        chip.write(0xA0, 0x6B);
        chip.write(0xB0, 0x31);

        let hz = chip.channels[0].ops[1].cycles_per_sample * f64::from(RATE);
        assert!((hz - 275.37).abs() < 0.01, "frequency {hz}");

        let mut prev = 0.0f32;
        let mut crossings = 0u32;
        for _ in 0..RATE {
            let s = chip.sample();
            if (s >= 0.0) != (prev >= 0.0) {
                crossings += 1;
            }
            prev = s;
        }
        // 275.37 Hz gives 550.7 zero crossings in one second.
        assert!((549..=552).contains(&crossings), "crossings {crossings}");
    }

    #[test]
    fn channels_above_zero_are_audible_and_independent() {
        for (index, offset) in [0x00, 0x01, 0x02, 0x08, 0x09, 0x0A, 0x10, 0x11, 0x12].into_iter().enumerate() {
            let mut chip = OplChip::new(RATE);
            chip.write(0x23 + offset, 0x21);
            chip.write(0x63 + offset, 0xF0);
            chip.write(0xA0 + index as u8, 0x6B);
            chip.write(0xB0 + index as u8, 0x31);
            assert!(chip.channels[index].key_on);
            assert_eq!(chip.channels.iter().filter(|channel| channel.key_on).count(), 1);
            let peak = (0..256).map(|_| chip.sample().abs()).fold(0.0f32, f32::max);
            assert!(peak > 0.1, "channel {index} was silent");
        }
    }

    #[test]
    fn block_up_doubles_frequency() {
        let mut chip = OplChip::new(RATE);
        carrier_tone(&mut chip, 0x00);
        chip.write(0xA0, 0x6B);
        chip.write(0xB0, 0x31);
        let f4 = chip.channels[0].ops[1].cycles_per_sample;
        chip.write(0xB0, 0x35); // block 5, KON kept
        let f5 = chip.channels[0].ops[1].cycles_per_sample;
        assert!((f5 / f4 - 2.0).abs() < 1e-9);
    }

    #[test]
    fn key_off_decays_to_zero() {
        let mut chip = OplChip::new(RATE);
        carrier_tone(&mut chip, 0x07); // RR 7: about 0.12 s full release
        chip.write(0xA0, 0x6B);
        chip.write(0xB0, 0x31);
        for _ in 0..RATE / 5 {
            chip.sample();
        }
        let loud = (0..1000).map(|_| chip.sample().abs()).fold(0.0f32, f32::max);
        assert!(loud > 0.1, "tone should be audible before key-off, got {loud}");

        chip.write(0xB0, 0x11); // KON cleared, block 4, FNUM hi 1
        for _ in 0..RATE {
            chip.sample();
        }
        let tail = (0..1000).map(|_| chip.sample().abs()).fold(0.0f32, f32::max);
        assert_eq!(tail, 0.0);
    }

    #[test]
    fn output_stays_in_range() {
        // FM and additive, with and without feedback, with waveform select and deep LFOs.
        for &(cnt, fb) in &[(0u8, 7u8), (1, 7), (0, 0), (1, 0), (0, 3)] {
            let mut chip = OplChip::new(44100);
            chip.write(0x01, 0x20);
            chip.write(0x20, 0x01);
            chip.write(0x23, 0x21);
            chip.write(0x40, 0x00);
            chip.write(0x43, 0x00);
            chip.write(0x60, 0xF0);
            chip.write(0x63, 0xF0);
            chip.write(0x80, 0x00);
            chip.write(0x83, 0x00);
            chip.write(0xE0, 0x03);
            chip.write(0xE3, 0x02);
            chip.write(0xC0, (fb << 1) | cnt);
            chip.write(0xBD, 0xC0);
            chip.write(0xA0, 0xFF);
            chip.write(0xB0, 0x31);
            for _ in 0..20_000 {
                let s = chip.sample();
                assert!(s.is_finite() && (-1.0..=1.0).contains(&s), "sample {s}");
            }
        }
    }
}
