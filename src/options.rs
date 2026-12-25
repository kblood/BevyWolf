//! The command line and the player's files.
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;
use std::path::PathBuf;

use wolf_core::data::{Files, WolfData, available_data_sets, load};

pub struct Options {
    /// Beside the program, on every machine.
    pub data: PathBuf,
    /// Begin on this map (from 0) at once, without the menu.
    pub map: Option<usize>,
    /// 0 to 3.
    pub skill: u8,
    pub window: (u32, u32),
    /// What to press and when; see [`crate::script`].
    pub script: Option<String>,
}

impl Options {
    pub fn from_words(mut words: impl Iterator<Item = String>) -> Self {
        let mut options = Self { data: "assets".into(), map: None, skill: 2, window: if cfg!(feature = "pc") { (1280, 960) } else { (320, 200) }, script: None };
        while let Some(word) = words.next() {
            let mut next = || words.next().unwrap_or_default();
            match word.as_str() {
                "--data" => options.data = next().into(),
                "--map" => options.map = next().parse().ok(),
                "--skill" => options.skill = next().parse().unwrap_or(2).min(3),
                "--script" => {
                    // A file, or the steps themselves.
                    let text = next();
                    options.script = Some(std::fs::read_to_string(&text).unwrap_or(text));
                }
                // bevy-retro's words for a test or a measurement: turn around on the first floor meanwhile.
                "--frames" | "--bench" if options.script.is_none() => options.script = Some("map 0; hold ArrowLeft 100000".into()),
                // The others are bevy-retro's too.
                _ => {}
            }
        }
        options
    }
}

#[cfg(not(target_arch = "wasm32"))]
/// The folder as named, or the one of that name beside the program.
fn find(folder: &Path) -> PathBuf {
    let beside = std::env::current_exe().ok().and_then(|program| Some(program.parent()?.join(folder)));
    // What an Amiga calls the place of the program.
    let amiga = (!cfg!(feature = "pc")).then(|| PathBuf::from(format!("PROGDIR:{}", folder.display())));
    [Some(folder.to_owned()), beside, amiga].into_iter().flatten().find(|place| place.is_dir()).unwrap_or_else(|| folder.to_owned())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn load_data(folder: &Path) -> Result<WolfData, String> {
    let folder = find(folder);
    let wrong = |error: std::io::Error| format!("{}: {error}", folder.display());
    let mut files = Files::default();
    for entry in std::fs::read_dir(&folder).map_err(wrong)? {
        let entry = entry.map_err(wrong)?;
        // Only what can be game data: the folder may hold anything.
        let name = entry.file_name().to_string_lossy().to_uppercase();
        let ours = ["MAPHEAD.", "GAMEMAPS.", "VSWAP.", "VGA", "AUDIO"].iter().any(|start| name.starts_with(start)) || name.ends_with(".XML");
        if ours {
            files.insert(&name, std::fs::read(entry.path()).map_err(wrong)?);
        }
    }
    choose(&files, &folder.display().to_string())
}

/// The page around the game has already fetched them.
#[cfg(target_arch = "wasm32")]
pub fn load_data(_: &std::path::Path) -> Result<WolfData, String> {
    choose(&crate::web::files(), "files")
}

/// The full game before the shareware.
fn choose(files: &Files, from: &str) -> Result<WolfData, String> {
    let sets = available_data_sets(files);
    let set = sets.iter().find(|set| set.extension == "WL6").or(sets.first());
    let set = set.ok_or_else(|| format!("{from}: no complete set of MAPHEAD, GAMEMAPS and VSWAP"))?;
    load(files, set).map_err(|error| format!("{}: {error}", set.label))
}
