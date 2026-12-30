//! What the C64 should show for a picture of the PC, worked out from the picture's own colours. `colour` in main.rs
//! gives each dot a colour by itself; that loses the mortar between stones, a face in the status bar and the letters of
//! the title, where the chip has few shades or two colours to a cell. Here a whole wall page or cell is looked at.

/// The video chip's colours as Colodore measures them. Only used to judge which is near which.
pub const PALETTE: [[u8; 3]; 16] = [
    [0x00, 0x00, 0x00], [0xff, 0xff, 0xff], [0x81, 0x33, 0x38], [0x75, 0xce, 0xc8],
    [0x8e, 0x3c, 0x97], [0x56, 0xac, 0x4d], [0x2e, 0x2c, 0x9b], [0xed, 0xf1, 0x71],
    [0x8e, 0x50, 0x29], [0x55, 0x38, 0x00], [0xc4, 0x6c, 0x71], [0x4a, 0x4a, 0x4a],
    [0x7b, 0x7b, 0x7b], [0xa9, 0xff, 0x9f], [0x70, 0x6d, 0xeb], [0xb2, 0xb2, 0xb2],
];

/// Oklab: lightness, then two axes of hue.
pub fn lab(rgb: [u8; 3]) -> [f32; 3] {
    let [r, g, b] = rgb.map(|c| {
        let c = f32::from(c) / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    });
    let l = (0.412_221_47 * r + 0.536_332_55 * g + 0.051_445_993 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

// ---- walls ----

/// Families of hues, and for each the chip's colours from dark to light and where one step ends in the PC's lightness.
const RAMPS: [(&[u8], &[f32]); 8] = [
    (&[0, 11, 12, 15, 1], &[0.15, 0.44, 0.64, 1.02]), // grey
    (&[0, 6, 14], &[0.14, 0.44]),                     // blue
    (&[0, 11, 3], &[0.22, 0.50]),                     // teal
    (&[0, 9, 5, 13], &[0.20, 0.36, 0.72]),            // green
    (&[0, 9, 2, 10], &[0.18, 0.30, 0.66]),            // red
    (&[0, 9, 8, 10], &[0.22, 0.45, 0.76]),            // brown
    (&[0, 9, 8, 7], &[0.22, 0.42, 0.72]),             // yellow
    (&[0, 4, 10], &[0.17, 0.62]),                     // purple
];

fn family(c: [f32; 3]) -> usize {
    if c[1].hypot(c[2]) <= 0.035 {
        return 0;
    }
    match c[2].atan2(c[1]).to_degrees().rem_euclid(360.0) as u32 {
        40..85 => 5,
        85..118 => 6,
        118..165 => 3,
        165..230 => 2,
        230..295 => 1,
        295..345 => 7,
        _ => 4,
    }
}

/// The value a share of the way up a sorted list.
fn part(values: &[f32], share: f32) -> f32 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f32::total_cmp);
    let at = share * (sorted.len() - 1) as f32;
    let (low, high) = (at.floor() as usize, at.ceil() as usize);
    sorted[low] + (sorted[high] - sorted[low]) * (at - low as f32)
}

/// A wall page, `size` dots square, as 16 by 16 texels of the chip's colours. The family of hues is that of most of a
/// texel's dots, brown and red and green counting for a little more than grey, so that a thin rail stays. The step on its ramp comes from how light the texel is against the whole page, spread out a little,
/// so that stones, mortar and grain stay apart.
pub fn wall(rgba: &[u8], size: usize) -> [u8; 256] {
    let step = size / 16;
    let dots: Vec<[f32; 3]> = rgba.chunks(4).take(size * size).map(|p| lab([p[0], p[1], p[2]])).collect();
    let mean = dots.iter().map(|d| d[0]).sum::<f32>() / dots.len() as f32;
    let mut families = [0; 256];
    let mut light = [0.0f32; 256];
    for i in 0..256 {
        let texel: Vec<[f32; 3]> = (0..step * step).map(|k| dots[(i / 16 * step + k / step) * size + i % 16 * step + k % step]).collect();
        let mut counts = [0; 8];
        for &d in &texel {
            counts[family(d)] += 1;
        }
        families[i] = (0..8).rev().max_by_key(|&f| counts[f] * if f < 2 { 10 } else { 13 }).unwrap_or(0);
        light[i] = texel.iter().map(|d| d[0]).sum::<f32>() / texel.len() as f32;
    }
    let want: [f32; 256] = std::array::from_fn(|i| {
        let (x, y) = (i % 16, i / 16);
        let around = [(x, (y + 15) % 16), (x, (y + 1) % 16), ((x + 15) % 16, y), ((x + 1) % 16, y)];
        let blur = around.iter().map(|&(x, y)| light[y * 16 + x]).sum::<f32>() / 4.0;
        mean + 1.2 * (light[i] + 0.2 * (light[i] - blur) - mean)
    });
    let mut out = [0; 256];
    for (number, (ramp, edges)) in RAMPS.iter().enumerate() {
        let here: Vec<usize> = (0..256).filter(|&i| families[i] == number).collect();
        if here.is_empty() {
            continue;
        }
        let values: Vec<f32> = here.iter().map(|&i| want[i]).collect();
        let steps: Vec<usize> = values.iter().map(|&v| edges.iter().filter(|&&e| e < v).count()).collect();
        let main = (0..ramp.len()).rev().max_by_key(|&s| steps.iter().filter(|&&t| t == s).count()).unwrap_or(0);
        // nearly all in one step, though it has light and shade: the darkest sixth goes one step down
        let average = values.iter().sum::<f32>() / values.len() as f32;
        let spread = (values.iter().map(|v| (v - average).powi(2)).sum::<f32>() / values.len() as f32).sqrt();
        let one_step = steps.iter().filter(|&&s| s == main).count() as f32 > 0.88 * steps.len() as f32;
        let cut = (one_step && spread > 0.025 && main > 1).then(|| part(&values, 0.17));
        for ((&i, &value), &step) in here.iter().zip(&values).zip(&steps) {
            out[i] = ramp[if step == main && cut.is_some_and(|c| value < c) { main - 1 } else { step }];
        }
    }
    out
}

