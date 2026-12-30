//! A still picture with sixteen colours of its own, for the C64 Ultimate, whose program may set what the colour
//! numbers look like (asm/front.s). It is still a high resolution bitmap with two colours to a cell.
//!
//! The colours are found by turns: every cell takes the two of the sixteen that show it best, then every colour moves
//! to the average of the dots shown with it. A flat stretch of the picture counts many times over, so that the ink of
//! the letters does not spill into the ground around them.

const W: usize = 320;
const H: usize = 200;
/// How much more a wrong colour costs on a dot whose eight neighbours are all like it.
const FLAT: f32 = 12.0;
/// How much more a wrong hue costs than a wrong lightness.
const HUE: f32 = 2.0;
const ROUNDS: usize = 10;

/// The C64 Ultimate's default colours (GideonZ/1541ultimate, u64_config.cc): where the search begins.
pub const ULTIMATE: [[u8; 3]; 16] = [
    [0x00, 0x00, 0x00], [0xf7, 0xf7, 0xf7], [0x8d, 0x2f, 0x34], [0x6a, 0xd4, 0xcd],
    [0x98, 0x35, 0xa4], [0x4c, 0xb4, 0x42], [0x2c, 0x29, 0xb1], [0xef, 0xef, 0x5d],
    [0x98, 0x4e, 0x20], [0x5b, 0x38, 0x00], [0xd1, 0x67, 0x6d], [0x4a, 0x4a, 0x4a],
    [0x7b, 0x7b, 0x7b], [0x9f, 0xef, 0x93], [0x6d, 0x6a, 0xef], [0xb2, 0xb2, 0xb2],
];

pub struct Picture {
    /// Red, green and blue of the sixteen colours, as the Command Interface takes them. Colour 0 is black.
    pub palette: [u8; 48],
    pub bitmap: Vec<u8>,
    pub colours: Vec<u8>,
}

fn linear(c: u8) -> f32 {
    let c = f32::from(c) / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn gamma(c: f32) -> u8 {
    let c = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (c * 255.0).round().clamp(0.0, 255.0) as u8
}

/// Oklab, the two hue axes stretched by `hue`.
fn lab(c: [u8; 3], hue: f32) -> [f32; 3] {
    let [r, g, b] = c.map(linear);
    let l = (0.412_221_47 * r + 0.536_332_55 * g + 0.051_445_993 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        hue * (1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s),
        hue * (0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s),
    ]
}

fn apart(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|i| (a[i] - b[i]) * (a[i] - b[i])).sum()
}

/// The colour number of every dot with these sixteen colours, two to a cell, and what is wrong with it all.
fn encode(wanted: &[[f32; 3]], weight: &[f32], palette: &[[u8; 3]; 16]) -> (Vec<u8>, f32) {
    let shown = palette.map(|c| lab(c, HUE));
    let mut out = vec![0; W * H];
    let mut wrong = 0.0;
    for cell in 0..(W / 8) * (H / 8) {
        let dots: [usize; 64] = std::array::from_fn(|i| (cell / 40 * 8 + i / 8) * W + cell % 40 * 8 + i % 8);
        let cost: [[f32; 16]; 64] = std::array::from_fn(|i| std::array::from_fn(|c| weight[dots[i]] * apart(wanted[dots[i]], shown[c])));
        let mut best = (f32::MAX, 0, 0);
        for a in 0..16 {
            for b in a..16 {
                let sum: f32 = cost.iter().map(|c| c[a].min(c[b])).sum();
                if sum < best.0 {
                    best = (sum, a, b);
                }
            }
        }
        let (sum, a, b) = best;
        wrong += sum;
        for (i, &at) in dots.iter().enumerate() {
            out[at] = if cost[i][a] <= cost[i][b] { a } else { b } as u8;
        }
    }
    (out, wrong)
}

/// Where the search may start: the Ultimate's colours, or the picture's most frequent ones that are not alike.
fn starts(picture: &[[u8; 3]]) -> [[[u8; 3]; 16]; 2] {
    let mut counts = std::collections::BTreeMap::<[u8; 3], usize>::new();
    for c in picture {
        *counts.entry(c.map(|v| v & 0xf0)).or_default() += 1;
    }
    let mut common: Vec<_> = counts.into_iter().collect();
    common.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut spread = vec![[0; 3]];
    for (c, _) in common {
        if spread.len() < 16 && spread.iter().all(|&o| apart(lab(o, 1.0), lab(c, 1.0)) > 0.006) {
            spread.push(c);
        }
    }
    let missing = 16 - spread.len();
    spread.extend_from_slice(&ULTIMATE[..missing]);
    [ULTIMATE, std::array::from_fn(|i| spread[i])]
}

