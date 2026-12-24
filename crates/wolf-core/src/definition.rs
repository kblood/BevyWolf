//! WolfSharp's game XML: rules and metadata (never game data) that describe each release.

use std::collections::{HashMap, HashSet};

use roxmltree::{Document, Node, ParsingOptions};
use serde::{Deserialize, Serialize};

use crate::palette::{Palette, from_hex, wolf3d_palette};
use crate::{Error, Result, fail};

pub type Difficulty = u8;

/// Original movement units per tic to tiles per second.
const UNITS_PER_SECOND: f64 = 70.0 / 65_536.0;

/// One authored animation frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Frame {
    pub page: usize,
    pub tics: u32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ObjectDefinition {
    pub number: u16,
    pub class: String,
    pub actor: Option<String>,
    pub direction: Option<String>,
    pub state: Option<String>,
    pub patrol_speed: Option<f64>,
    pub difficulty: Difficulty,
    pub page: Option<usize>,
    pub script: Option<String>,
    pub treasure: bool,
    pub name: Option<String>,
    pub destination_map: Option<usize>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ActorDefinition {
    pub name: String,
    pub health: Vec<i32>,
    pub sprite_page: Option<usize>,
    /// First page of an eight-way rotated standing sprite.
    pub rotates: bool,
    pub movement_speed: Option<f64>,
    pub walk_frames: Vec<Frame>,
    pub death_frames: Vec<Frame>,
    pub attack_frames: Vec<Frame>,
    /// Alternative hurt poses; one is picked per non-lethal hit.
    pub pain_frames: Vec<Frame>,
    pub attack_projectile: Option<String>,
    pub morph_actor: Option<String>,
    /// Seconds into the death sequence at which the next boss phase appears.
    pub morph_delay: Option<f64>,
    /// Seconds into the death sequence at which the campaign is won.
    pub victory_delay: Option<f64>,
    /// Damage per tic on contact (T_Ghosts).
    pub touch_damage: Option<f64>,
    pub flee_when_near: bool,
    pub point_blank_damage: Option<i32>,
    pub alert_sound: Option<String>,
    /// Reaction range in tics.
    pub reaction: Option<(u32, u32)>,
    pub full_vision: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DoorDefinition {
    pub page: usize,
    pub name: String,
    pub open_sound: Option<String>,
    pub close_sound: Option<String>,
    pub locked_sound: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PushwallDefinition {
    pub name: String,
    pub push_sound: Option<String>,
    pub blocked_sound: Option<String>,
    pub sound_repeat_tics: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct WeaponDefinition {
    pub number: u8,
    pub name: String,
    pub ammo_type: Option<String>,
    pub ammo_per_shot: i32,
    pub fire_sound: Option<String>,
    pub no_ammo_sound: Option<String>,
    pub rapid_fire: bool,
    pub projectile: Option<String>,
    pub idle_page: Option<usize>,
    pub fire_frames: Vec<Frame>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProjectileDefinition {
    pub name: String,
    pub speed: f64,
    pub min_damage: i32,
    pub max_damage: i32,
    pub collision_radius: f64,
    pub sprite_page: Option<usize>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct AudioDefinition {
    pub audio_head: String,
    pub audio_t: String,
    pub start_music: usize,
    pub start_adlib: Option<usize>,
    pub songs: HashMap<usize, String>,
    pub effects: HashMap<usize, String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MapDefinition {
    pub floor: Option<u8>,
    pub ceiling: Option<u8>,
    pub music: Option<String>,
    pub elevator_to: Option<usize>,
    pub alt_elevator_to: Option<usize>,
    pub episode: Option<usize>,
    pub level: Option<usize>,
    pub par_seconds: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct QuizQuestion {
    pub text: String,
    pub reference: String,
    pub answers: Vec<String>,
    pub correct: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EndingSlide {
    pub text: String,
    pub seconds: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GameDefinition {
    pub name: String,
    pub extension: String,
    pub palette: Palette,
    pub sprite_pages: HashMap<String, usize>,
    pub wall_palettes: HashMap<usize, Palette>,
    pub digital_sounds: HashMap<String, usize>,
    pub sample_rate: u32,
    pub sprite_size: usize,
    pub four_byte_page_lengths: bool,
    pub rle_sprites: bool,
    pub voxel_weapons: bool,
    pub objects: HashMap<u16, ObjectDefinition>,
    /// Keyed by lower-case actor name.
    pub actors: HashMap<String, ActorDefinition>,
    pub doors: HashMap<u16, DoorDefinition>,
    pub pushwalls: HashMap<u16, PushwallDefinition>,
    pub weapons: HashMap<u8, WeaponDefinition>,
    pub projectiles: HashMap<String, ProjectileDefinition>,
    pub audio: Option<AudioDefinition>,
    pub maps: HashMap<usize, MapDefinition>,
    pub turns: HashMap<u16, String>,
    pub quiz: Vec<QuizQuestion>,
    pub alt_elevator_tiles: HashSet<u16>,
    pub alt_elevator_info_tiles: HashSet<u16>,
    /// Elevator switch wall tile to its thrown counterpart. Empty: the elevator door itself ends the level.
    pub elevator_switches: HashMap<u16, Option<u16>>,
    pub max_wall_tiles: u16,
    pub door_wall: usize,
    /// Noah's Ark's "sleeping Z" overlay for defeated animals.
    pub snooze_pages: Option<[usize; 3]>,
    pub ending: Vec<EndingSlide>,
}

impl Default for GameDefinition {
    fn default() -> Self {
        Self {
            name: String::new(),
            extension: String::new(),
            palette: wolf3d_palette(),
            sprite_pages: HashMap::new(),
            wall_palettes: HashMap::new(),
            digital_sounds: HashMap::new(),
            sample_rate: 7042,
            sprite_size: 64,
            four_byte_page_lengths: false,
            rle_sprites: true,
            voxel_weapons: false,
            objects: HashMap::new(),
            actors: HashMap::new(),
            doors: HashMap::new(),
            pushwalls: HashMap::new(),
            weapons: HashMap::new(),
            projectiles: HashMap::new(),
            audio: None,
            maps: HashMap::new(),
            turns: HashMap::new(),
            quiz: Vec::new(),
            alt_elevator_tiles: HashSet::new(),
            alt_elevator_info_tiles: HashSet::new(),
            elevator_switches: HashMap::new(),
            max_wall_tiles: 64,
            door_wall: 98,
            snooze_pages: None,
            ending: Vec::new(),
        }
    }
}

struct State {
    shape: String,
    rotate: bool,
    speed: Option<u32>,
    action: Option<String>,
    think: Option<String>,
    next: Option<String>,
    tics: u32,
}

type States = HashMap<String, State>;

pub fn parse(xml: &str) -> Result<GameDefinition> {
    let options = ParsingOptions { allow_dtd: true, ..ParsingOptions::default() };
    let document = Document::parse_with_options(xml.trim_start_matches('\u{feff}'), options)
        .map_err(|error| Error(format!("Invalid game-definition XML: {error}")))?;
    let root = document.root_element();
    if root.tag_name().name() != "Game" {
        fail!("Invalid game-definition XML: the root element is <{}>.", root.tag_name().name());
    }
    let select = |path: &'static [&'static str]| select(root, path);
    let vswap = select(&["VSwap"]).next();

    let sprite_pages: HashMap<String, usize> = select(&["VSwap", "Sprites", "Sprite"])
        .filter_map(|node| Some((text(node, "Name")?, number(node, "Page")?)))
        .collect();
    let states: States = select(&["VSwap", "Actors"])
        .flat_map(|node| node.descendants().filter(|node| node.has_tag_name("State")))
        .filter_map(|node| {
            let state = State {
                shape: text(node, "Shape")?,
                rotate: flag(node, "Rotate", false),
                speed: number(node, "Speed"),
                action: text(node, "Action"),
                think: text(node, "Think"),
                next: text(node, "Next"),
                tics: number(node, "Tics").unwrap_or(0),
            };
            Some((text(node, "Name")?, state))
        })
        .collect();
    // Tests and mods nest <Function> under <Actors>, optionally inside an <Actor>.
    let actions: HashMap<String, String> = select(&["VSwap", "Actors"])
        .flat_map(|node| node.descendants().filter(|node| node.has_tag_name("Function")))
        .filter_map(|node| Some((text(node, "Name")?, content(node))))
        .collect();
    let machine = Machine { states: &states, actions: &actions, sprites: &sprite_pages };

    let actors = select(&["VSwap", "Actors", "Actor"])
        .filter_map(|node| {
            let name = text(node, "Name")?;
            Some((name.to_lowercase(), machine.actor(node, name)))
        })
        .collect();
    let weapons = select(&["VSwap", "GameplayWeapons", "GameplayWeapon"])
        .filter_map(|node| {
            let weapon_number: u8 = number(node, "WeaponNumber")?;
            let fire = text(node, "FireState");
            let chain = fire.as_deref().map(|fire| machine.chain(fire)).unwrap_or_default();
            let idle = text(node, "IdleState");
            let frames = |chain: &[&State]| -> Vec<Frame> {
                chain.iter().filter(|state| state.tics > 0 || idle.is_none()).filter_map(|state| machine.frame(state)).collect()
            };
            let weapon = WeaponDefinition {
                number: weapon_number,
                name: text(node, "Name")?.to_lowercase(),
                ammo_type: text(node, "AmmoType").map(|name| name.to_lowercase()),
                ammo_per_shot: number(node, "AmmoPerShot").unwrap_or(1),
                fire_sound: text(node, "FireSound"),
                no_ammo_sound: text(node, "NoAmmoSound"),
                rapid_fire: flag(node, "RapidFire", false),
                projectile: chain.iter().find_map(|state| requested_projectile(machine.script(state))),
                idle_page: idle.as_ref().and_then(|idle| machine.page(states.get(idle)?)),
                fire_frames: frames(&chain),
            };
            Some((weapon_number, weapon))
        })
        .collect();
    let projectiles = select(&["VSwap", "Projectiles", "Projectile"])
        .filter_map(|node| {
            let name = text(node, "Name")?.to_lowercase();
            let initial = text(node, "InitialState").and_then(|state| states.get(&state));
            let projectile = ProjectileDefinition {
                name: name.clone(),
                speed: f64::from(number::<u32>(node, "Speed").unwrap_or(12_288)) * UNITS_PER_SECOND,
                min_damage: number(node, "MinDamage").unwrap_or(1),
                max_damage: number(node, "MaxDamage").unwrap_or(1),
                collision_radius: f64::from(number::<u32>(node, "ActorCollisionSize").unwrap_or(49_152)) / 65_536.0,
                sprite_page: initial.and_then(|state| machine.page(state)),
            };
            Some((name, projectile))
        })
        .collect();

    // Map destinations authored by bonus scripts, such as Spear of Destiny's final pickup.
    let transitions: HashMap<String, usize> = root
        .descendants()
        .filter(|node| node.has_tag_name("BonusScript"))
        .filter_map(|node| {
            let script = content(node);
            let argument = call_argument(&script, "RequestGameplayMapTransition")?;
            Some((text(node, "Name")?.to_lowercase(), leading_number(argument)?))
        })
        .collect();
    let objects = select(&["VSwap", "StatInfo", "ObjectType"])
        .filter_map(|node| {
            let object_number: u16 = number(node, "Number")?;
            let state = text(node, "State");
            let authored = state.as_ref().and_then(|state| states.get(state));
            let script = text(node, "Script").map(|script| script.to_lowercase());
            let object = ObjectDefinition {
                number: object_number,
                class: text(node, "ObClass").unwrap_or_default().to_lowercase(),
                actor: text(node, "Actor"),
                direction: text(node, "Direction"),
                patrol_speed: authored.and_then(|state| state.speed).map(tiles_per_second),
                difficulty: number::<u8>(node, "Difficulty").unwrap_or(0).min(3),
                page: number(node, "Page").or_else(|| machine.page(authored?)),
                destination_map: script.as_ref().and_then(|script| transitions.get(script).copied()),
                script,
                treasure: text(node, "Treasure").as_deref() == Some("true"),
                name: text(node, "Name"),
                state,
            };
            Some((object_number, object))
        })
        .collect();

    let mut doors = HashMap::new();
    for node in select(&["VSwap", "WallPlane", "Door"]) {
        let (Some(tile), Some(page), Some(name)) = (number::<u16>(node, "Tile"), number(node, "Page"), text(node, "Name")) else { continue };
        let door = DoorDefinition {
            page,
            name,
            open_sound: text(node, "OpenSound"),
            close_sound: text(node, "CloseSound"),
            locked_sound: text(node, "LockedSound"),
        };
        doors.insert(tile + 1, door.clone());
        doors.insert(tile, door);
    }
    let pushwalls = select(&["VSwap", "StatInfo", "Pushwall"])
        .filter_map(|node| {
            let pushwall = PushwallDefinition {
                name: text(node, "Name").unwrap_or_else(|| "Secret door".into()),
                push_sound: text(node, "DigiSound"),
                blocked_sound: text(node, "BlockedSound"),
                sound_repeat_tics: number(node, "SoundRepeatTics"),
            };
            Some((number(node, "Number")?, pushwall))
        })
        .collect();

    let wall_plane = select(&["VSwap", "WallPlane"]).next();
    let digi_sounds = select(&["VSwap", "DigiSounds"]).next();
    let mut default_palette = None;
    let mut named_palettes = HashMap::new();
    for node in select(&["Palettes", "Palette"]) {
        let palette = parse_palette(node);
        match text(node, "Name") {
            Some(name) => {
                named_palettes.insert(name.to_lowercase(), palette.clone());
            }
            None if default_palette.is_none() => default_palette = Some(palette),
            None => {}
        }
    }
    let default_palette = default_palette.or_else(|| select(&["Palettes", "Palette"]).next().map(parse_palette)).unwrap_or_else(wolf3d_palette);
    let mut wall_palettes = HashMap::new();
    for node in select(&["VSwap", "WallPaletteRanges", "WallPaletteRange"]) {
        let Some(first) = number::<usize>(node, "First") else { continue };
        let Some(palette) = named_palettes.get(&text(node, "Palette").unwrap_or_default().to_lowercase()) else { continue };
        for page in first..=number(node, "Last").unwrap_or(first) {
            wall_palettes.insert(page, palette.clone());
        }
    }
    let snooze = |index: usize| sprite_pages.get(&format!("SPR_SNOOZE_{index}")).copied();
    let snooze_pages = snooze(1).zip(snooze(2)).zip(snooze(3)).map(|((first, second), third)| [first, second, third]);
    let extension = text(root, "Extension").unwrap_or_default().to_uppercase();

    Ok(GameDefinition {
        name: text(root, "Name").unwrap_or_else(|| "Wolf3D game data".into()),
        palette: default_palette,
        wall_palettes,
        digital_sounds: select(&["VSwap", "DigiSounds", "DigiSound"])
            .filter_map(|node| Some((text(node, "Name")?.to_lowercase(), number(node, "Number")?)))
            .collect(),
        sample_rate: digi_sounds.and_then(|node| number(node, "SampleRate")).unwrap_or(7042),
        sprite_size: vswap.and_then(|node| number(node, "Sqrt")).unwrap_or(64),
        four_byte_page_lengths: vswap.is_some_and(|node| flag(node, "FourBytePageLengths", false)),
        rle_sprites: vswap.is_none_or(|node| flag(node, "RleSprites", true)),
        voxel_weapons: vswap.is_some_and(|node| flag(node, "VoxelWeapons", false)),
        objects,
        actors,
        doors,
        pushwalls,
        weapons,
        projectiles,
        audio: parse_audio(root),
        maps: parse_maps(root),
        turns: select(&["VSwap", "StatInfo", "Turn"]).filter_map(|node| Some((number(node, "Number")?, text(node, "Direction")?))).collect(),
        quiz: parse_quiz(root),
        alt_elevator_tiles: select(&["VSwap", "WallPlane", "AltElevator"]).filter_map(|node| number(node, "Tile")).collect(),
        alt_elevator_info_tiles: select(&["VSwap", "StatInfo", "AltElevator"]).filter_map(|node| number(node, "Tile")).collect(),
        elevator_switches: select(&["VSwap", "WallPlane", "Elevator"])
            .filter_map(|node| Some((number(node, "Tile")?, number(node, "PressedTile"))))
            .collect(),
        max_wall_tiles: wall_plane.and_then(|node| number(node, "MaxWallTiles")).unwrap_or(64),
        door_wall: wall_plane.and_then(|node| number(node, "DoorWall")).unwrap_or(98),
        snooze_pages,
        ending: parse_ending(root, &extension),
        sprite_pages,
        extension,
    })
}

/// Walks the authored state machine, which is how WolfSharp describes every animation.
struct Machine<'a> {
    states: &'a States,
    actions: &'a HashMap<String, String>,
    sprites: &'a HashMap<String, usize>,
}

impl<'a> Machine<'a> {
    /// The states from `start` until the chain repeats or ends.
    fn chain(&self, start: &str) -> Vec<&'a State> {
        self.chain_until(start, None)
    }

    fn chain_until(&self, start: &str, stop: Option<&str>) -> Vec<&'a State> {
        let mut visited: HashSet<&str> = HashSet::new();
        let mut chain = Vec::new();
        let mut current = self.states.get_key_value(start);
        while let Some((name, state)) = current {
            if stop == Some(name) || !visited.insert(name) || chain.len() >= 64 {
                break;
            }
            chain.push(state);
            current = state.next.as_ref().and_then(|next| self.states.get_key_value(next));
        }
        chain
    }

    fn page(&self, state: &State) -> Option<usize> {
        self.sprites.get(&state.shape).copied()
    }

    fn frame(&self, state: &State) -> Option<Frame> {
        Some(Frame { page: self.page(state)?, tics: state.tics })
    }

    fn script(&self, state: &State) -> Option<&'a str> {
        self.actions.get(state.action.as_ref()?).map(String::as_str)
    }

    fn actor(&self, node: Node, name: String) -> ActorDefinition {
        let state = |attribute: &str| text(node, attribute);
        let mut health: Vec<i32> =
            text(node, "HP").unwrap_or_default().split(',').filter_map(|value| value.trim().parse().ok()).collect();
        if health.is_empty() {
            health.push(25);
        }
        let chase = state("Chase");
        let chasing = chase.as_deref().map(|chase| self.chain(chase)).unwrap_or_default();
        let standing = state("Stand").or_else(|| chase.clone()).and_then(|stand| self.states.get(&stand));
        let death = state("Death").map(|death| self.chain(&death)).unwrap_or_default();
        // Attacks flow back into the chase loop, whose walk frames are not part of the attack.
        let attack_name = state("Attack");
        let attack = attack_name.as_deref().map(|attack| self.chain_until(attack, chase.as_deref())).unwrap_or_default();
        let whole_attack = attack_name.as_deref().map(|attack| self.chain(attack)).unwrap_or_default();
        let thinks = |think: &str| chasing.iter().any(|state| is(&state.think, think));
        let action_after = |matches: &dyn Fn(&str) -> bool| -> Option<f64> {
            let mut elapsed = 0;
            for state in &death {
                if state.action.as_deref().is_some_and(matches) {
                    return Some(f64::from(elapsed) / 70.0);
                }
                elapsed += state.tics;
            }
            None
        };
        let morph = |action: &str| {
            let action = action.to_lowercase();
            action.strip_prefix("a_").and_then(|action| action.strip_suffix("morph")).filter(|actor| !actor.is_empty()).map(str::to_owned)
        };
        let frames = |chain: &[&State]| chain.iter().filter_map(|state| self.frame(state)).collect::<Vec<_>>();
        ActorDefinition {
            health,
            sprite_page: standing.and_then(|state| self.page(state)),
            rotates: standing.is_some_and(|state| state.rotate),
            movement_speed: chasing.first().and_then(|state| state.speed).map(tiles_per_second),
            walk_frames: frames(&chasing),
            attack_projectile: self.attack_projectile(&whole_attack, &name),
            morph_actor: death.iter().find_map(|state| morph(state.action.as_deref()?)),
            morph_delay: action_after(&|action| morph(action).is_some()),
            victory_delay: action_after(&|action| action.eq_ignore_ascii_case("a_victory")),
            touch_damage: thinks("t_ghosts").then_some(2.0),
            flee_when_near: ["t_schabb", "t_gift", "t_fat"].into_iter().any(thinks),
            point_blank_damage: whole_attack.iter().any(|state| is(&state.action, "t_ushoot")).then_some(10),
            death_frames: frames(&death),
            attack_frames: frames(&attack),
            pain_frames: ["Pain", "Pain1"].into_iter().filter_map(|pain| self.frame(self.states.get(&state(pain)?)?)).collect(),
            alert_sound: state("OnAlert").and_then(|alert| played_sound(self.actions.get(&alert)?)),
            reaction: state("Reaction").and_then(|range| reaction_range(&range)),
            full_vision: flag(node, "FullVision", false),
            name,
        }
    }

    /// The projectile an attack launches, by script, by original function name, or by actor.
    fn attack_projectile(&self, attack: &[&State], actor: &str) -> Option<String> {
        attack.iter().find_map(|state| {
            if let Some(requested) = requested_projectile(self.script(state)) {
                return Some(requested);
            }
            let projectile = match (state.action.as_deref()?.to_lowercase().as_str(), actor.to_lowercase().as_str()) {
                ("t_schabbthrow", _) => "needle",
                ("t_giftthrow", _) => "rocket",
                ("t_fakefire", _) => "fire",
                ("t_launch", "angel") => "spark",
                ("t_launch", "death") => "hrocket",
                ("t_launch", _) => "rocket",
                _ => return None,
            };
            Some(projectile.to_owned())
        })
    }
}

fn is(value: &Option<String>, expected: &str) -> bool {
    value.as_deref().is_some_and(|value| value.eq_ignore_ascii_case(expected))
}

fn tiles_per_second(units: u32) -> f64 {
    f64::from(units) * UNITS_PER_SECOND
}

fn requested_projectile(script: Option<&str>) -> Option<String> {
    quoted(call_argument(script?, "RequestProjectile")?).map(str::to_lowercase)
}

/// The sound an alert script plays, read without running its Lua body.
fn played_sound(script: &str) -> Option<String> {
    let argument = call_argument(script, "PlayLocalSound").or_else(|| call_argument(script, "PlaySound"))?;
    quoted(argument).map(str::to_owned)
}

/// The text following `function(`, or `None` when the script never calls it.
fn call_argument<'s>(script: &'s str, function: &str) -> Option<&'s str> {
    let start = script.to_ascii_lowercase().find(&format!("{}(", function.to_ascii_lowercase()))?;
    Some(script[start + function.len() + 1..].trim_start())
}

fn quoted(argument: &str) -> Option<&str> {
    let quote = argument.chars().next().filter(|quote| matches!(quote, '"' | '\''))?;
    argument[1..].split_once(quote).map(|(value, _)| value)
}

fn leading_number(argument: &str) -> Option<usize> {
    argument[..argument.find(|c: char| !c.is_ascii_digit()).unwrap_or(argument.len())].parse().ok()
}

/// "1-64" or "7", in tics.
fn reaction_range(value: &str) -> Option<(u32, u32)> {
    let mut parts = value.split('-').map(|part| part.trim().parse::<u32>().ok());
    let first = parts.next()??;
    Some((first, parts.next().flatten().unwrap_or(first).max(first)))
}

fn parse_maps(root: Node) -> HashMap<usize, MapDefinition> {
    let Some(maps) = select(root, &["Maps"]).next() else { return HashMap::new() };
    let (floor, ceiling) = (number(maps, "Floor"), number(maps, "Ceiling"));
    maps.children()
        .filter(|node| node.has_tag_name("Map"))
        .filter_map(|node| {
            let map = MapDefinition {
                floor: number(node, "Floor").or(floor),
                ceiling: number(node, "Ceiling").or(ceiling),
                music: text(node, "Music"),
                elevator_to: number(node, "ElevatorTo"),
                alt_elevator_to: number(node, "AltElevatorTo"),
                episode: number(node, "Episode"),
                level: number(node, "Level"),
                par_seconds: text(node, "Par").and_then(|par| duration(&par)),
            };
            Some((number(node, "Number")?, map))
        })
        .collect()
}

fn parse_audio(root: Node) -> Option<AudioDefinition> {
    let audio = select(root, &["Audio"]).next()?;
    let named = |tag: &str| {
        audio
            .children()
            .filter(|node| node.has_tag_name(tag))
            .filter_map(|node| Some((number(node, "Number")?, text(node, "Name")?)))
            .collect::<HashMap<_, _>>()
    };
    Some(AudioDefinition {
        audio_head: text(audio, "AudioHead")?,
        audio_t: text(audio, "AudioT")?,
        start_music: number(audio, "StartMusic")?,
        start_adlib: number(audio, "StartAdlibSounds"),
        songs: named("Imf"),
        effects: named("Sound"),
    })
}

fn parse_quiz(root: Node) -> Vec<QuizQuestion> {
    select(root, &["VgaGraph", "Questions", "Question"])
        .filter_map(|node| {
            let answers: Vec<Node> = node.children().filter(|node| node.has_tag_name("Answer")).collect();
            let mut correct = answers.iter().enumerate().filter(|(_, answer)| flag(**answer, "Correct", false)).map(|(index, _)| index);
            let question = QuizQuestion {
                text: text(node, "Text").filter(|text| !text.is_empty())?,
                reference: text(node, "Ref").filter(|text| !text.is_empty())?,
                correct: correct.next()?,
                answers: answers.iter().map(|answer| content(*answer).trim().to_owned()).collect(),
            };
            ((2..=4).contains(&answers.len()) && correct.next().is_none()).then_some(question)
        })
        .collect()
}

/// Follows the `<Menu>`/`<Pause>NavigateToMenu("Next")` chain of games whose ending text is in the XML.
fn parse_ending(root: Node, extension: &str) -> Vec<EndingSlide> {
    let mut next = match extension {
        "SOD" | "SD1" | "SD2" | "SD3" => Some("EndSpear11".to_owned()),
        "N3D" => Some("CharacterCast_1".to_owned()),
        _ => None,
    };
    let menus: HashMap<String, Node> = select(root, &["Menus", "Menu"]).filter_map(|node| Some((text(node, "Name")?, node))).collect();
    let mut visited = HashSet::new();
    let mut slides = Vec::new();
    while let Some(name) = next.take().filter(|name| visited.len() < 32 && !visited.contains(name)) {
        let Some(menu) = menus.get(&name) else { break };
        visited.insert(name);
        let lines: Vec<String> = menu
            .children()
            .filter(|node| node.has_tag_name("Text") && node.attribute("Id").is_none())
            .map(|node| content(node).trim().to_owned())
            .filter(|line| !line.is_empty())
            .collect();
        let pause = menu.children().find(|node| node.has_tag_name("Pause"));
        if !lines.is_empty() {
            let seconds = pause.and_then(|pause| duration(&text(pause, "Duration")?)).unwrap_or(4.0);
            slides.push(EndingSlide { text: lines.join("\n\n"), seconds });
        }
        let script = pause.map(content).unwrap_or_default();
        next = ["NavigateToMenu", "NavigateToMenuImmediate"]
            .into_iter()
            .find_map(|function| quoted(call_argument(&script, function)?).map(str::to_owned));
    }
    slides
}

/// "HH:MM:SS[.f]" in seconds.
fn duration(value: &str) -> Option<f64> {
    let parts = value.split(':').map(|part| part.parse::<f64>().ok()).collect::<Option<Vec<_>>>()?;
    let [hours, minutes, seconds] = parts[..] else { return None };
    Some(hours * 3600.0 + minutes * 60.0 + seconds)
}

fn parse_palette(node: Node) -> Palette {
    let colors: Vec<u32> = node
        .children()
        .filter(|node| node.has_tag_name("Color"))
        .filter_map(|node| u32::from_str_radix(node.attribute("Hex")?.trim_start_matches('#'), 16).ok())
        .collect();
    if colors.len() == 256 { from_hex(&colors) } else { wolf3d_palette() }
}

/// Descendants of `root` reached by a chain of direct children, like the CSS selector `A > B > C`.
fn select<'a, 'input>(root: Node<'a, 'input>, path: &'static [&'static str]) -> impl Iterator<Item = Node<'a, 'input>> + 'a
where
    'input: 'a,
{
    root.descendants().filter(move |node| {
        let mut current = Some(*node);
        path.iter().rev().all(|tag| {
            let matches = current.is_some_and(|node| node.has_tag_name(*tag));
            current = current.and_then(|node| node.parent());
            matches
        })
    })
}

fn text(node: Node, attribute: &str) -> Option<String> {
    node.attribute(attribute).map(str::to_owned)
}

fn content(node: Node) -> String {
    node.descendants().filter(Node::is_text).filter_map(|node| node.text()).collect()
}

fn number<T: std::str::FromStr>(node: Node, attribute: &str) -> Option<T> {
    node.attribute(attribute)?.trim().parse().ok()
}

fn flag(node: Node, attribute: &str, default: bool) -> bool {
    node.attribute(attribute).map_or(default, |value| value.eq_ignore_ascii_case("true"))
}
