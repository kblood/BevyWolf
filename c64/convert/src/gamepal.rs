//! The game's sixteen colours on a C64 Ultimate, whose program may set what the colour numbers look like
//! (asm/front.s). The converted pictures are the same as for any C64: a colour number only gets the average of the
//! PC's colours in the dots that are shown with it, so that the greys, browns and blues are the game's own. It costs
//! the cartridge 48 bytes.

use std::sync::Mutex;

use crate::own;

/// Red, green and blue summed, and the weight of it, for each colour number.
static SUMS: Mutex<[[f64; 4]; 16]> = Mutex::new([[0.0; 4]; 16]);

/// Dots of this PC colour are shown with this colour number. `weight` is how much of the screen they are.
pub fn tally(colour: u8, rgb: [u8; 3], weight: f64) {
    let mut sums = SUMS.lock().unwrap();
    let sum = &mut sums[usize::from(colour & 15)];
    for (total, &c) in sum.iter_mut().zip(&rgb) {
        *total += weight * f64::from(c);
    }
    sum[3] += weight;
}

/// The sixteen colours as the Command Interface takes them. Black stays black and white stays white, for the digits
/// and the letters, and a number that next to nothing is shown with keeps the Ultimate's own colour.
pub fn palette() -> [u8; 48] {
    let sums = *SUMS.lock().unwrap();
    std::array::from_fn(|i| {
        let (number, channel) = (i / 3, i % 3);
        let sum = sums[number];
        match number {
            0 | 1 => own::ULTIMATE[number][channel],
            _ if sum[3] < 20.0 => own::ULTIMATE[number][channel],
            _ => (sum[channel] / sum[3]).round() as u8,
        }
    })
}