// ---- pictures with two colours to a cell ----

/// What a dot of a screen wants to look like, and how much it matters.
#[derive(Clone, Copy, PartialEq)]
pub struct Want {
    lab: [f32; 3],
    weight: f32,
}

/// How much more a wrong hue costs than a wrong lightness in a painted picture, and in a face.
pub const HUE: f32 = 2.2;
pub const FACE_HUE: f32 = 1.0;

impl Want {
    /// A dot that is one of the chip's colours.
    pub fn is(colour: u8) -> Self {
        let [l, a, b] = lab(PALETTE[usize::from(colour)]);
        Want { lab: [l, a, b], weight: 1.0 }
    }

    /// The same dot, no lighter than this colour of the chip's.
    pub fn no_lighter_than(mut self, colour: u8) -> Self {
        self.lab[0] = self.lab[0].min(lab(PALETTE[usize::from(colour)])[0]);
        self
    }
}

/// Strong red, orange and light skin have no near colour: red is aimed at the chip's red and not its pink, orange hair
/// and light skin a step down, so that they take the chip's browns and skin colours and not pink, grey or white.
fn aim([r, g, b]: [u8; 3]) -> [f32; 3] {
    let mut c = lab([r, g, b]);
    let (red, green, blue) = (f32::from(r), f32::from(g), f32::from(b));
    if r > 90 && green.min(blue) < 0.35 * red && green < 0.45 * red {
        c = [c[0] * 0.82, c[1] * 0.85, c[2] * 0.85];
    }
    if r > 150 && green > 0.55 * red && green < 0.82 * red && blue < 0.95 * green && blue > 0.3 * red {
        c[0] *= 0.86;
    }
    if r > 110 && blue < 0.35 * red && green > 0.2 * red && green < 0.62 * red {
        c[0] *= 0.8;
    }
    c
}

/// The mean around each dot, as far as `reach`, the edges repeated.
fn blurred(values: &[f32], width: usize, reach: isize) -> Vec<f32> {
    let height = values.len() / width;
    let count = ((2 * reach + 1) * (2 * reach + 1)) as f32;
    (0..values.len())
        .map(|i| {
            let (x, y) = ((i % width) as isize, (i / width) as isize);
            let mut sum = 0.0;
            for dy in -reach..=reach {
                for dx in -reach..=reach {
                    sum += values[(y + dy).clamp(0, height as isize - 1) as usize * width + (x + dx).clamp(0, width as isize - 1) as usize];
                }
            }
            sum / count
        })
        .collect()
}

/// A painted picture: more contrast, a little lighter and sharpened, as the chip's greys are far apart and a cell has
/// only two of them; dots on an outline count for more.
pub fn painted(dots: &[[u8; 3]], width: usize) -> Vec<Want> {
    let mut seen: Vec<[f32; 3]> = dots.iter().map(|&d| aim(d)).collect();
    let mean = seen.iter().map(|c| c[0]).sum::<f32>() / seen.len() as f32;
    for c in &mut seen {
        *c = [mean + 1.2 * (c[0] - mean), c[1], c[2]];
    }
    let light: Vec<f32> = seen.iter().map(|c| c[0]).collect();
    let (around, beside) = (blurred(&light, width, 2), blurred(&light, width, 1));
    seen.iter()
        .zip(around.iter().zip(&beside))
        .map(|(&[l, a, b], (&near, &next))| Want { lab: [l + 0.5 * (l - next) + 0.035, a, b], weight: 1.0 + 1.2 * ((l - near).abs() / 0.2).min(1.5) })
        .collect()
}