/// `picture` is 320 by 200.
pub fn fit(picture: &[[u8; 3]]) -> Picture {
    assert_eq!(picture.len(), W * H);
    let wanted: Vec<[f32; 3]> = picture.iter().map(|&c| lab(c, HUE)).collect();
    let weight: Vec<f32> = (0..W * H)
        .map(|i| {
            let (x, y) = (i % W, i / W);
            let flat = (y.saturating_sub(1)..(y + 2).min(H)).all(|ny| (x.saturating_sub(1)..(x + 2).min(W)).all(|nx| picture[ny * W + nx] == picture[i]));
            if flat { FLAT } else { 1.0 }
        })
        .collect();
    // A picture with room for all its colours beside black needs no search.
    let mut all = picture.to_vec();
    all.sort_unstable();
    all.dedup();
    all.retain(|&c| c != [0; 3]);
    let exact = (all.len() < 16).then(|| {
        let palette: [[u8; 3]; 16] = std::array::from_fn(|i| if i == 0 { [0; 3] } else { all.get(i - 1).copied().unwrap_or([0; 3]) });
        (0.0, palette, encode(&wanted, &weight, &palette).0)
    });
    let tries = if exact.is_some() { Vec::new() } else { starts(picture).to_vec() };
    let mut best = exact.unwrap_or((f32::MAX, ULTIMATE, Vec::new()));
    for mut palette in tries {
        palette[0] = [0; 3];
        for _ in 0..ROUNDS {
            let (out, wrong) = encode(&wanted, &weight, &palette);
            let mut sum = [[0f64; 4]; 16];
            for (i, &c) in out.iter().enumerate() {
                let w = f64::from(weight[i]);
                for k in 0..3 {
                    sum[usize::from(c)][k] += w * f64::from(linear(picture[i][k]));
                }
                sum[usize::from(c)][3] += w;
            }
            if wrong < best.0 {
                best = (wrong, palette, out);
            }
            // Black stays where it is: the border has it.
            for (colour, s) in palette.iter_mut().zip(sum).skip(1) {
                if s[3] > 0.0 {
                    *colour = std::array::from_fn(|k| gamma((s[k] / s[3]) as f32));
                }
            }
        }
    }
    let (_, palette, out) = best;

    let (mut bitmap, mut colours) = (Vec::with_capacity(8000), Vec::with_capacity(1000));
    for cell in 0..1000 {
        let dot = |i: usize| out[(cell / 40 * 8 + i / 8) * W + cell % 40 * 8 + i % 8];
        let ink = dot(0);
        let ground = (1..64).map(dot).find(|&c| c != ink).unwrap_or(ink);
        for row in 0..8 {
            bitmap.push((0..8).fold(0u8, |byte, x| byte | if dot(row * 8 + x) == ink { 0x80 >> x } else { 0 }));
        }
        colours.push(ink << 4 | ground);
    }
    Picture { palette: std::array::from_fn(|i| palette[i / 3][i % 3]), bitmap, colours }
}

#[cfg(test)]
mod tests {
    use super::{H, W, fit};

    fn shown(p: &super::Picture, x: usize, y: usize) -> [u8; 3] {
        let cell = y / 8 * 40 + x / 8;
        let set = p.bitmap[cell * 8 + y % 8] & (0x80 >> (x % 8)) != 0;
        let c = usize::from(if set { p.colours[cell] >> 4 } else { p.colours[cell] & 15 });
        std::array::from_fn(|k| p.palette[c * 3 + k])
    }

    #[test]
    fn a_picture_that_fits_the_cells_is_kept() {
        let colours = [[0, 0, 0], [200, 30, 30], [20, 40, 180], [90, 90, 90]];
        // Stripes of two colours in every cell, other pairs further down.
        let picture: Vec<[u8; 3]> = (0..W * H).map(|i| colours[(i % W) / 2 % 2 + if i / W < 96 { 0 } else { 2 }]).collect();
        let fitted = fit(&picture);
        assert_eq!(&fitted.palette[..3], &[0, 0, 0]);
        assert_eq!((fitted.bitmap.len(), fitted.colours.len()), (8000, 1000));
        for i in 0..W * H {
            let (got, wanted) = (shown(&fitted, i % W, i / W), picture[i]);
            assert!((0..3).all(|k| got[k].abs_diff(wanted[k]) <= 2), "dot {i}: {got:?} for {wanted:?}");
        }
    }
}
