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
    pub help: Vec<HelpPage>,
}

/// One page of "Read This!", placed on the 320 x 200 screen.
#[derive(Debug, Clone, Default)]
pub struct HelpPage {
    pub words: Vec<HelpWord>,
    pub pictures: Vec<(usize, usize, usize)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpWord {
    pub x: usize,
    pub y: usize,
    pub colour: u8,
    pub text: String,
}

/// Control-panel artwork recognised by runs of picture sizes in the VGA archive.
#[derive(Clone, Copy)]
pub struct MenuArt {
    pub options: usize,
    pub cursor: usize,
    pub skills: usize,
    pub episodes: usize,
    pub intermission: Option<usize>,
    pub advisory: Option<usize>,
    pub credits: Option<usize>,
    pub scores: Option<usize>,
    pub ready: Option<usize>,
}

impl MenuArt {
    /// A picture by its number in WolfSharp's catalogue (`WL6.xml`), where the options heading is number 7.
    pub fn numbered(self, number: usize) -> usize {
        (self.options + number).saturating_sub(7)
    }

    pub fn tally_glyph(self, ch: char) -> Option<usize> {
        let offset = match ch {
            ':' => 1,
            '0'..='9' => 2 + ch as usize - '0' as usize,
            '%' => 12,
            'A'..='Z' => 13 + ch as usize - 'A' as usize,
            '!' => 39,
            '\'' => 40,
            _ => return None,
        };
        Some(self.intermission? + offset)
    }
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
        let mut vga = Self { fonts, pictures, hud, help: Vec::new() };
        // WolfSharp's WL6/WL1 catalogs identify the help chunk beyond the picture table.
        // Editions containing only the external article can still supply HELPART separately.
        if let Some(data) = vga.menu_art().and_then(|art| {
            let help = match (art.options, vga.pictures.len()) {
                (7, 132) => 138,
                (19, 144) => 150,
                _ => return None,
            };
            chunk(help)
        }) {
            vga.set_help(&data);
        }
        Ok(vga)
    }

    pub fn picture(&self, index: usize) -> Option<&Picture> {
        self.pictures.get(index)?.as_ref()
    }

    pub fn menu_art(&self) -> Option<MenuArt> {
        let size = |i| self.picture(i).map(|p| (p.width, p.height));
        let hud = self.hud.as_ref()?;
        let limit = hud.status_bar;
        let options = (0..limit).find(|&i| size(i) == Some((152, 48)) && [i + 1, i + 2].into_iter().all(|i| size(i) == Some((24, 16))))?;
        let skills = (options + 3..limit).find(|&i| (i..i + 4).all(|i| size(i) == Some((24, 32))))?;
        let episodes = (skills + 4..limit).find(|&i| size(i) == Some((48, 24)))?;
        let intermission = (episodes..limit).find(|&i| size(i) == Some((104, 88)));
        let sized = |index, dimensions| (size(index) == Some(dimensions)).then_some(index);
        Some(MenuArt {
            options, cursor: options + 1, skills, episodes, intermission,
            advisory: hud.title.and_then(|i| sized(i + 1, (88, 64))),
            credits: hud.title.and_then(|i| sized(i + 2, (320, 200))),
            scores: hud.title.and_then(|i| sized(i + 3, (224, 56))),
            ready: sized(hud.status_bar + 48, (224, 48)),
        })
    }

    pub fn set_help(&mut self, data: &[u8]) {
        let Some(font) = self.fonts.first() else { return };
        let pages = read_help(data, font, |id| self.picture(id).map(|picture| (picture.width, picture.height)));
        if !pages.is_empty() {
            self.help = pages;
        }
    }
}

const TOP: usize = 16;
const ROW: usize = 10;
const ROWS: usize = 15;
const MARGIN: usize = 16;
const SPACE: usize = 7;

/// Lay out a local article. The caret commands and measures are those of WolfSharp's `ArticleLayoutEngine`
/// (GPL-3.0-or-later): `^P` page, `^E` end, `^Chh` colour, `^Gy,x,n` picture, `^Ly,x` position.
fn read_help(data: &[u8], font: &Font, picture_size: impl Fn(usize) -> Option<(usize, usize)>) -> Vec<HelpPage> {
    let data = String::from_utf8_lossy(data);
    if !data.trim_start().starts_with("^P") || !data.contains("^E") {
        return Vec::new();
    }
    let article = data.split("^E").next().unwrap_or_default();
    article.split("^P").skip(1).map(|section| layout_page(section, font, &picture_size)).collect()
}

