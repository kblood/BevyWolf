//! A 2-operator OPL2 (Yamaha YM3812) core driven by the register writes in IMF music and AdLib
//! sound effects. It models envelopes, waveforms, FM/additive connection, feedback and the
//! tremolo/vibrato LFOs. Rates and key scaling are continuous approximations, not a cycle-exact chip.

use std::f64::consts::TAU;

const FREQUENCY_CONSTANT: f64 = 49_716.0;
const SILENT_DB: f64 = 96.0;
const MULTIPLE: [f64; 16] = [0.5, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 10.0, 12.0, 12.0, 15.0, 15.0];
/// Feedback depth as a fraction of one cycle.
const FEEDBACK: [f64; 8] = [0.0, 1.0 / 16.0, 1.0 / 8.0, 1.0 / 4.0, 1.0 / 2.0, 1.0, 2.0, 4.0];
const KSL_DB_PER_OCTAVE: [f64; 4] = [0.0, 3.0, 1.5, 6.0];
const TREMOLO_HZ: f64 = 3.7;
const VIBRATO_HZ: f64 = 6.1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Attack,
    Decay,
    Sustain,
    Release,
    Idle,
}

#[derive(Debug, Clone, Copy)]
struct Operator {
    multiple: usize,
    ksr: bool,
    sustaining: bool,
    vibrato: bool,
    tremolo: bool,
    ksl: usize,
    total_level: f64,
    attack_rate: u32,
    decay_rate: u32,
    sustain_level: u32,
    release_rate: u32,
    waveform: u8,
    phase: f64,
    attenuation: f64,
    stage: Stage,
    output: f64,
    previous: f64,
}

const OPERATOR: Operator = Operator {
    multiple: 1,
    ksr: false,
    sustaining: true,
    vibrato: false,
    tremolo: false,
    ksl: 0,
    total_level: 63.0,
    attack_rate: 0,
    decay_rate: 0,
    sustain_level: 0,
    release_rate: 0,
    waveform: 0,
    phase: 0.0,
    attenuation: SILENT_DB,
    stage: Stage::Idle,
    output: 0.0,
    previous: 0.0,
};

#[derive(Debug, Clone, Copy)]
struct Channel {
    f_number: u32,
    block: u32,
    key_on: bool,
    feedback: usize,
    additive: bool,
    operators: [Operator; 2],
}

const CHANNEL: Channel = Channel { f_number: 0, block: 0, key_on: false, feedback: 0, additive: false, operators: [OPERATOR; 2] };

/// What the low-frequency oscillators contribute to one sample.
#[derive(Clone, Copy)]
struct Lfo {
    dt: f64,
    tremolo_db: f64,
    vibrato: f64,
}

pub struct OplChip {
    channels: [Channel; 9],
    tremolo_depth: f64,
    vibrato_depth: f64,
    lfo_phase: f64,
    dt: f64,
}

/// Maps an operator register offset to (channel, operator).
fn slot(register: u8) -> Option<(usize, usize)> {
    let offset = usize::from(register & 0x1f);
    let (group, position) = (offset / 8, offset % 8);
    (group < 3 && position < 6).then_some((group * 3 + position % 3, position / 3))
}

impl OplChip {
    pub fn new(sample_rate: u32) -> Self {
        Self { channels: [CHANNEL; 9], tremolo_depth: 1.0, vibrato_depth: 7.0, lfo_phase: 0.0, dt: 1.0 / f64::from(sample_rate) }
    }

