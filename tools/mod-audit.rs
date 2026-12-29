//! Build with `rustc --edition 2024 tools/mod-audit.rs`, then run `mod-audit local-file.mod`.
//! Reads four-channel, 31-instrument ProTracker modules. Timestamps follow the
//! stored order and Fxx timing. Pattern jumps, breaks, loops and delays are
//! reported separately, so timestamps after them are only linear estimates.

use std::{collections::BTreeMap, env, fs, process::ExitCode};

#[derive(Default)]
struct Window {
    attacks: usize,
    attacks_by_channel: [usize; 4],
    rows_with_three_or_more_attacks: usize,
    octave_jumps: usize,
    timing_commands: usize,
    pitch_commands: usize,
}

fn analyze(data: &[u8]) -> Result<(), String> {
    let tag = data.get(1080..1084).ok_or("Incomplete MOD header")?;
    if !matches!(tag, b"M.K." | b"M!K!" | b"4CHN" | b"FLT4") {
        return Err("Expected a four-channel ProTracker MOD with 31 instruments".into());
    }
    let orders = usize::from(data[950]);
    if !(1..=128).contains(&orders) {
        return Err("Invalid order count".into());
    }
    let order_table = &data[952..952 + orders];
    let largest = usize::from(*order_table.iter().max().unwrap());
    let patterns = data
        .get(1084..1084 + (largest + 1) * 1024)
        .ok_or("Incomplete pattern data")?;
    let (mut speed, mut tempo) = (6, 125);
    let mut time = 0.0_f64;
    let mut previous = [0_u16; 4];
    let mut windows = BTreeMap::<u64, Window>::new();
    let mut flow = Vec::new();
    for (order, &pattern) in order_table.iter().enumerate() {
        let start = usize::from(pattern) * 1024;
        for (row, cells) in patterns[start..start + 1024].chunks_exact(16).enumerate() {
            let stats = windows.entry((time / 2.0) as u64).or_default();
            let mut row_attacks = 0;
            for (channel, cell) in cells.chunks_exact(4).enumerate() {
                let period = u16::from(cell[0] & 15) * 256 + u16::from(cell[1]);
                let effect = cell[2] & 15;
                let parameter = cell[3];
                if period != 0 && !matches!(effect, 3 | 5) {
                    stats.attacks += 1;
                    stats.attacks_by_channel[channel] += 1;
                    row_attacks += 1;
                    let old = previous[channel];
                    if old != 0
                        && u32::from(period.max(old)) * 100 >= u32::from(period.min(old)) * 198
                    {
                        stats.octave_jumps += 1;
                    }
                    previous[channel] = period;
                }
                match effect {
                    0 if parameter != 0 => stats.pitch_commands += 1,
                    1..=6 => stats.pitch_commands += 1,
                    0xE if matches!(parameter >> 4, 1 | 2 | 5) => stats.pitch_commands += 1,
                    0xF if (1..=31).contains(&parameter) => {
                        speed = parameter;
                        stats.timing_commands += 1;
                    }
                    0xF if parameter >= 32 => {
                        tempo = parameter;
                        stats.timing_commands += 1;
                    }
                    0xB | 0xD | 0xF => flow.push((time, order, row, effect, parameter)),
                    0xE if matches!(parameter >> 4, 6 | 9 | 0xD | 0xE) => {
                        flow.push((time, order, row, effect, parameter));
                    }
                    _ => {}
                }
            }
            stats.rows_with_three_or_more_attacks += usize::from(row_attacks >= 3);
            time += f64::from(speed) * 2.5 / f64::from(tempo);
        }
    }
    println!("{orders} orders, {time:.2} s on the linear order timeline");
    for (window, stats) in windows {
        if stats.octave_jumps
            + stats.timing_commands
            + stats.pitch_commands
            + stats.rows_with_three_or_more_attacks
            == 0
        {
            continue;
        }
        let start = window * 2;
        println!(
            "{start}–{} s: {} attacks, {} octave jumps, {} timing changes, {} pitch effects",
            start + 2,
            stats.attacks,
            stats.octave_jumps,
            stats.timing_commands,
            stats.pitch_commands
        );
        println!(
            "  attacks per channel {:?}, {} rows with 3+ attacks",
            stats.attacks_by_channel, stats.rows_with_three_or_more_attacks
        );
    }
    if !flow.is_empty() {
        println!(
            "{} commands need tracker playback for exact timing:",
            flow.len()
        );
        for (time, order, row, effect, parameter) in flow.into_iter().take(20) {
            println!("{time:.2} s: order {order}, row {row}, command {effect:X}{parameter:02X}");
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let Some(path) = args.next().filter(|_| args.next().is_none()) else {
        eprintln!("Usage: mod-audit <local-file.mod>");
        return ExitCode::FAILURE;
    };
    match fs::read(path)
        .map_err(|error| error.to_string())
        .and_then(|data| analyze(&data))
    {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