fn layout_page(section: &str, font: &Font, picture_size: &impl Fn(usize) -> Option<(usize, usize)>) -> HelpPage {
    let mut page = HelpPage::default();
    let (mut left, mut right) = ([MARGIN; ROWS], [320 - MARGIN; ROWS]);
    let (mut x, mut row, mut colour) = (MARGIN, 0, 0);
    // The rest of the line that began the page is not part of it.
    for line in section.split_inclusive('\n').skip(1) {
        let mut rest = line.trim_end_matches(['\r', '\n']);
        let mut ended = true;
        while !rest.is_empty() {
            if let Some(command) = rest.strip_prefix('^') {
                let mut chars = command.chars();
                let Some(name) = chars.next() else { break };
                let arguments = chars.as_str();
                let numbers = || arguments.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse::<usize>().ok());
                match name.to_ascii_uppercase() {
                    'C' => {
                        colour = arguments.get(..2).and_then(|hex| u8::from_str_radix(hex, 16).ok()).unwrap_or(colour);
                        rest = arguments.get(2..).unwrap_or_default();
                        continue;
                    }
                    '>' => {
                        x = 160;
                        rest = arguments;
                        continue;
                    }
                    'G' | 'T' => {
                        let mut n = numbers();
                        if let (Some(y), Some(px), Some(chunk)) = (n.next(), n.next(), n.next())
                            && let Some(id) = chunk.checked_sub(1 + FONTS)
                            && let Some((width, height)) = picture_size(id)
                        {
                            page.pictures.push((px & !7, y, id));
                            let first = y.saturating_sub(TOP) / ROW;
                            let last = ((y + height).saturating_sub(TOP) / ROW).min(ROWS - 1);
                            for r in first..=last {
                                if px + width / 2 > 160 {
                                    right[r] = px.saturating_sub(8);
                                } else {
                                    left[r] = px + width + 8;
                                }
                            }
                            x = x.max(left[row.min(ROWS - 1)]);
                        }
                    }
                    'L' => {
                        let mut n = numbers();
                        if let (Some(y), Some(px)) = (n.next(), n.next()) {
                            row = (y.saturating_sub(TOP) / ROW).min(ROWS - 1);
                            x = px;
                        }
                    }
                    _ => {}
                }
                // These commands take the rest of their line, newline included.
                ended = false;
                break;
            }
            if let Some(after) = rest.strip_prefix('\t') {
                x = (x + 8) & !7;
                rest = after;
            } else if rest.starts_with(|c: char| c <= ' ') {
                rest = &rest[1..];
            } else {
                let end = rest.find(|c: char| c <= ' ').unwrap_or(rest.len());
                let (word, mut after) = rest.split_at(end);
                let width = font.measure(word);
                while row < ROWS && x + width > right[row] {
                    row += 1;
                    x = left.get(row).copied().unwrap_or(MARGIN);
                }
                if row >= ROWS {
                    return page;
                }
                page.words.push(HelpWord { x, y: TOP + row * ROW, colour, text: word.to_owned() });
                x += width;
                while let Some(next) = after.strip_prefix(' ') {
                    x += SPACE;
                    after = next;
                }
                rest = after;
            }
        }
        if ended {
            row += 1;
            if row >= ROWS {
                break;
            }
            x = left[row];
        }
    }
    page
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

    #[test]
    fn help_articles_are_placed_around_their_pictures() {
        let font = Font { height: 10, glyphs: vec![Glyph { width: 8, ink: Vec::new() }; 256] };
        let text = b"^P\n^G16,8,7\n^C4FA guide.\n^P\nMore.\n^E";
        let pages = read_help(text, &font, |id| (id == 4).then_some((40, 20)));
        assert_eq!(pages.len(), 2);
        assert_eq!(pages[0].pictures, [(8, 16, 4)]);
        assert_eq!(pages[0].words[0], HelpWord { x: 56, y: 16, colour: 0x4f, text: "A".into() });
        assert_eq!(pages[0].words[1].x, 71);
        assert_eq!((pages[1].words[0].x, pages[1].words[0].y), (16, 16));
        assert!(read_help(b"invalid article", &font, |_| None).is_empty());
    }
}