    pub fn write(&mut self, register: u8, value: u8) {
        match register {
            0xbd => {
                self.tremolo_depth = if value & 0x80 != 0 { 4.8 } else { 1.0 };
                self.vibrato_depth = if value & 0x40 != 0 { 14.0 } else { 7.0 };
            }
            0xa0..=0xa8 => {
                let channel = &mut self.channels[usize::from(register - 0xa0)];
                channel.f_number = (channel.f_number & 0x300) | u32::from(value);
            }
            0xb0..=0xb8 => {
                let channel = &mut self.channels[usize::from(register - 0xb0)];
                channel.f_number = (channel.f_number & 0xff) | (u32::from(value & 3) << 8);
                channel.block = u32::from(value >> 2 & 7);
                let was_on = std::mem::replace(&mut channel.key_on, value & 0x20 != 0);
                for operator in &mut channel.operators {
                    if !was_on && channel.key_on {
                        operator.start();
                    } else if was_on && !channel.key_on {
                        operator.stage = Stage::Release;
                    }
                }
            }
            0xc0..=0xc8 => {
                let channel = &mut self.channels[usize::from(register - 0xc0)];
                channel.feedback = usize::from(value >> 1 & 7);
                channel.additive = value & 1 != 0;
            }
            _ => {
                let Some((channel, operator)) = slot(register) else { return };
                let operator = &mut self.channels[channel].operators[operator];
                match register & 0xe0 {
                    0x20 => {
                        operator.tremolo = value & 0x80 != 0;
                        operator.vibrato = value & 0x40 != 0;
                        operator.sustaining = value & 0x20 != 0;
                        operator.ksr = value & 0x10 != 0;
                        operator.multiple = usize::from(value & 0x0f);
                    }
                    0x40 => {
                        operator.ksl = usize::from(value >> 6);
                        operator.total_level = f64::from(value & 0x3f);
                    }
                    0x60 => {
                        operator.attack_rate = u32::from(value >> 4);
                        operator.decay_rate = u32::from(value & 0x0f);
                    }
                    0x80 => {
                        operator.sustain_level = u32::from(value >> 4);
                        operator.release_rate = u32::from(value & 0x0f);
                    }
                    0xe0 => operator.waveform = value & 3,
                    _ => {}
                }
            }
        }
    }

    /// Advances one sample; the mix stays roughly within [-1, 1].
    pub fn sample(&mut self) -> f32 {
        self.lfo_phase = (self.lfo_phase + self.dt) % 1000.0;
        let lfo = Lfo {
            dt: self.dt,
            tremolo_db: ((self.lfo_phase * TAU * TREMOLO_HZ).sin() + 1.0) / 2.0 * self.tremolo_depth,
            vibrato: 1.0 + (self.lfo_phase * TAU * VIBRATO_HZ).sin() * self.vibrato_depth / 1200.0,
        };
        let mix: f64 = self
            .channels
            .iter_mut()
            .filter(|channel| channel.key_on || channel.operators.iter().any(|operator| operator.stage != Stage::Idle))
            .map(|channel| channel.render(lfo))
            .sum();
        (mix / 6.0) as f32
    }
}

impl Channel {
    fn render(&mut self, lfo: Lfo) -> f64 {
        let (f_number, block) = (self.f_number, self.block);
        let [modulator, carrier] = &mut self.operators;
        let feedback = FEEDBACK[self.feedback] * (modulator.previous + modulator.output) / 2.0;
        let modulation = modulator.render(f_number, block, lfo, feedback);
        modulator.previous = modulator.output;
        modulator.output = modulation;
        if self.additive { modulation + carrier.render(f_number, block, lfo, 0.0) } else { carrier.render(f_number, block, lfo, modulation) }
    }
}

impl Operator {
    fn start(&mut self) {
        self.stage = Stage::Attack;
        if self.attack_rate == 0 {
            self.silence();
        }
    }

    fn silence(&mut self) {
        self.stage = Stage::Idle;
        self.attenuation = SILENT_DB;
    }

    fn render(&mut self, f_number: u32, block: u32, lfo: Lfo, modulation: f64) -> f64 {
        self.advance((block << 1) | u32::from(f_number >= 512), lfo.dt);
        if self.stage == Stage::Idle {
            return 0.0;
        }
        let vibrato = if self.vibrato { lfo.vibrato } else { 1.0 };
        let frequency = f64::from(f_number) * FREQUENCY_CONSTANT / f64::from(1u32 << (20 - block)) * MULTIPLE[self.multiple] * vibrato;
        self.phase = (self.phase + frequency * lfo.dt).fract();
        let key_scale = if f_number == 0 { 0.0 } else { f64::from(block.saturating_sub(1)) * KSL_DB_PER_OCTAVE[self.ksl] };
        let attenuation = self.attenuation + self.total_level * 0.75 + key_scale + if self.tremolo { lfo.tremolo_db } else { 0.0 };
        waveform(self.waveform, (self.phase + modulation).rem_euclid(1.0)) * 10f64.powf(-attenuation / 20.0)
    }

    fn rate(&self, rate: u32, key_scale: u32) -> u32 {
        if rate == 0 { 0 } else { (rate * 4 + if self.ksr { key_scale } else { key_scale >> 2 }).min(63) }
    }

