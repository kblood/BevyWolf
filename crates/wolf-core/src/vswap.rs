use std::collections::HashMap;
use std::ops::Range;

use crate::palette::{Palette, wolf3d_palette};
use crate::reader::Reader;
use crate::{Result, fail};

/// A decoded wall or sprite, row by row from the top.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PixelPage {
    pub size: usize,
    pub rgba: Vec<u8>,
}

/// Per-game format switches, supplied by the XML definitions.
#[derive(Debug, Clone)]
pub struct VSwapOptions {
    pub palette: Palette,
    pub wall_palettes: HashMap<usize, Palette>,
    /// Lower-case sound name to digitized sound number.
    pub digital_sounds: HashMap<String, usize>,
    pub sample_rate: u32,
    pub sprite_size: usize,
    pub four_byte_page_lengths: bool,
    pub rle_sprites: bool,
}

impl Default for VSwapOptions {
    fn default() -> Self {
        Self {
            palette: wolf3d_palette(),
            wall_palettes: HashMap::new(),
            digital_sounds: HashMap::new(),
            sample_rate: 7042,
            sprite_size: 64,
            four_byte_page_lengths: false,
            rle_sprites: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct VSwap {
    pub options: VSwapOptions,
    pub page_count: usize,
    pub sprite_page: usize,
    pub sound_page: usize,
    /// The file as read. Pages and sounds are parts of it, so a small machine holds them once.
    data: Vec<u8>,
    pages: Vec<Option<Range<usize>>>,
    sounds: HashMap<usize, Range<usize>>,
}

impl VSwap {
    pub fn parse(bytes: &[u8], options: VSwapOptions) -> Result<Self> {
        Self::from_vec(bytes.to_vec(), options)
    }

    /// As `parse`, keeping the buffer it is given instead of a copy.
    pub fn from_vec(data: Vec<u8>, options: VSwapOptions) -> Result<Self> {
        let bytes = data.as_slice();
        if options.sprite_size == 0 || options.sample_rate == 0 {
            fail!("VSWAP sprite size and sample rate must be positive.");
        }
        let mut reader = Reader::new(bytes, 0);
        let page_count = usize::from(reader.u16()?);
        let sprite_page = usize::from(reader.u16()?);
        let sound_page = usize::from(reader.u16()?);
        if page_count == 0 || sprite_page > sound_page || sound_page > page_count {
            fail!("VSWAP header has invalid page ranges.");
        }
        let offsets = (0..page_count).map(|_| reader.u32().map(|offset| offset as usize)).collect::<Result<Vec<_>>>()?;
        let lengths = (0..page_count)
            .map(|_| if options.four_byte_page_lengths { reader.u32().map(|length| length as usize) } else { reader.u16().map(usize::from) })
            .collect::<Result<Vec<_>>>()?;
        let mut pages = Vec::with_capacity(sound_page);
        for index in 0..sound_page {
            let (offset, length) = (offsets[index], lengths[index]);
            if offset == 0 || length == 0 {
                pages.push(None);
                continue;
            }
            if bytes.get(offset..offset + length).is_none() {
                fail!("VSWAP page {index} is outside the file.");
            }
            pages.push(Some(offset..offset + length));
        }
        let sounds = read_digital_sounds(bytes, &offsets, sound_page);
        Ok(Self { options, page_count, sprite_page, sound_page, data, pages, sounds })
    }

    fn raw(&self, number: usize) -> Option<&[u8]> {
        Some(&self.data[self.pages.get(number)?.clone()?])
    }

    /// Decodes a wall or sprite page; `None` when the page is absent from this release.
    pub fn page(&self, number: usize) -> Option<PixelPage> {
        let raw = self.raw(number)?;
        let options = &self.options;
        if number < self.sprite_page {
            decode_square(raw, options.wall_palettes.get(&number).unwrap_or(&options.palette), false)
        } else if options.rle_sprites {
            decode_sprite(raw, options.sprite_size, &options.palette)
        } else {
            decode_square(raw, &options.palette, true)
        }
        .ok()
    }

    /// Wall texels in palette order, stored top to bottom within each column.
    pub(crate) fn wall_indices(&self, number: usize) -> Option<(usize, &[u8])> {
        let raw = self.raw(number)?;
        // Asked for every column of every picture, and the usual size needs no square root.
        let size = if raw.len() == 64 * 64 { 64 } else { raw.len().isqrt() };
        (number < self.sprite_page && size * size == raw.len()).then_some((size, raw))
    }

    /// Visits the opaque runs of an indexed sprite, without expanding it to RGBA.
    pub(crate) fn sprite_runs(&self, number: usize, mut run: impl FnMut(usize, usize, &[u8])) -> Result<usize> {
        let Some(raw) = self.raw(number).filter(|_| number >= self.sprite_page) else {
            fail!("Sprite page {number} is absent.");
        };
        if self.options.rle_sprites {
            visit_sprite_runs(raw, self.options.sprite_size, run)?;
            return Ok(self.options.sprite_size);
        }
        let size = raw.len().isqrt();
        if size * size != raw.len() {
            fail!("Page length {} is not square.", raw.len());
        }
        for (x, column) in raw.chunks_exact(size).enumerate() {
            let mut y = 0;
            while y < size {
                if column[y] == 255 {
                    y += 1;
                    continue;
                }
                let end = column[y..].iter().position(|&pixel| pixel == 255).map_or(size, |end| y + end);
                run(x, y, &column[y..end]);
                y = end;
            }
        }
        Ok(size)
    }

    pub fn digital_sound(&self, number: usize) -> Option<&[u8]> {
        self.sounds.get(&number).map(|range| &self.data[range.clone()])
    }

    /// Unsigned 8-bit samples of a named sound.
    pub fn digital_sound_by_name(&self, name: &str) -> Option<&[u8]> {
        self.digital_sound(*self.options.digital_sounds.get(&name.to_lowercase())?)
    }
}

fn read_digital_sounds(bytes: &[u8], offsets: &[usize], sound_page: usize) -> HashMap<usize, Range<usize>> {
    let mut sounds = HashMap::new();
    let (Some(&start), Some(&table)) = (offsets.get(sound_page), offsets.last()) else { return sounds };
    if table < start || table > bytes.len() {
        return sounds;
    }
    for (index, entry) in bytes[table..].chunks_exact(4).enumerate() {
        let page = usize::from(u16::from_le_bytes([entry[0], entry[1]]));
        let length = usize::from(u16::from_le_bytes([entry[2], entry[3]]));
        let Some(&offset) = offsets.get(sound_page + page) else { continue };
        if length == 0 || offset < start {
            continue;
        }
        if bytes.get(offset..offset + length).is_some() {
            sounds.insert(index, offset..offset + length);
        }
    }
    sounds
}

/// Raw column-major pixels: every wall, and the sprites of variants that store them uncompressed.
pub fn decode_square(raw: &[u8], palette: &Palette, transparent: bool) -> Result<PixelPage> {
    let size = (raw.len() as f64).sqrt().round() as usize;
    if size * size != raw.len() {
        fail!("Page length {} is not square.", raw.len());
    }
    let mut rgba = vec![0; raw.len() * 4];
    for (index, &color) in raw.iter().enumerate() {
        let target = (index % size * size + index / size) * 4;
        put(&mut rgba, target, color, palette);
        if transparent && color == 255 {
            rgba[target + 3] = 0;
        }
    }
    Ok(PixelPage { size, rgba })
}

/// The original's t_compshape: a run list per column, with all pixels pooled after the column table.
pub fn decode_sprite(raw: &[u8], size: usize, palette: &Palette) -> Result<PixelPage> {
    let mut rgba = vec![0; size * size * 4];
    visit_sprite_runs(raw, size, |x, y, run| {
        for (row, &color) in (y..).zip(run) {
            put(&mut rgba, (row * size + x) * 4, color, palette);
        }
    })?;
    Ok(PixelPage { size, rgba })
}

fn visit_sprite_runs(raw: &[u8], size: usize, mut run: impl FnMut(usize, usize, &[u8])) -> Result<()> {
    let word = |offset: usize| -> Result<usize> { Reader::new(raw, offset).u16().map(usize::from) };
    let (left, right) = (word(0)?, word(2)?);
    if right < left || right >= size {
        fail!("Sprite columns {left}-{right} are invalid.");
    }
    let columns = right - left + 1;
    let mut pixels = 4 + columns * 2;
    for column in 0..columns {
        let mut command = word(4 + column * 2)?;
        let mut runs = 0;
        while command + 6 <= raw.len() {
            runs += 1;
            let end = word(command)? >> 1;
            if end == 0 {
                break;
            }
            let start = word(command + 4)? >> 1;
            command += 6;
            if start > end || end > size || runs > size * 2 {
                fail!("Sprite run is invalid.");
            }
            let next = pixels + end - start;
            let Some(indices) = raw.get(pixels..next) else { fail!("Sprite pixel data is truncated.") };
            pixels = next;
            run(left + column, start, indices);
        }
    }
    Ok(())
}

fn put(rgba: &mut [u8], target: usize, color: u8, palette: &Palette) {
    let color = palette.get(usize::from(color)).copied().unwrap_or([0, 0, 0, 255]);
    rgba[target..target + 4].copy_from_slice(&color);
}
