//! Save slots, options and high scores for each set of game files.
use serde::{Deserialize, Serialize};
use wolf_core::world::{Point, Snapshot};

pub const SAVE_SLOTS: usize = 10;

#[derive(Clone, Serialize, Deserialize)]
pub struct Save {
    pub map: usize,
    pub at: Point,
    pub yaw: f64,
    pub skill: u8,
    pub state: Snapshot,
}

#[derive(Serialize, Deserialize)]
pub struct Score {
    pub name: String,
    pub points: i32,
    pub floor: usize,
}

/// How the characters are drawn: their pictures, or, when there are models of them, those smooth or made of cubes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Characters {
    #[default]
    Sprites,
    Models,
    Voxels,
}

impl Characters {
    /// In the order of the choice on the Change View screen, with the names shown there.
    pub const ALL: [(Self, &'static str); 3] = [(Self::Sprites, "Sprites"), (Self::Models, "3D"), (Self::Voxels, "Voxels")];

    /// The next one, `steps` further along the row; it stops at either end.
    pub fn step(self, steps: isize) -> Self {
        let at = Self::ALL.iter().position(|(style, _)| *style == self).unwrap_or(0);
        Self::ALL[at.saturating_add_signed(steps).min(Self::ALL.len() - 1)].0
    }

    /// As `--characters` and the script name them.
    #[cfg(all(feature = "figures", not(target_arch = "wasm32")))]
    pub fn named(name: &str) -> Option<Self> {
        let models = name.eq_ignore_ascii_case("models").then_some(Self::Models);
        models.or_else(|| Self::ALL.into_iter().find(|(_, label)| label.eq_ignore_ascii_case(name)).map(|(style, _)| style))
    }
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub music: bool,
    pub effects: bool,
    pub digitized: bool,
    pub mouse: u8,
    pub width: usize,
    pub characters: Characters,
    pub saves: [Option<Save>; SAVE_SLOTS],
    #[serde(rename = "save", skip_serializing)]
    legacy_save: Option<Save>,
    pub scores: Vec<Score>,
    generation: u64,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            music: true, effects: true, digitized: true, mouse: 4, width: 320, characters: Characters::Sprites,
            saves: std::array::from_fn(|_| None), legacy_save: None, scores: Vec::new(), generation: 0,
        }
    }
}

impl Profile {
    pub fn load(id: &str) -> Self {
        let mut profile = (0..2).filter_map(|slot| Self::decode(&storage::read(id, slot)?))
            .max_by_key(|profile| profile.generation).unwrap_or_default();
        profile.mouse = profile.mouse.clamp(1, 8);
        profile.width = profile.width.clamp(160, 320) / 16 * 16;
        profile.scores.sort_by_key(|score| std::cmp::Reverse(score.points));
        profile.scores.truncate(7);
        profile
    }

    fn decode(text: &str) -> Option<Self> {
        let mut profile = serde_json::from_str::<Self>(text).ok()?;
        if let Some(save) = profile.legacy_save.take() {
            profile.saves[0].get_or_insert(save);
        }
        Some(profile)
    }

    pub fn has_saves(&self) -> bool {
        self.saves.iter().any(Option::is_some)
    }

    /// The preceding generation remains readable if a desktop write is interrupted.
    pub fn store(&mut self, id: &str) -> Result<(), String> {
        let previous = self.generation;
        self.generation += 1;
        let result = serde_json::to_string(self).map_err(|error| error.to_string())
            .and_then(|text| storage::write(id, self.generation as usize % 2, &text));
        if result.is_err() {
            self.generation = previous;
        }
        result
    }

    pub fn qualifies(&self, points: i32) -> bool {
        points > 0 && (self.scores.len() < 7 || self.scores.last().is_some_and(|last| points > last.points))
    }

    pub fn add_score(&mut self, score: Score) {
        self.scores.push(score);
        self.scores.sort_by_key(|score| std::cmp::Reverse(score.points));
        self.scores.truncate(7);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wolf_core::world::Player;

    #[test]
    fn legacy_save_migrates_and_the_tenth_slot_round_trips() {
        let save = Save {
            map: 3, at: Point::new(1.5, 2.5), yaw: 0.0, skill: 2,
            state: Snapshot { player: Player::new(8), level: None },
        };
        let legacy = serde_json::json!({ "save": save, "width": 240, "generation": 12 }).to_string();
        let mut profile = Profile::decode(&legacy).unwrap();
        assert_eq!(profile.saves[0].as_ref().unwrap().map, 3);
        assert_eq!(profile.width, 240);
        assert_eq!(profile.generation, 12);
        let mut latest = profile.saves[0].as_ref().unwrap().clone();
        latest.map = 8;
        profile.saves[9] = Some(latest);

        let encoded = serde_json::to_string(&profile).unwrap();
        assert!(serde_json::from_str::<serde_json::Value>(&encoded).unwrap().get("save").is_none());
        let decoded = Profile::decode(&encoded).unwrap();
        assert_eq!(decoded.saves[0].as_ref().unwrap().map, 3);
        assert_eq!(decoded.saves[9].as_ref().unwrap().map, 8);
        assert!(decoded.saves[1..9].iter().all(Option::is_none));
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod storage {
    use std::{fs, path::PathBuf};

    fn path(id: &str, slot: usize) -> PathBuf {
        let name = format!("profile-{id}-{slot}.json");
        if cfg!(target_arch = "m68k") {
            return format!("PROGDIR:{name}").into();
        }
        let folder = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
            .or_else(|| std::env::current_exe().ok().and_then(|file| Some(file.parent()?.to_owned())))
            .unwrap_or_else(|| PathBuf::from("."));
        folder.join("BevyWolf").join(name)
    }

    pub fn read(id: &str, slot: usize) -> Option<String> {
        fs::read_to_string(path(id, slot)).ok()
    }

    pub fn write(id: &str, slot: usize, text: &str) -> Result<(), String> {
        let path = path(id, slot);
        if !cfg!(target_arch = "m68k") && let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        fs::write(&path, text).map_err(|error| format!("{}: {error}", path.display()))
    }
}

#[cfg(target_arch = "wasm32")]
mod storage {
    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok()?
    }

    fn key(id: &str, slot: usize) -> String {
        format!("bevywolf/profile/{id}/{slot}")
    }

    pub fn read(id: &str, slot: usize) -> Option<String> {
        storage()?.get_item(&key(id, slot)).ok()?
    }

    pub fn write(id: &str, slot: usize, text: &str) -> Result<(), String> {
        storage().ok_or_else(|| "Browser storage is unavailable".to_owned())?
            .set_item(&key(id, slot), text).map_err(|_| "Browser could not write the profile".to_owned())
    }
}