    fn advance(&mut self, key_scale: u32, dt: f64) {
        match self.stage {
            Stage::Idle => {}
            Stage::Attack => {
                let rate = self.rate(self.attack_rate, key_scale);
                if rate == 0 {
                    return self.silence();
                }
                let tau = 5.0 / 2f64.powf(f64::from(rate) / 4.0);
                let level = 10f64.powf(-self.attenuation / 20.0);
                let next = level + (1.0 - level) * (1.0 - (-dt / tau).exp());
                if next >= 0.999 {
                    self.attenuation = 0.0;
                    self.stage = Stage::Decay;
                } else {
                    self.attenuation = -20.0 * next.max(1e-6).log10();
                }
            }
            Stage::Decay => {
                let sustain = if self.sustain_level == 15 { SILENT_DB } else { f64::from(self.sustain_level) * 3.0 };
                self.fall(self.decay_rate, sustain, key_scale, dt);
                if self.attenuation >= sustain {
                    self.attenuation = sustain;
                    self.stage = Stage::Sustain;
                }
            }
            Stage::Sustain if self.sustaining => {}
            Stage::Sustain | Stage::Release => {
                self.fall(self.release_rate, SILENT_DB, key_scale, dt);
                if self.attenuation >= SILENT_DB {
                    self.silence();
                }
            }
        }
    }

    fn fall(&mut self, rate: u32, target: f64, key_scale: u32, dt: f64) {
        let rate = self.rate(rate, key_scale);
        if rate > 0 {
            self.attenuation = (self.attenuation + 0.5 * 2f64.powf(f64::from(rate) / 4.0) * dt).min(target.max(self.attenuation));
        }
    }
}

fn waveform(kind: u8, phase: f64) -> f64 {
    match kind {
        0 => (phase * TAU).sin(),
        1 => if phase < 0.5 { (phase * TAU).sin() } else { 0.0 },
        2 => (phase * TAU).sin().abs(),
        _ => if phase % 0.5 < 0.25 { (phase % 0.5 * TAU).sin() } else { 0.0 },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voice(chip: &mut OplChip, sustaining: bool) {
        for slot in [0x00, 0x03] {
            chip.write(0x20 + slot, if sustaining { 0x20 } else { 0 });
            chip.write(0x40 + slot, 0x00);
            chip.write(0x60 + slot, 0xf8);
            chip.write(0x80 + slot, 0x08);
            chip.write(0xe0 + slot, 0x00);
        }
        chip.write(0xc0, 0x00);
        chip.write(0xa0, 0x50);
    }

    fn key(chip: &mut OplChip, on: bool) {
        chip.write(0xb0, if on { 0x20 } else { 0 } | (2 << 2) | 1);
    }

    fn peak(chip: &mut OplChip, samples: usize) -> f32 {
        (0..samples).map(|_| chip.sample().abs()).fold(0.0, f32::max)
    }

    #[test]
    fn is_silent_until_a_key_is_pressed() {
        assert_eq!(peak(&mut OplChip::new(8000), 32), 0.0);
    }

    #[test]
    fn swells_holds_and_releases_a_sustained_voice() {
        let mut chip = OplChip::new(8000);
        voice(&mut chip, true);
        key(&mut chip, true);
        let early = peak(&mut chip, 5);
        let late = peak(&mut chip, 200);
        assert!(late > early && late > 0.1, "early {early}, late {late}");
        assert!(peak(&mut chip, 400) > late * 0.5);
        key(&mut chip, false);
        peak(&mut chip, 4000);
        assert!(peak(&mut chip, 50) < 0.01);
    }

    #[test]
    fn percussive_voices_die_away_while_held() {
        let mut chip = OplChip::new(8000);
        voice(&mut chip, false);
        key(&mut chip, true);
        peak(&mut chip, 6000);
        assert!(peak(&mut chip, 50) < 0.01);
    }

    #[test]
    fn additive_connection_and_unknown_registers_stay_finite() {
        let mut chip = OplChip::new(8000);
        voice(&mut chip, true);
        for (register, value) in [(0xc0, 1), (0x01, 0x20), (0x08, 0x40), (0xbd, 0xc0)] {
            chip.write(register, value);
        }
        key(&mut chip, true);
        assert!((0..50).all(|_| chip.sample().is_finite()));
    }

    #[test]
    fn maps_all_eighteen_operator_slots() {
        let slots: Vec<_> = (0..0x20).filter_map(slot).collect();
        assert_eq!(slots.len(), 18);
        assert_eq!(slot(0x03), Some((0, 1)));
        assert_eq!(slot(0x15), Some((8, 1)));
        assert_eq!(slot(0x06), None);
    }
}
