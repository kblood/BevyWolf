/// A small random source. `Script` replays fixed values so tests can pin down every dice roll.
#[derive(Debug, Clone)]
pub enum Rng {
    Free(u64),
    Script { values: Vec<f64>, next: usize },
}

impl Rng {
    pub fn seeded(seed: u64) -> Self {
        Rng::Free(seed | 1)
    }

    pub fn from_clock() -> Self {
        // `Instant`/`SystemTime` panic on wasm32-unknown-unknown, so callers there seed explicitly.
        #[cfg(not(target_arch = "wasm32"))]
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0x9e37_79b9_7f4a_7c15, |time| time.as_nanos() as u64);
        #[cfg(target_arch = "wasm32")]
        let seed = 0x9e37_79b9_7f4a_7c15;
        Self::seeded(seed)
    }

    /// Replays `values` in order and then repeats the last one.
    pub fn script(values: &[f64]) -> Self {
        Rng::Script { values: values.to_vec(), next: 0 }
    }

    /// A value in [0, 1).
    pub fn unit(&mut self) -> f64 {
        match self {
            Rng::Free(state) => {
                *state ^= *state << 13;
                *state ^= *state >> 7;
                *state ^= *state << 17;
                (*state >> 11) as f64 / (1u64 << 53) as f64
            }
            Rng::Script { values, next } => {
                let value = values[(*next).min(values.len() - 1)];
                *next += 1;
                value
            }
        }
    }

    /// The original's `US_RndT`: a byte.
    pub fn byte(&mut self) -> i32 {
        (self.unit() * 256.0) as i32
    }

    pub fn below(&mut self, limit: usize) -> usize {
        ((self.unit() * limit as f64) as usize).min(limit.saturating_sub(1))
    }

    pub fn between(&mut self, minimum: i32, maximum: i32) -> i32 {
        minimum + (self.unit() * f64::from(maximum - minimum + 1)) as i32
    }
}
