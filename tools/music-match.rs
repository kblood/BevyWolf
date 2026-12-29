//! Build: rustc --edition 2024 -O tools/music-match.rs -o dist/music-match
//! Run: music-match <WL6 folder> <C64 build folder> [track, default 3]
//! Reports aggregate comparisons of local files. No music is exported.

use std::{collections::BTreeMap, env, fs, path::Path, process::ExitCode};

#[derive(Clone, Copy)]
struct Note {
    start: f64,
    end: f64,
    hz: f64,
}

fn slice(data: &[u8], offset: usize, len: usize) -> Result<&[u8], String> {
    offset
        .checked_add(len)
        .and_then(|end| data.get(offset..end))
        .ok_or_else(|| format!("Truncated data at offset {offset}"))
}

fn word(data: &[u8], offset: usize) -> Result<usize, String> {
    Ok(u16::from_le_bytes(slice(data, offset, 2)?.try_into().unwrap()).into())
}

fn read(folder: &Path, name: &str) -> Result<Vec<u8>, String> {
    fs::read(folder.join(name)).map_err(|error| format!("{name}: {error}"))
}

fn dos(folder: &Path, track: usize) -> Result<Vec<Note>, String> {
    let head = read(folder, "AUDIOHED.WL6")?;
    let audio = read(folder, "AUDIOT.WL6")?;
    let offset =
        u32::from_le_bytes(slice(&head, (261 + track) * 4, 4)?.try_into().unwrap()) as usize;
    let size = word(&audio, offset)?;
    if size % 4 != 0 {
        return Err("Invalid IMF packet length".into());
    }
    let mut regs = [0; 256];
    let mut held = [None::<Note>; 9];
    let mut notes = Vec::new();
    let mut ticks = 0u64;
    let slots = [0, 1, 2, 8, 9, 10, 16, 17, 18];
    let multiples = [
        0.5, 1., 2., 3., 4., 5., 6., 7., 8., 9., 10., 10., 12., 12., 15., 15.,
    ];
    for packet in slice(&audio, offset + 2, size)?.chunks_exact(4) {
        let reg = usize::from(packet[0]);
        let value = packet[1];
        regs[reg] = value;
        let time = ticks as f64 / 700.;
        if (176..185).contains(&reg) {
            let channel = reg - 176;
            if let Some(note) = held[channel].take() {
                notes.push(Note { end: time, ..note });
            }
            if value & 32 != 0 {
                let fnum = u16::from(regs[reg - 16]) + 256 * u16::from(value & 3);
                let block = i32::from((value >> 2) & 7);
                let multiple = multiples[usize::from(regs[0x23 + slots[channel]] & 15)];
                let hz = f64::from(fnum) * 49716. * multiple / 2f64.powi(20 - block);
                if hz > 20. {
                    held[channel] = Some(Note {
                        start: time,
                        end: time,
                        hz,
                    });
                }
            }
        }
        ticks += u64::from(u16::from_le_bytes([packet[2], packet[3]]));
    }
    notes.extend(held.into_iter().flatten().map(|note| Note {
        end: ticks as f64 / 700.,
        ..note
    }));
    notes.sort_by(|a, b| a.start.total_cmp(&b.start));
    Ok(notes)
}

fn cartridge_offset(bank: usize, address: usize) -> Result<usize, String> {
    if bank < 8 || !(0x8000..0xa000).contains(&address) {
        return Err("Invalid cartridge data pointer".into());
    }
    Ok((bank - 8) * 8192 + address - 0x8000)
}

fn sid(folder: &Path, song: usize) -> Result<Vec<Note>, String> {
    let cart = read(folder, "cart.bin")?;
    let constants = read(folder, "data.inc")?;
    let constants = String::from_utf8_lossy(&constants);
    let value = |key| {
        constants
            .lines()
            .find_map(|line| line.strip_prefix(key))
            .map(str::trim)
            .ok_or_else(|| format!("Missing constant {key}"))
    };
    let bank = value("SOUNDS_BANK = ")?
        .parse()
        .map_err(|_| "Invalid sounds bank")?;
    let address =
        usize::from_str_radix(value("SOUNDS_AT = $")?, 16).map_err(|_| "Invalid sounds address")?;
    let entry = cartridge_offset(bank, address)? + song * 3;
    let offset = cartridge_offset(
        usize::from(slice(&cart, entry, 1)?[0]),
        word(&cart, entry + 1)?,
    )?;
    let end = (offset / 8192 + 1) * 8192;
    let track = slice(&cart, offset, end.min(cart.len()).saturating_sub(offset))?;
    let instruments = usize::from(slice(track, 0, 1)?[0]);
    let pitches = [
        35642, 37762, 40007, 42386, 44907, 47577, 50406, 53403, 56579, 59943, 63508, 65535,
    ];
    let mut notes = Vec::new();
    for voice in 0..3 {
        let mut pos = word(track, 1 + instruments * 4 + voice * 2)?;
        let mut tick = 0;
        let mut instrument = 0;
        let mut repeat = None::<(usize, u8)>;
        loop {
            let token = slice(track, pos, 1)?[0];
            if token == 255 {
                if repeat.is_some() {
                    return Err("End marker inside cartridge reference".into());
                }
                break;
            }
            if token == 192 {
                if repeat.is_some() {
                    return Err("Nested cartridge reference".into());
                }
                let count = slice(track, pos + 3, 1)?[0];
                if count == 0 {
                    return Err("Empty cartridge reference".into());
                }
                repeat = Some((pos + 4, count));
                pos = word(track, pos + 1)?;
                continue;
            }
            pos += 1;
            match token {
                0..=95 => {
                    let len = usize::from(slice(track, pos, 1)?[0]);
                    pos += 1;
                    if slice(track, 1 + instrument * 4, 1)?[0] & 128 == 0 {
                        let octave = token / 12;
                        let semitone = token % 12;
                        let pitch = if semitone == 11 && octave < 7 {
                            33643 >> (6 - octave)
                        } else {
                            pitches[usize::from(semitone)] >> (7 - octave)
                        };
                        notes.push(Note {
                            start: tick as f64 / 50.,
                            end: (tick + len) as f64 / 50.,
                            hz: f64::from(pitch) * 985248. / 16777216.,
                        });
                    }
                    tick += len;
                }
                96..=127 => tick += usize::from(token - 95),
                128..=159 if usize::from(token - 128) < instruments => {
                    instrument = usize::from(token - 128)
                }
                _ => return Err(format!("Invalid cartridge token {token}")),
            }
            if let Some((resume, count)) = repeat {
                if count == 1 {
                    pos = resume;
                    repeat = None;
                } else {
                    repeat = Some((resume, count - 1));
                }
            }
        }
    }
    notes.sort_by(|a, b| a.start.total_cmp(&b.start));
    Ok(notes)
}

