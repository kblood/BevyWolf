//! VGAHEAD/VGADICT/VGAGRAPH: the pictures and fonts of the status bar and the menus.
//!
//! Written from the public description of the format (ModdingWiki, "VGAGraph Format" and "Wolfenstein 3-D"): Huffman-packed
//! chunks, of which chunk 0 holds the size of every picture, the next ones are fonts, and then come the pictures.

use crate::reader::Reader;
use crate::{Result, fail};

const ROOT: usize = 254;
const NO_CHUNK: usize = 0xff_ffff;
const FONTS: usize = 2;

/// Palette indices, row by row from the top.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Glyph {
    pub width: usize,
    /// One byte per pixel; anything but 0 is ink.
    pub ink: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
pub struct Font {
    pub height: usize,
    glyphs: Vec<Glyph>,
}

impl Font {
    pub fn glyph(&self, letter: char) -> Option<&Glyph> {
        self.glyphs.get(letter as usize).filter(|glyph| glyph.width > 0)
    }

    pub fn measure(&self, text: &str) -> usize {
        text.chars().filter_map(|letter| self.glyph(letter)).map(|glyph| glyph.width).sum()
    }
}

/// The pictures of the status bar and the title. Releases number them differently, so they are found by their sizes and by
/// the order they always come in.
#[derive(Debug, Clone, Default)]
pub struct Hud {
    pub status_bar: usize,
    pub title: Option<usize>,
    /// The first of knife, pistol, machine gun, chain gun.
    pub weapons: usize,
    /// The first of empty, gold, silver.
    pub keys: usize,
    /// The blank; the digits 0 to 9 follow.
    pub digits: usize,
    /// The first of seven bands of health with three looks each; the dead face follows.
    pub faces: usize,
}

#[derive(Debug, Clone, Default)]
pub struct VgaGraph {
    pub fonts: Vec<Font>,
    pub pictures: Vec<Option<Picture>>,
    pub hud: Option<Hud>,
}

impl VgaGraph {
    pub fn parse(head: &[u8], dictionary: &[u8], graph: &[u8]) -> Result<Self> {
        if dictionary.len() < (ROOT + 1) * 4 {
            fail!("VGADICT is too short.");
        }
        let nodes: Vec<u16> = dictionary.chunks_exact(2).map(|word| u16::from_le_bytes([word[0], word[1]])).collect();
        let offsets: Vec<usize> = head.chunks_exact(3).map(|o| usize::from(o[0]) | usize::from(o[1]) << 8 | usize::from(o[2]) << 16).collect();
        let chunk = |index: usize| -> Option<Vec<u8>> {
            let start = *offsets.get(index).filter(|offset| **offset != NO_CHUNK)?;
            let end = offsets[index + 1..].iter().copied().find(|offset| *offset != NO_CHUNK).unwrap_or(graph.len());
            let length = Reader::new(graph, start).u32().ok()? as usize;
            (length <= 1 << 20).then(|| expand(graph.get(start + 4..end)?, &nodes, length)).flatten()
        };
        let Some(sizes) = chunk(0) else { fail!("VGAGRAPH has no table of pictures.") };
        let fonts = (1..=FONTS).filter_map(|index| parse_font(&chunk(index)?)).collect();
        let sizes = sizes.chunks_exact(4).map(|s| (usize::from(u16::from_le_bytes([s[0], s[1]])), usize::from(u16::from_le_bytes([s[2], s[3]]))));
        let pictures: Vec<_> = sizes
            .enumerate()
            .map(|(index, (width, height))| {
                let planes = chunk(1 + FONTS + index)?;
                (width % 4 == 0 && width * height > 0 && planes.len() >= width * height).then(|| join_planes(&planes, width, height))
            })
            .collect();
        let hud = find_hud(&pictures);
        Ok(Self { fonts, pictures, hud })
    }

    pub fn picture(&self, index: usize) -> Option<&Picture> {
        self.pictures.get(index)?.as_ref()
    }
}

/// A bit of 0 takes a node's first word, 1 its second, lowest bit first. Words from 256 on are other nodes.
fn expand(packed: &[u8], nodes: &[u16], length: usize) -> Option<Vec<u8>> {
    let mut output = Vec::with_capacity(length);
    let mut node = ROOT;
    for byte in packed {
        for bit in 0..8 {
            let word = usize::from(*nodes.get(node * 2 + usize::from(byte >> bit & 1))?);
            if word >= 256 {
                node = word - 256;
                continue;
            }
            output.push(word as u8);
            node = ROOT;
            if output.len() == length {
                return Some(output);
            }
        }
    }
    None
}

fn parse_font(bytes: &[u8]) -> Option<Font> {
    let mut reader = Reader::new(bytes, 0);
    let height = usize::from(reader.u16().ok()?);
    let starts: Vec<usize> = (0..256).map(|_| reader.u16().map(usize::from)).collect::<Result<_>>().ok()?;
    let widths = reader.take(256).ok()?;
    let glyph = |(start, width): (usize, &u8)| {
        let width = usize::from(*width);
        bytes.get(start..start + width * height).map_or_else(Glyph::default, |ink| Glyph { width, ink: ink.to_vec() })
    };
    Some(Font { height, glyphs: starts.into_iter().zip(widths).map(glyph).collect() })
}

/// Pictures are stored for the VGA's four planes: every fourth pixel together.
fn join_planes(planes: &[u8], width: usize, height: usize) -> Picture {
    let plane = width / 4 * height;
    let pixels = (0..width * height).map(|index| (index % width, index / width)).map(|(x, y)| planes[x % 4 * plane + y * (width / 4) + x / 4]).collect();
    Picture { width, height, pixels }
}

fn find_hud(pictures: &[Option<Picture>]) -> Option<Hud> {
    let size = |index: usize| pictures.get(index).and_then(Option::as_ref).map(|picture| (picture.width, picture.height));
    let run = |from: usize, count: usize, wanted: (usize, usize)| {
        (from..pictures.len()).find(|start| (*start..start + count).all(|index| size(index) == Some(wanted)))
    };
    let status_bar = run(0, 1, (320, 40))?;
    let weapons = run(status_bar, 4, (48, 24))?;
    let keys = run(weapons, 3, (8, 16))?;
    let digits = run(keys + 3, 11, (8, 16))?;
    let faces = run(digits, 22, (24, 32))?;
    Some(Hud { status_bar, title: run(0, 1, (320, 200)), weapons, keys, digits, faces })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn huffman_bits_are_read_lowest_first() {
        let mut nodes = vec![0; (ROOT + 1) * 2];
        // 0 is 'A'; 10 is 'B'; 11 is 'C'.
        nodes[ROOT * 2] = u16::from(b'A');
        nodes[ROOT * 2 + 1] = 256;
        nodes[0] = u16::from(b'B');
        nodes[1] = u16::from(b'C');
        assert_eq!(expand(&[0b0001_1010], &nodes, 4).unwrap(), b"ABCA");
        assert_eq!(expand(&[0], &nodes, 9), None);
    }

    #[test]
    fn planes_hold_every_fourth_pixel() {
        let picture = join_planes(&[0, 4, 1, 5, 2, 6, 3, 7], 8, 1);
        assert_eq!(picture.pixels, [0, 1, 2, 3, 4, 5, 6, 7]);
    }
}
