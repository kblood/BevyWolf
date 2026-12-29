//! Report timing diagnostics for a local Standard MIDI File.
//!
//! Build: rustc --edition 2024 -O tools/midi-audit.rs -o dist/midi-audit
//! Run: midi-audit <file.mid>
//!
//! Supports SMF formats 0 and 1, metrical and SMPTE timing, running status
//! and velocity-zero note-offs. Measures key-down to key-up, so it does not
//! model sustain pedals, instrument envelopes or the sound of a MIDI device.
//! DOS IMF (OPL register writes) is a separate format. Use music-audit.py
//! for the BevyWolf IMF/Paula comparison.

use std::collections::{BTreeMap, VecDeque};
use std::{env, fs, process::ExitCode};

type Result<T> = std::result::Result<T, String>;

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(n).ok_or("truncated MIDI data")?;
        self.0 = rest;
        Ok(head)
    }

    fn byte(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn data_byte(&mut self) -> Result<u8> {
        let value = self.byte()?;
        if value < 128 {
            Ok(value)
        } else {
            Err("invalid MIDI data byte".into())
        }
    }

    fn vlq(&mut self) -> Result<u32> {
        let mut value = 0;
        for _ in 0..4 {
            let byte = self.byte()?;
            value = (value << 7) | u32::from(byte & 127);
            if byte < 128 {
                return Ok(value);
            }
        }
        Err("MIDI variable-length quantity exceeds four bytes".into())
    }

    fn chunk(&mut self, tag: &[u8; 4]) -> Result<&'a [u8]> {
        if self.take(4)? != tag {
            return Err(format!("expected {}", String::from_utf8_lossy(tag)));
        }
        let length = u32::from_be_bytes(self.take(4)?.try_into().unwrap());
        self.take(length as usize)
    }
}

enum Kind {
    Tempo(u32),
    On(u8, u8),
    Off(u8, u8),
    End,
}

struct Event {
    tick: u64,
    kind: Kind,
}

fn track(data: &[u8], events: &mut Vec<Event>) -> Result<()> {
    let mut input = Reader(data);
    let mut tick = 0;
    let mut running = None;
    while !input.0.is_empty() {
        tick += u64::from(input.vlq()?);
        let first = *input.0.first().ok_or("missing MIDI event")?;
        let status = if first >= 128 {
            let status = input.byte()?;
            running = (status < 240).then_some(status);
            status
        } else {
            running.ok_or("data byte without running status")?
        };
        let kind = match status {
            0xff => {
                let tag = input.byte()?;
                let length = input.vlq()? as usize;
                let data = input.take(length)?;
                match (tag, data) {
                    (0x2f, []) if input.0.is_empty() => Kind::End,
                    (0x2f, _) => return Err("invalid end of track".into()),
                    (0x51, [a, b, c]) => {
                        let tempo = u32::from_be_bytes([0, *a, *b, *c]);
                        if tempo == 0 {
                            return Err("zero MIDI tempo".into());
                        }
                        Kind::Tempo(tempo)
                    }
                    (0x51, _) => return Err("invalid tempo event length".into()),
                    _ => continue,
                }
            }
            0xf0 | 0xf7 => {
                let length = input.vlq()? as usize;
                input.take(length)?;
                continue;
            }
            0x80..=0xef => {
                let channel = status & 15;
                let operation = status >> 4;
                let key = input.data_byte()?;
                if matches!(operation, 0xc | 0xd) {
                    continue;
                }
                let value = input.data_byte()?;
                match operation {
                    8 => Kind::Off(channel, key),
                    9 if value == 0 => Kind::Off(channel, key),
                    9 => Kind::On(channel, key),
                    _ => continue,
                }
            }
            _ => return Err(format!("invalid MIDI status 0x{status:02x}")),
        };
        let end = matches!(kind, Kind::End);
        events.push(Event { tick, kind });
        if end {
            return Ok(());
        }
    }
    Err("missing end of track".into())
}

enum Timing {
    Metrical(u16),
    Smpte(f64),
}

impl Timing {
    fn parse(division: u16) -> Result<Self> {
        if division == 0 {
            return Err("zero MIDI time division".into());
        }
        if division & 0x8000 == 0 {
            return Ok(Self::Metrical(division));
        }
        let rate = match (division >> 8) as i8 {
            -24 => 24.0,
            -25 => 25.0,
            -29 => 30000.0 / 1001.0,
            -30 => 30.0,
            _ => return Err("invalid SMPTE frame rate".into()),
        };
        let ticks_per_frame = division as u8;
        if ticks_per_frame == 0 {
            return Err("zero ticks per SMPTE frame".into());
        }
        Ok(Self::Smpte(rate * f64::from(ticks_per_frame)))
    }

