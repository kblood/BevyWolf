use crate::reader::Reader;
use crate::{Result, fail};

#[derive(Debug, Clone, Default)]
pub struct WolfMap {
    pub number: usize,
    pub name: String,
    pub width: usize,
    pub depth: usize,
    pub walls: Vec<u16>,
    pub objects: Vec<u16>,
    pub info: Vec<u16>,
}

const CARMACK_NEAR: u16 = 0xa7;
const CARMACK_FAR: u16 = 0xa8;
const RLEW_TAG: u16 = 0xabcd;

pub fn parse_map_head(bytes: &[u8]) -> Result<Vec<usize>> {
    let mut reader = Reader::new(bytes, 0);
    if reader.u16()? != RLEW_TAG {
        fail!("MAPHEAD has an invalid signature (expected 0xABCD).");
    }
    let mut offsets = Vec::new();
    while reader.offset + 4 <= bytes.len() {
        match reader.u32()? {
            0 => break,
            offset => offsets.push(offset as usize),
        }
    }
    if offsets.is_empty() {
        fail!("MAPHEAD contains no map offsets.");
    }
    Ok(offsets)
}

pub fn parse_game_maps(map_head: &[u8], game_maps: &[u8]) -> Result<Vec<WolfMap>> {
    parse_map_head(map_head)?.into_iter().enumerate().map(|(number, offset)| parse_map(game_maps, offset, number)).collect()
}

/// The floors of a game, each unpacked when it is asked for. All of them at once are a megabyte and a half, which a
/// small machine does not have to spare.
pub struct Maps {
    offsets: Vec<usize>,
    data: Vec<u8>,
}

impl Maps {
    /// Unpacks every floor once, so that a damaged one is refused here and not when it is reached.
    pub fn parse(map_head: &[u8], game_maps: &[u8]) -> Result<Self> {
        let offsets = parse_map_head(map_head)?;
        for (number, &offset) in offsets.iter().enumerate() {
            parse_map(game_maps, offset, number)?;
        }
        Ok(Self { offsets, data: game_maps.to_vec() })
    }

    pub fn len(&self) -> usize {
        self.offsets.len()
    }

    pub fn is_empty(&self) -> bool {
        self.offsets.is_empty()
    }

    pub fn get(&self, number: usize) -> Option<WolfMap> {
        parse_map(&self.data, *self.offsets.get(number)?, number).ok()
    }

    pub fn iter(&self) -> impl Iterator<Item = WolfMap> + '_ {
        (0..self.len()).filter_map(|number| self.get(number))
    }
}

fn parse_map(bytes: &[u8], offset: usize, number: usize) -> Result<WolfMap> {
    let mut reader = Reader::new(bytes, offset);
    let plane_offsets = [reader.u32()?, reader.u32()?, reader.u32()?];
    let plane_lengths = [reader.u16()?, reader.u16()?, reader.u16()?];
    let width = usize::from(reader.u16()?);
    let depth = usize::from(reader.u16()?);
    let mut name = reader.ascii(16)?;
    if name.is_empty() {
        name = format!("Map {}", number + 1);
    }
    let compressed = reader.ascii(4)? == "!ID!";
    let expected = width * depth;
    if expected == 0 || expected > 1_048_576 {
        fail!("Map {number} has invalid dimensions {width}x{depth}.");
    }
    let mut planes = Vec::with_capacity(3);
    for (index, plane_offset) in plane_offsets.into_iter().enumerate() {
        let plane_offset = plane_offset as usize;
        if plane_offset == 0 || plane_offset >= bytes.len() {
            fail!("Map {number} plane {index} has an invalid offset.");
        }
        let mut plane = Reader::new(bytes, plane_offset);
        let words = if compressed {
            carmack_expand(&mut plane)?
        } else {
            (0..plane_lengths[index] / 2).map(|_| plane.u16()).collect::<Result<_>>()?
        };
        planes.push(rlew_expand(&words, expected)?);
    }
    let info = planes.pop().unwrap_or_default();
    let objects = planes.pop().unwrap_or_default();
    let walls = planes.pop().unwrap_or_default();
    Ok(WolfMap { number, name, width, depth, walls, objects, info })
}

pub fn carmack_expand(reader: &mut Reader) -> Result<Vec<u16>> {
    let count = usize::from(reader.u16()? >> 1);
    let mut output: Vec<u16> = Vec::with_capacity(count);
    while output.len() < count {
        let value = reader.u16()?;
        let tag = value >> 8;
        if tag != CARMACK_NEAR && tag != CARMACK_FAR {
            output.push(value);
            continue;
        }
        let length = usize::from(value & 0xff);
        if length == 0 {
            // An escaped literal whose high byte happens to be a tag.
            output.push((value & 0xff00) | u16::from(reader.u8()?));
            continue;
        }
        let source = if tag == CARMACK_NEAR {
            output.len().checked_sub(usize::from(reader.u8()?))
        } else {
            Some(usize::from(reader.u16()?))
        };
        let Some(source) = source.filter(|source| *source < output.len() && output.len() + length <= count) else {
            fail!("Invalid Carmack-compressed map plane.");
        };
        for index in source..source + length {
            output.push(output[index]);
        }
    }
    Ok(output)
}

pub fn rlew_expand(input: &[u16], count: usize) -> Result<Vec<u16>> {
    let mut output = Vec::with_capacity(count);
    let mut words = input.iter().copied().skip(1); // The first word is the expanded length in bytes.
    while output.len() < count {
        let Some(value) = words.next() else { fail!("Truncated RLEW-compressed map plane.") };
        if value != RLEW_TAG {
            output.push(value);
            continue;
        }
        let (Some(length), Some(repeated)) = (words.next(), words.next()) else { fail!("Truncated RLEW run.") };
        if length == 0 || output.len() + usize::from(length) > count {
            fail!("Invalid RLEW run.");
        }
        output.extend(std::iter::repeat_n(repeated, usize::from(length)));
    }
    Ok(output)
}