fn compare(original: &[Note], converted: &[Note]) {
    let mut used_source = vec![false; original.len()];
    let mut used_target = vec![false; converted.len()];
    let mut totals = BTreeMap::new();
    let mut windows = BTreeMap::new();
    for strict in [true, false] {
        let mut candidates = Vec::new();
        for (j, target) in converted
            .iter()
            .enumerate()
            .filter(|(j, _)| !used_target[*j])
        {
            let first = original.partition_point(|note| note.start < target.start - 0.18);
            for (i, source) in original.iter().enumerate().skip(first) {
                let delay = target.start - source.start;
                if delay < -0.18 {
                    break;
                }
                if used_source[i] {
                    continue;
                }
                let cents = (1200. * (target.hz / source.hz).log2()).abs();
                let duration = (target.end - target.start) - (source.end - source.start);
                let (kind, penalty) = if strict {
                    if !(-0.021..=0.081).contains(&delay) || cents > 50. {
                        continue;
                    }
                    ("close", cents / 100.)
                } else if cents <= 50. {
                    ("timing shift", cents / 100.)
                } else if (cents - 1200.).abs() <= 50. || (cents - 2400.).abs() <= 50. {
                    ("octave shift", 0.8)
                } else if cents <= 200. {
                    ("nearby pitch", cents / 100.)
                } else {
                    continue;
                };
                let score = delay.abs() / 0.05 + penalty + (duration.abs() / 0.1).min(2.);
                candidates.push((score, i, j, kind, duration));
            }
        }
        candidates.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
        for (_, i, j, kind, duration) in candidates {
            if used_source[i] || used_target[j] {
                continue;
            }
            used_source[i] = true;
            used_target[j] = true;
            *totals.entry(kind).or_insert(0) += 1;
            let window = (original[i].start / 2.) as usize;
            if !strict {
                *windows.entry((window, kind)).or_insert(0) += 1;
            }
            if duration <= -0.04 {
                *windows.entry((window, "shortened >=40 ms")).or_insert(0) += 1;
            }
        }
    }
    for (i, note) in original.iter().enumerate() {
        if !used_source[i] {
            *windows
                .entry(((note.start / 2.) as usize, "unmatched reference"))
                .or_insert(0) += 1;
        }
    }
    println!(
        "{} DOS notes, {} pitched SID segments",
        original.len(),
        converted.len()
    );
    for (kind, count) in totals {
        println!("{kind}: {count}");
    }
    println!(
        "Unmatched: {} DOS, {} SID",
        used_source.iter().filter(|&&used| !used).count(),
        used_target.iter().filter(|&&used| !used).count()
    );
    let mut ranked: Vec<_> = windows.into_iter().collect();
    ranked.sort_by_key(|&(key, count)| (std::cmp::Reverse(count), key));
    for ((window, kind), count) in ranked.into_iter().take(12) {
        println!("{:>3}-{:>3} s: {count} {kind}", window * 2, window * 2 + 2);
    }
}

fn run() -> Result<(), String> {
    let args: Vec<_> = env::args().skip(1).collect();
    if !(2..=3).contains(&args.len()) {
        return Err("Usage: music-match <WL6 folder> <C64 build folder> [track, default 3]".into());
    }
    let track: usize = args
        .get(2)
        .map_or(Ok(3), |arg| arg.parse())
        .map_err(|_| "Invalid track")?;
    if track >= 27 {
        return Err("Track must be 0–26".into());
    }
    compare(
        &dos(Path::new(&args[0]), track)?,
        &sid(Path::new(&args[1]), track)?,
    );
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