    fn seconds_per_tick(&self, tempo: u32) -> f64 {
        match *self {
            Self::Metrical(ppq) => f64::from(tempo) / (1_000_000.0 * f64::from(ppq)),
            Self::Smpte(rate) => 1.0 / rate,
        }
    }
}

#[derive(Default)]
struct Window {
    short: usize,
    unmatched: usize,
    open: usize,
}

fn window(windows: &mut BTreeMap<u64, Window>, second: f64) -> &mut Window {
    windows.entry((second / 2.0) as u64).or_default()
}

fn audit(data: &[u8]) -> Result<()> {
    let mut input = Reader(data);
    let header = input.chunk(b"MThd")?;
    let [a, b, c, d, e, f, ..] = *header else {
        return Err("truncated SMF header".into());
    };
    let format = u16::from_be_bytes([a, b]);
    let tracks = u16::from_be_bytes([c, d]);
    if format > 1 || tracks == 0 || (format == 0 && tracks != 1) {
        return Err("expected SMF format 0 (one track) or format 1 (synchronous tracks)".into());
    }
    let timing = Timing::parse(u16::from_be_bytes([e, f]))?;
    let mut events = Vec::new();
    for i in 0..tracks {
        track(input.chunk(b"MTrk")?, &mut events)
            .map_err(|error| format!("track {}: {error}", i + 1))?;
    }

    // Keep equal-tick events in track and event order.
    events.sort_by_key(|event| event.tick);
    let mut durations = Vec::new();
    let mut active: BTreeMap<_, VecDeque<f64>> = BTreeMap::new();
    let mut windows = BTreeMap::new();
    let mut time = 0.0;
    let mut tick = 0;
    let mut tempo = 500_000;
    let (mut changes, mut short, mut unmatched) = (0, 0, 0);
    for event in events {
        time += (event.tick - tick) as f64 * timing.seconds_per_tick(tempo);
        tick = event.tick;
        match event.kind {
            Kind::Tempo(value) if matches!(timing, Timing::Metrical(_)) => {
                changes += usize::from(value != tempo);
                tempo = value;
            }
            Kind::On(channel, key) => active.entry((channel, key)).or_default().push_back(time),
            Kind::Off(channel, key) => {
                if let Some(start) = active
                    .get_mut(&(channel, key))
                    .and_then(VecDeque::pop_front)
                {
                    let length = time - start;
                    durations.push(length);
                    if length <= 0.020 + 1e-9 {
                        short += 1;
                        window(&mut windows, start).short += 1;
                    }
                } else {
                    unmatched += 1;
                    window(&mut windows, time).unmatched += 1;
                }
            }
            Kind::Tempo(_) | Kind::End => {}
        }
    }
    let mut open = 0;
    for start in active.values().flatten() {
        open += 1;
        window(&mut windows, *start).open += 1;
    }

    println!("SMF format {format}, {tracks} track(s), {time:.3} s, {changes} tempo changes");
    println!(
        "{} matched note pairs, {short} at most 20 ms, {unmatched} unmatched note-offs, {open} unclosed notes",
        durations.len()
    );
    if !durations.is_empty() {
        durations.sort_by(f64::total_cmp);
        let middle = durations.len() / 2;
        let median = (durations[middle] + durations[(durations.len() - 1) / 2]) * 500.0;
        println!("Median key-down duration: {median:.1} ms");
    }
    let mut ranked: Vec<_> = windows.into_iter().collect();
    ranked.sort_by_key(|(index, counts)| {
        (
            std::cmp::Reverse(counts.short + counts.unmatched + counts.open),
            *index,
        )
    });
    for (index, counts) in ranked.into_iter().take(5) {
        println!(
            "{:>5}–{:>5} s: {} short, {} unmatched note-offs, {} unclosed",
            index * 2,
            index * 2 + 2,
            counts.short,
            counts.unmatched,
            counts.open
        );
    }
    Ok(())
}

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let Some(path) = args.next().filter(|_| args.next().is_none()) else {
        eprintln!("Usage: midi-audit <file.mid>");
        return ExitCode::FAILURE;
    };
    let result = fs::read(&path)
        .map_err(|error| error.to_string())
        .and_then(|data| audit(&data));
    if let Err(error) = result {
        eprintln!("{}: {error}", std::path::Path::new(&path).display());
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
