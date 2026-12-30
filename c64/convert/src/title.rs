//! A title picture from a file instead of the game's own: 320 by 200 dots with no more than two colours in a cell and
//! sixteen in all, as the picture fitting tool leaves it (docs/C64-TITLE.md). A C64 Ultimate can show those colours as
//! they are (own.rs). Every other C64 gets chip colours in their place, which keeps every edge where it is.

use std::error::Error;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use crate::look;

const W: usize = 320;
const H: usize = 200;
/// What it costs to give two colours that meet the same chip colour, against showing a colour wrong.
const EDGE: f32 = 0.3;

pub struct Title {
    /// The picture's own colours.
    pub dots: Vec<[u8; 3]>,
    /// The same picture in the chip's colours.
    pub chip: Vec<u8>,
}

pub fn load(file: &Path) -> Result<Title, Box<dyn Error>> {
    let mut decoder = png::Decoder::new(BufReader::new(File::open(file).map_err(|e| format!("{}: {e}", file.display()))?));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info()?;
    let mut bytes = vec![0; reader.output_buffer_size().ok_or("the title picture is too large")?];
    let info = reader.next_frame(&mut bytes)?;
    let size = match info.color_type {
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        _ => return Err("the title picture must be in colour".into()),
    };
    if (info.width as usize, info.height as usize) != (W, H) {
        return Err("the title picture must be 320 by 200".into());
    }
    let dots: Vec<[u8; 3]> = bytes[..W * H * size].chunks(size).map(|p| [p[0], p[1], p[2]]).collect();
    let chip = snap(&dots)?;
    Ok(Title { dots, chip })
}

/// A chip colour for each of the picture's colours: the nearest, unless a neighbour has it already.
fn snap(dots: &[[u8; 3]]) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut colours = dots.to_vec();
    colours.sort_unstable();
    colours.dedup();
    if colours.len() > 16 {
        return Err("the title picture has more than sixteen colours".into());
    }
    for cell in 0..(W / 8) * (H / 8) {
        let mut here: Vec<[u8; 3]> = (0..64).map(|i| dots[(cell / 40 * 8 + i / 8) * W + cell % 40 * 8 + i % 8]).collect();
        here.sort_unstable();
        here.dedup();
        if here.len() > 2 {
            return Err(format!("the title picture has more than two colours in the cell at column {}, row {}", cell % 40, cell / 40).into());
        }
    }
    let number: Vec<usize> = dots.iter().map(|d| colours.binary_search(d).unwrap_or(0)).collect();
    let mut count = [0.0f32; 16];
    let mut meets = [[0.0f32; 16]; 16];
    for (i, &c) in number.iter().enumerate() {
        count[c] += 1.0;
        for next in [(i % W + 1 < W).then_some(i + 1), (i + W < W * H).then_some(i + W)].into_iter().flatten() {
            let d = number[next];
            if d != c {
                meets[c][d] += 1.0;
                meets[d][c] += 1.0;
            }
        }
    }
    let far = |a: [f32; 3], b: [f32; 3]| (a[0] - b[0]).powi(2) + 4.0 * ((a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2));
    let own: Vec<[f32; 3]> = colours.iter().map(|&c| look::lab(c)).collect();
    let chips: [[f32; 3]; 16] = look::PALETTE.map(look::lab);
    let mut given: Vec<usize> = own.iter().map(|&c| (0..16).min_by(|&a, &b| far(c, chips[a]).total_cmp(&far(c, chips[b]))).unwrap_or(0)).collect();
    let mut order: Vec<usize> = (0..colours.len()).collect();
    order.sort_by(|&a, &b| count[b].total_cmp(&count[a]));
    for _ in 0..20 {
        for &c in &order {
            let cost = |t: usize| {
                let lost: f32 = (0..own.len()).filter(|&d| d != c && given[d] == t).map(|d| meets[c][d] * far(own[c], own[d]).sqrt()).sum();
                count[c] * far(own[c], chips[t]) + EDGE * lost
            };
            given[c] = (0..16).min_by(|&a, &b| cost(a).total_cmp(&cost(b))).unwrap_or(0);
        }
    }
    Ok(number.iter().map(|&c| given[c] as u8).collect())
}

#[cfg(test)]
mod tests {
    use super::{H, W, snap};

    #[test]
    fn two_colours_that_meet_stay_apart() {
        // two greys, both nearest to the chip's middle one, in stripes a dot wide
        let dots: Vec<[u8; 3]> = (0..W * H).map(|i| if i % 2 == 0 { [104; 3] } else { [120; 3] }).collect();
        let chip = snap(&dots).expect("two colours to a cell");
        assert_ne!(chip[0], chip[1]);
    }

    #[test]
    fn three_colours_in_a_cell_are_refused() {
        let dots: Vec<[u8; 3]> = (0..W * H).map(|i| [(i % 3) as u8 * 80, 0, 0]).collect();
        assert!(snap(&dots).is_err());
    }
}