/// A face: eyes, brows and mouth sharpened, hair and blood kept apart from the skin. For `FACE`'s colours only.
pub fn face(dots: &[[u8; 3]], width: usize) -> Vec<Want> {
    let seen: Vec<[f32; 3]> = dots.iter().map(|&d| lab(d)).collect();
    let light: Vec<f32> = seen.iter().map(|c| c[0]).collect();
    let around = blurred(&light, width, 1);
    dots.iter()
        .zip(&seen)
        .zip(&around)
        .map(|((&[r, g, b], &lab), &near)| {
            let (red, green, blue) = (f32::from(r), f32::from(g), f32::from(b));
            let mut l = 0.6 + 1.2 * (lab[0] + 0.4 * (lab[0] - near) - 0.6);
            if r > 120 && green > 0.45 * red && green < 0.85 * red && blue < 0.95 * green {
                l -= 0.06;
            }
            if r > 110 && blue < 0.3 * red && green > 0.2 * red && green < 0.62 * red {
                l -= 0.1; // orange hair
            }
            if r > 90 && green < 0.2 * red && blue < 0.2 * red {
                l -= 0.12; // blood
            }
            Want { lab: [l, lab[1], lab[2]], weight: 1.0 }
        })
        .collect()
}

/// The colours a face may be painted in: black, brown, orange, light red, red and two greys.
pub const FACE: &[u8] = &[0, 9, 8, 10, 2, 11, 12];
/// With white and light grey: for white cloth on a face.
pub const FACE_AND_WHITE: &[u8] = &[0, 9, 8, 10, 2, 11, 12, 1, 15];
pub const ALL: &[u8] = &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];

