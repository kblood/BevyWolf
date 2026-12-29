//! Retro build front end. Compile with rustc --edition 2024 builder.rs -o bevywolf-builder
use std::{
    env, fs,
    io::{self, Write},
    path::PathBuf,
    process::{Command, ExitCode},
};

const SYSTEMS: [&str; 4] = ["a500", "a1200", "a4000", "c64"];

fn prompt(label: &str) -> Result<String, String> {
    print!("{label} > ");
    io::stdout().flush().map_err(|e| e.to_string())?;
    let mut line = String::new();
    if io::stdin()
        .read_line(&mut line)
        .map_err(|e| e.to_string())?
        == 0
    {
        return Err("Input closed".into());
    }
    Ok(line.trim().trim_matches('"').to_owned())
}

fn run() -> Result<(), String> {
    let root = env::current_exe()
        .map_err(|e| e.to_string())?
        .ancestors()
        .skip(1)
        .find(|dir| dir.join("demo.py").is_file())
        .ok_or("Keep the builder in the BevyWolf source folder")?
        .to_owned();
    let mut args = env::args().skip(1);
    let first = args.next();
    if matches!(first.as_deref(), Some("-h" | "--help")) {
        println!("bevywolf-builder [DATA-FOLDER WL1|WL6 a500,a1200,a4000,c64|all [OUTPUT]]");
        return Ok(());
    }
    let interactive = first.is_none();
    let folder = match first {
        Some(s) => s,
        None => prompt("DOS game folder")?,
    };
    let data = PathBuf::from(folder);
    let mut names = Vec::new();
    for entry in fs::read_dir(&data).map_err(|e| format!("{}: {e}", data.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        if entry.metadata().is_ok_and(|m| m.is_file() && m.len() > 0) {
            names.push(entry.file_name().to_string_lossy().to_ascii_uppercase());
        }
    }
    let mut editions = Vec::new();
    for ext in ["WL1", "WL6"] {
        let missing: Vec<_> = "MAPHEAD GAMEMAPS VSWAP VGAHEAD VGADICT VGAGRAPH AUDIOHED AUDIOT"
            .split_whitespace()
            .map(|n| format!("{n}.{ext}"))
            .filter(|n| !names.contains(n))
            .collect();
        if missing.is_empty() {
            editions.push(ext);
        } else if missing.len() < 8 {
            eprintln!("{ext} needs {}", missing.join(", "));
        }
    }
    let edition = match (args.next(), editions.as_slice()) {
        (_, []) => return Err("No complete WL1 or WL6 set found".into()),
        (Some(value), _) => value.to_ascii_uppercase(),
        (None, [only]) if interactive => only.to_string(),
        (None, _) if interactive => prompt("WL1 shareware or WL6 registered")?.to_ascii_uppercase(),
        _ => return Err("Specify WL1 or WL6 and the target systems".into()),
    };
    if !editions.contains(&edition.as_str()) {
        return Err(format!("No complete {edition} set found"));
    }
    println!("Using {edition} from {}", data.display());
    let choice = if interactive {
        prompt("Systems (a500, a1200, a4000, c64 or all)")?
    } else {
        args.next().ok_or("Specify a system or all")?
    }
    .to_ascii_lowercase();
    let mut systems = Vec::new();
    for item in choice.split(',').map(str::trim) {
        if item == "all" {
            systems = SYSTEMS.to_vec();
            break;
        }
        if !SYSTEMS.contains(&item) {
            return Err(format!("Unknown system '{item}'"));
        }
        if !systems.contains(&item) {
            systems.push(item);
        }
    }
    let output = if interactive {
        prompt("Output folder (Enter for dist/local)")?
    } else {
        args.next().unwrap_or_default()
    };
    if args.next().is_some() {
        return Err("Unexpected extra arguments".into());
    }
    let dest = if output.is_empty() {
        root.join("dist/local")
    } else {
        PathBuf::from(output)
    };
    let python = env::var_os("PYTHON")
        .unwrap_or_else(|| if cfg!(windows) { "python" } else { "python3" }.into());
    let mut failed = Vec::new();
    for system in systems {
        println!("Building {system} into {}", dest.display());
        let status = Command::new(&python)
            .arg(root.join("demo.py"))
            .arg(system)
            .arg("--data")
            .arg(&data)
            .arg("--edition")
            .arg(&edition)
            .arg("--output")
            .arg(&dest)
            .status()
            .map_err(|e| format!("Could not start Python: {e}"))?;
        if !status.success() {
            failed.push(system);
        }
    }
    if failed.is_empty() {
        Ok(())
    } else {
        Err(format!("Failed builds: {}", failed.join(", ")))
    }
}

fn main() -> ExitCode {
    let result = run();
    if let Err(message) = &result {
        eprintln!("{message}");
    }
    if env::args().len() == 1 {
        let _ = prompt("Press Enter to close");
    }
    if result.is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
