//! The command line and the player's files.
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;
use std::path::PathBuf;

use wolf_core::data::{Files, WolfData, available_data_sets, load_owned};

pub struct Options {
    /// Beside the program, on every machine.
    pub data: PathBuf,
    /// Begin on this map (from 0) at once, without the menu.
    pub map: Option<usize>,
    /// 0 to 3.
    pub skill: u8,
    /// What to press and when; see [`crate::script`].
    pub script: Option<String>,
    #[cfg(all(feature = "pc", not(target_arch = "wasm32")))]
    pub prepare_amiga_audio: bool,
    #[cfg(not(feature = "pc"))]
    pub native: Native,
}

#[cfg(not(feature = "pc"))]
pub struct Native {
    pub frames: Option<u32>,
    pub check: bool,
    pub picture: Option<PathBuf>,
    pub log: Option<PathBuf>,
    pub view: Option<usize>,
    pub coarse: (usize, usize),
    pub bench_audio: bool,
    pub bench_opl: bool,
    #[cfg(target_arch = "m68k")]
    pub bench_display: bool,
}

impl Options {
    pub fn from_words(mut words: impl Iterator<Item = String>) -> Self {
        let mut options = Self {
            data: "assets".into(),
            map: None,
            skill: 2,
            script: None,
            #[cfg(all(feature = "pc", not(target_arch = "wasm32")))]
            prepare_amiga_audio: false,
            #[cfg(not(feature = "pc"))]
            native: Native {
                frames: None, check: false, picture: None, log: None, view: None, coarse: (1, 1),
                bench_audio: false, bench_opl: false,
                #[cfg(target_arch = "m68k")]
                bench_display: false,
            },
        };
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
                #[cfg(all(feature = "pc", not(target_arch = "wasm32")))]
                "--prepare-amiga-audio" => options.prepare_amiga_audio = true,
                #[cfg(not(feature = "pc"))]
                "--bench-audio" => options.native.bench_audio = true,
                #[cfg(not(feature = "pc"))]
                "--bench-opl" => options.native.bench_opl = true,
                #[cfg(target_arch = "m68k")]
                "--bench-display" => options.native.bench_display = true,
                #[cfg(not(feature = "pc"))]
                "--frames" | "--bench" => options.native.frames = next().parse::<u32>().ok().filter(|n| *n > 0),
                #[cfg(not(feature = "pc"))]
                "--check" => options.native.check = true,
                #[cfg(not(feature = "pc"))]
                "--picture" => options.native.picture = Some(next().into()),
                #[cfg(not(feature = "pc"))]
                "--log" => options.native.log = Some(next().into()),
                #[cfg(not(feature = "pc"))]
                "--view-size" => options.native.view = next().parse().ok(),
                #[cfg(not(feature = "pc"))]
                "--coarse" => options.native.coarse = next().split_once('x').and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?))).unwrap_or((2, 1)),
                _ => {}
            }
        }
        #[cfg(not(feature = "pc"))]
        if options.native.frames.is_some() && options.script.is_none() {
            options.script = Some(if let Some(map) = options.map {
                format!("map {map}; god; hold ArrowLeft 100000")
            } else {
                "map 0; god; hold ArrowLeft 100000".into()
            });
        }
        options
    }
}

#[cfg(not(target_arch = "wasm32"))]
/// The folder as named, or the one of that name beside the program.
pub fn find(folder: &Path) -> PathBuf {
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
    choose(files, &folder.display().to_string())
}

/// The page around the game has already fetched them.
#[cfg(target_arch = "wasm32")]
pub fn load_data(_: &std::path::Path) -> Result<WolfData, String> {
    choose(crate::web::files(), "files")
}

/// The full game before the shareware.
fn choose(files: Files, from: &str) -> Result<WolfData, String> {
    let sets = available_data_sets(&files);
    let set = sets.iter().find(|set| set.extension == "WL6").or(sets.first());
    let set = set.ok_or_else(|| format!("{from}: no complete set of MAPHEAD, GAMEMAPS and VSWAP"))?;
    load_owned(files, set).map_err(|error| format!("{}: {error}", set.label))
}