/// The two colours of `allowed` that show a cell best: its bitmap, a set bit for the first of them, and the byte for
/// screen memory. A wrong hue counts `hue` times as much as a wrong lightness.
pub fn fit(cell: &[Want; 64], allowed: &[u8], hue: f32) -> ([u8; 8], u8) {
    let weigh = |c: [f32; 3]| [c[0], hue * c[1], hue * c[2]];
    let apart = |a: [f32; 3], b: [f32; 3]| (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>();
    let cost: Vec<[f32; 16]> = cell
        .iter()
        .map(|want| {
            let seen = weigh(want.lab);
            std::array::from_fn(|c| apart(seen, weigh(lab(PALETTE[c]))))
        })
        .collect();
    let mut best = (f32::MAX, 0, 0);
    for (i, &a) in allowed.iter().enumerate() {
        for &b in &allowed[i..] {
            let sum: f32 = cost.iter().zip(cell).map(|(c, want)| want.weight * c[usize::from(a)].min(c[usize::from(b)])).sum();
            if sum < best.0 {
                best = (sum, a, b);
            }
        }
    }
    let (_, fore, back) = best;
    let bits = std::array::from_fn(|y| (0..8).fold(0, |byte, x| byte | u8::from(cost[y * 8 + x][usize::from(fore)] <= cost[y * 8 + x][usize::from(back)]) << (7 - x)));
    (bits, fore << 4 | back)
}

// ---- BJ in the status bar ----

/// What each dot of the status bar's face should be: a chip colour and how much it matters. The PC's shades are sorted
/// into eyes, blood, hair and skin first, because the colour that is merely nearest gives grey skin and pink hair.
pub fn portrait(dots: &[[u8; 3]], width: usize) -> Vec<(u8, f32)> {
    let light: Vec<f32> = dots.iter().map(|&d| lab(d)[0]).collect();
    let around = blurred(&light, width, 1);
    let blue = |[r, g, b]: [u8; 3]| b > r && b > g && i32::from(r) < i32::from(g) + 40 && b > 60;
    (0..dots.len())
        .map(|i| {
            let [r, g, b] = dots[i];
            let (red, green, blue_of) = (f32::from(r), f32::from(g), f32::from(b));
            let dim = green < 0.25 * red && blue_of < 0.25 * red;
            let grey = r.max(g).max(b) - r.min(g).min(b);
            let x = i % width;
            let beside_iris = (x > 0 && blue(dots[i - 1])) || (x + 1 < width && blue(dots[i + 1]));
            if blue(dots[i]) {
                (6, 14.0)
            } else if beside_iris && light[i] > 0.6 && grey < 60 {
                (1, 14.0) // the white of an eye
            } else if dim && r < 140 {
                (8, 1.0) // deep shade, not blood
            } else if grey < 16 {
                match light[i] {
                    _ if r == g && g == b && (68..=72).contains(&r) => (11, 3.0), // behind the head
                    l if l < 0.36 => (0, 2.0),
                    l if l < 0.48 => (11, 1.0),
                    l if l < 0.65 => (12, 1.0),
                    l if l < 0.93 => (15, 1.0),
                    _ => (15, 2.0),
                }
            } else if r > 100 && blue_of > 0.6 * red && green < 0.5 * red {
                (4, 2.0) // a black eye
            } else if dim {
                (2, 20.0)
            } else if blue_of < 0.3 * red {
                (if light[i] < 0.62 { 9 } else { 8 }, 1.0) // hair
            } else {
                // skin, sharpened so that nose and mouth stay
                let shade = light[i] + 0.25 * (light[i] - around[i]);
                let colour = match shade {
                    s if s < 0.50 => 9,
                    s if s < 0.71 => 8,
                    s if s < 0.91 => 10,
                    s if s < 0.97 => 15,
                    _ => 1,
                };
                (colour, 1.0)
            }
        })
        .collect()
}

/// What it costs to show a dot in another colour than it wants. A strong colour out of place costs more than its
/// distance says: a blue dot on a cheek is seen at once.
fn stray(want: u8, shown: u8) -> f32 {
    const EXTRA: [f32; 16] = [0.0, 0.10, 0.03, 0.2, 0.12, 0.2, 0.12, 0.08, 0.0, 0.0, 0.0, 0.025, 0.02, 0.2, 0.14, 0.0];
    if want == shown {
        return 0.0;
    }
    let (a, b) = (lab(PALETTE[usize::from(want)]), lab(PALETTE[usize::from(shown)]));
    let apart = (a[0] - b[0]).powi(2) + (1.6 * (a[1] - b[1])).powi(2) + (1.6 * (a[2] - b[2])).powi(2);
    apart + EXTRA[usize::from(shown)]
}

/// A cell that has two sprites over it, of the colours `over`: the two colours of its own that serve it best, and for
/// each dot which of the four shows it (0 and 1 the cell's own, 2 and 3 the sprites').
pub fn under_sprites(cell: &[(u8, f32); 64], over: [u8; 2]) -> ((u8, u8), [usize; 64]) {
    let cost: Vec<[f32; 16]> = cell.iter().map(|&(want, _)| std::array::from_fn(|c| stray(want, c as u8))).collect();
    let [c, d] = over.map(usize::from);
    let mut best = (f32::MAX, 0, 0);
    for a in 0..16 {
        for b in a..16 {
            let sum: f32 = cost.iter().zip(cell).map(|(k, &(_, weight))| weight * k[a].min(k[b]).min(k[c]).min(k[d])).sum();
            if sum < best.0 {
                best = (sum, a, b);
            }
        }
    }
    let (_, a, b) = best;
    let shown = std::array::from_fn(|i| [a, b, c, d].iter().enumerate().min_by(|x, y| cost[i][*x.1].total_cmp(&cost[i][*y.1])).map_or(0, |x| x.0));
    ((a as u8, b as u8), shown)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wall_of_one_colour_stays_one_colour() {
        let page: Vec<u8> = (0..64 * 64).flat_map(|_| [128, 128, 128, 255]).collect();
        let texels = wall(&page, 64);
        assert!(texels.iter().all(|&t| t == texels[0]), "{texels:?}");
    }

    #[test]
    fn dark_lines_show_in_a_wall() {
        // light stone with a dark line every sixteen dots
        let page: Vec<u8> = (0..64 * 64).flat_map(|i| if i / 64 % 16 < 2 { [40, 40, 40, 255] } else { [170, 170, 170, 255] }).collect();
        let texels = wall(&page, 64);
        assert_ne!(texels[0], texels[2 * 16]);
    }

    #[test]
    fn sprites_give_a_cell_two_colours_more() {
        let cell: [(u8, f32); 64] = std::array::from_fn(|i| ([0, 9, 10, 11][i % 4], 1.0));
        let ((a, b), shown) = under_sprites(&cell, [0, 9]);
        assert_eq!((a, b), (10, 11));
        assert_eq!(&shown[..4], &[2, 3, 0, 1]);
    }

    #[test]
    fn a_cell_of_two_chip_colours_is_shown_as_it_is() {
        let cell: [Want; 64] = std::array::from_fn(|i| Want::is(if i % 8 < 3 { 6 } else { 15 }));
        let (bits, pair) = fit(&cell, ALL, HUE);
        assert_eq!((pair, bits), (6 << 4 | 15, [0b1110_0000; 8]));
    }
}
