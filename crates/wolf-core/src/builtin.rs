//! What a definition file would say about Wolfenstein 3-D, for players who have only the game's own files.
//!
//! The sprite numbers were read off a sheet of all pages (`examples/sheet.rs`): every soldier has eight standing views, four
//! steps of eight views, and then its hurt, dying, dead and shooting pictures. Times and speeds are this project's own choices.
//! The numbers of sounds, songs and secret exits are those in WolfSharp's `WL6.xml` (Ben McLean, GPL-3.0-or-later).

use std::collections::{HashMap, HashSet};

use crate::definition::*;

const SPRITES: usize = 106;
const STEP_TICS: u32 = 12;
const DYING_TICS: u32 = 12;
const HURT_TICS: u32 = 10;
/// The pictures of a weapon's shot follow each other this fast.
pub const WEAPON_TICS: u32 = 6;

/// One kind of actor, in sprite numbers.
struct Kind {
    name: &'static str,
    health: [i32; 4],
    /// Tiles per second when chasing, and on patrol.
    speeds: (f64, f64),
    stand: usize,
    /// The first step and how many there are; eight views each if `rotates`.
    walk: (usize, usize),
    rotates: bool,
    hurt: &'static [usize],
    dying: &'static [usize],
    dead: usize,
    shoot: &'static [usize],
    alert: Option<&'static str>,
    reaction: u32,
    shot: Option<&'static str>,
}

const SOLDIER: Kind = Kind {
    name: "guard",
    health: [25; 4],
    speeds: (1.6, 0.55),
    stand: 50,
    walk: (58, 4),
    rotates: true,
    hurt: &[90, 94],
    dying: &[91, 92, 93],
    dead: 95,
    shoot: &[96, 97, 98],
    alert: Some("HALTSND"),
    reaction: 64,
    shot: None,
};
const BOSS: Kind = Kind { rotates: false, hurt: &[], reaction: 1, speeds: (1.6, 1.6), alert: None, ..SOLDIER };

const KINDS: [Kind; 13] = [
    SOLDIER,
    Kind {
        name: "dog",
        health: [1; 4],
        speeds: (3.2, 1.6),
        stand: 99,
        walk: (99, 4),
        hurt: &[],
        dying: &[131, 132, 133],
        dead: 134,
        shoot: &[135, 136, 137],
        alert: Some("DOGBARKSND"),
        reaction: 32,
        ..SOLDIER
    },
    Kind {
        name: "ss",
        health: [100; 4],
        speeds: (2.1, 0.55),
        stand: 138,
        walk: (146, 4),
        hurt: &[178, 182],
        dying: &[179, 180, 181],
        dead: 183,
        shoot: &[184, 185, 186, 185, 186],
        alert: Some("SCHUTZADSND"),
        reaction: 43,
        ..SOLDIER
    },
    Kind {
        name: "mutant",
        health: [45, 55, 55, 65],
        stand: 187,
        walk: (195, 4),
        hurt: &[227, 231],
        dying: &[228, 229, 230, 232],
        dead: 233,
        shoot: &[234, 235, 236, 237],
        alert: None,
        reaction: 43,
        ..SOLDIER
    },
    Kind {
        name: "officer",
        health: [50; 4],
        speeds: (2.7, 0.55),
        stand: 238,
        walk: (246, 4),
        hurt: &[278, 282],
        dying: &[279, 280, 281, 283],
        dead: 284,
        shoot: &[285, 286, 287],
        alert: Some("SPIONSND"),
        reaction: 43,
        ..SOLDIER
    },
    Kind {
        name: "hans",
        health: [850, 950, 1050, 1200],
        stand: 296,
        walk: (296, 4),
        dying: &[304, 305, 306],
        dead: 303,
        shoot: &[300, 301, 302, 301, 302],
        alert: Some("GUTENTAGSND"),
        ..BOSS
    },
    Kind {
        name: "schabbs",
        health: [850, 950, 1550, 2400],
        stand: 307,
        walk: (307, 4),
        dying: &[313, 314, 315],
        dead: 316,
        shoot: &[311, 312],
        alert: Some("SCHABBSHASND"),
        shot: Some("needle"),
        ..BOSS
    },
    Kind {
        name: "fakehitler",
        health: [200, 300, 400, 500],
        stand: 321,
        walk: (321, 4),
        dying: &[328, 329, 330, 331, 332],
        dead: 333,
        shoot: &[325],
        alert: Some("TOT_HUNDSND"),
        shot: Some("fire"),
        ..BOSS
    },
    Kind {
        name: "mechahitler",
        health: [800, 950, 1050, 1200],
        stand: 334,
        walk: (334, 4),
        dying: &[342, 343, 344],
        dead: 341,
        shoot: &[338, 339, 340, 339, 340],
        alert: Some("DIESND"),
        ..BOSS
    },
    Kind {
        name: "hitler",
        health: [500, 700, 800, 900],
        speeds: (2.7, 2.7),
        stand: 345,
        walk: (345, 4),
        dying: &[353, 354, 355, 356, 357, 358, 359],
        dead: 352,
        shoot: &[349, 350, 351, 350, 351],
        ..BOSS
    },
    Kind {
        name: "giftmacher",
        health: [850, 950, 1050, 1200],
        stand: 360,
        walk: (360, 4),
        dying: &[366, 367, 368],
        dead: 369,
        shoot: &[364, 365],
        alert: Some("EINESND"),
        shot: Some("rocket"),
        ..BOSS
    },
    Kind {
        name: "gretel",
        health: [850, 950, 1050, 1200],
        stand: 385,
        walk: (385, 4),
        dying: &[393, 394, 395],
        dead: 392,
        shoot: &[389, 390, 391, 390, 391],
        alert: Some("KEINSND"),
        ..BOSS
    },
    Kind {
        name: "fatface",
        health: [850, 950, 1050, 1200],
        stand: 396,
        walk: (396, 4),
        dying: &[404, 405, 406],
        dead: 407,
        shoot: &[400, 401, 402, 403],
        alert: Some("ERLAUBENSND"),
        shot: Some("rocket"),
        ..BOSS
    },
];

/// Map codes of the soldiers: the first, and how much later the ones for the harder settings come. Four standing, then four
/// on patrol, looking east, north, west and south.
const RANKS: [(&str, u16, u16); 5] = [("guard", 108, 36), ("officer", 116, 36), ("ss", 126, 36), ("dog", 134, 36), ("mutant", 216, 18)];
const BOSSES: [(&str, u16); 7] =
    [("fakehitler", 160), ("mechahitler", 178), ("fatface", 179), ("schabbs", 196), ("gretel", 197), ("hans", 214), ("giftmacher", 215)];

/// The digitized sounds, in the order of the file.
const DIGITIZED: [&str; 46] = [
    "HALTSND", "DOGBARKSND", "CLOSEDOORSND", "OPENDOORSND", "ATKMACHINEGUNSND", "ATKPISTOLSND", "ATKGATLINGSND", "SCHUTZADSND", "GUTENTAGSND",
    "MUTTISND", "BOSSFIRESND", "SSFIRESND", "DEATHSCREAM1SND", "DEATHSCREAM2SND", "TAKEDAMAGESND", "PUSHWALLSND", "DOGDEATHSND", "AHHHGSND",
    "DIESND", "EVASND", "LEBENSND", "NAZIFIRESND", "SLURPIESND", "TOT_HUNDSND", "MEINGOTTSND", "SCHABBSHASND", "HITLERHASND", "SPIONSND",
    "NEINSOVASSND", "DOGATTACKSND", "LEVELDONESND", "MECHSTEPSND", "YEAHSND", "SCHEISTSND", "DEATHSCREAM4SND", "DEATHSCREAM5SND", "DONNERSND",
    "EINESND", "ERLAUBENSND", "DEATHSCREAM6SND", "DEATHSCREAM7SND", "DEATHSCREAM8SND", "DEATHSCREAM9SND", "KEINSND", "MEINSND", "ROSESND",
];
/// Effects of the sound chip that the rules or the menus name.
const EFFECTS: [(usize, &str); 26] = [
    (4, "MOVEGUN2SND"), (6, "NOWAYSND"), (9, "PLAYERDEATHSND"), (12, "GETKEYSND"), (13, "NOITEMSND"), (16, "TAKEDAMAGESND"), (18, "OPENDOORSND"),
    (19, "CLOSEDOORSND"), (20, "DONOTHINGSND"), (23, "ATKKNIFESND"), (24, "ATKPISTOLSND"), (30, "GETMACHINESND"), (31, "GETAMMOSND"),
    (32, "SHOOTSND"), (33, "HEALTH1SND"), (34, "HEALTH2SND"), (35, "BONUS1SND"), (36, "BONUS2SND"), (37, "BONUS3SND"), (38, "GETGATLINGSND"),
    (39, "ESCPRESSEDSND"), (44, "BONUS1UPSND"), (45, "BONUS4SND"), (69, "FLAMETHROWERSND"), (85, "MISSILEFIRESND"), (86, "MISSILEHITSND"),
];
const SONGS: [&str; 27] = [
    "CORNER_MUS", "DUNGEON_MUS", "WARMARCH_MUS", "GETTHEM_MUS", "HEADACHE_MUS", "HITLWLTZ_MUS", "INTROCW3_MUS", "NAZI_NOR_MUS", "NAZI_OMI_MUS",
    "POW_MUS", "SALUTE_MUS", "SEARCHN_MUS", "SUSPENSE_MUS", "VICTORS_MUS", "WONDERIN_MUS", "FUNKYOU_MUS", "ENDLEVEL_MUS", "GOINGAFT_MUS",
    "PREGNANT_MUS", "ULTIMATE_MUS", "NAZI_RAP_MUS", "ZEROHOUR_MUS", "TWELFTH_MUS", "ROSTER_MUS", "URAHERO_MUS", "VICMARCH_MUS", "PACMAN_MUS",
];
const FIRST_EFFECT: usize = 87;
const FIRST_SONG: usize = 261;

/// Songs of the first four floors (which repeat), the boss and the secret floor; and the floor whose elevator hides the secret one.
const EPISODES: [([usize; 4], usize, usize, usize); 6] = [
    ([3, 11, 9, 12], 2, 0, 0),
    ([8, 18, 17, 4], 2, 1, 0),
    ([6, 20, 22, 21], 19, 26, 6),
    ([3, 11, 9, 12], 2, 0, 2),
    ([8, 18, 17, 4], 2, 1, 4),
    ([6, 20, 22, 21], 19, 15, 2),
];

/// The first of eight views of a rocket.
pub const ROCKET: usize = SPRITES + 370;

fn page(sprite: usize) -> usize {
    SPRITES + sprite
}

fn frames(sprites: &[usize], tics: u32) -> impl Iterator<Item = Frame> {
    sprites.iter().map(move |sprite| Frame { page: page(*sprite), tics })
}

fn actor(kind: &Kind) -> ActorDefinition {
    let views = if kind.rotates { 8 } else { 1 };
    ActorDefinition {
        name: kind.name.into(),
        health: kind.health.into(),
        sprite_page: Some(page(kind.stand)),
        rotates: kind.rotates,
        movement_speed: Some(kind.speeds.0),
        walk_frames: (0..kind.walk.1).map(|step| Frame { page: page(kind.walk.0 + step * views), tics: STEP_TICS }).collect(),
        death_frames: frames(kind.dying, DYING_TICS).chain(frames(&[kind.dead], 0)).collect(),
        attack_frames: frames(kind.shoot, if kind.shoot.len() > 4 { 8 } else { 14 }).collect(),
        pain_frames: frames(kind.hurt, HURT_TICS).collect(),
        attack_projectile: kind.shot.map(str::to_owned),
        alert_sound: kind.alert.map(str::to_owned),
        reaction: Some((1, kind.reaction)),
        morph_actor: (kind.name == "mechahitler").then(|| "hitler".into()),
        morph_delay: (kind.name == "mechahitler").then_some(0.5),
        victory_delay: matches!(kind.name, "hitler" | "schabbs" | "giftmacher" | "fatface").then_some(3.0),
        ..ActorDefinition::default()
    }
}

/// `extension` is `WL1` or `WL6`; both number their pages alike.
pub fn wolf3d(extension: &str, name: &str) -> GameDefinition {
    let mut objects = HashMap::new();
    for (kind, first, later) in RANKS {
        let patrol = KINDS.iter().find(|k| k.name == kind).map(|k| k.speeds.1);
        for (step, difficulty) in [0, 2, 3].into_iter().enumerate() {
            for (index, direction) in ["E", "N", "W", "S", "E", "N", "W", "S"].into_iter().enumerate() {
                let number = first + later * step as u16 + index as u16;
                // Every dog in the files walks its round.
                let walks = index >= 4;
                let object = ObjectDefinition {
                    number,
                    class: "actor".into(),
                    actor: Some(kind.into()),
                    direction: Some(direction.into()),
                    state: Some(if walks { "path" } else { "stand" }.into()),
                    patrol_speed: patrol,
                    difficulty,
                    ..ObjectDefinition::default()
                };
                objects.insert(number, object);
            }
        }
    }
    for (kind, number) in BOSSES {
        objects.insert(number, ObjectDefinition { number, class: "actor".into(), actor: Some(kind.into()), ..ObjectDefinition::default() });
    }
    // A guard who is dead from the start is scenery.
    objects.insert(124, ObjectDefinition { number: 124, class: "dressing".into(), page: Some(page(95)), ..ObjectDefinition::default() });

    let door = |number: u16, (name, page): (&str, usize)| {
        let sound = |name: &str| Some(name.to_owned());
        let door = DoorDefinition {
            page,
            name: name.into(),
            open_sound: sound("OPENDOORSND"),
            close_sound: sound("CLOSEDOORSND"),
            locked_sound: sound("NOWAYSND"),
        };
        (number, door)
    };
    let looks = [("normal", 0), ("gold", 6), ("silver", 6), ("gold", 6), ("silver", 6), ("elevator", 4)];
    let doors = (90..=101).map(|number| door(number, looks[usize::from(number - 90) / 2])).collect();

    let weapon = |number: u8, name: &str, sound: &str| {
        let first = 416 + usize::from(number) * 5;
        let weapon = WeaponDefinition {
            number,
            name: name.into(),
            ammo_per_shot: i32::from(number > 0),
            fire_sound: Some(sound.into()),
            no_ammo_sound: Some("NOWAYSND".into()),
            rapid_fire: number >= 2,
            idle_page: Some(page(first)),
            fire_frames: frames(&[first + 1, first + 2, first + 3, first + 4], WEAPON_TICS).collect(),
            ..WeaponDefinition::default()
        };
        (number, weapon)
    };
    let shot = |name: &str, sprite: usize, speed: f64, min_damage: i32, max_damage: i32| {
        let shot = ProjectileDefinition { name: name.into(), speed, min_damage, max_damage, collision_radius: 0.6, sprite_page: Some(page(sprite)) };
        (name.to_owned(), shot)
    };

    let mut maps = HashMap::new();
    for (episode, (songs, boss, secret, from)) in EPISODES.into_iter().enumerate() {
        for floor in 0..10 {
            let song = match floor {
                8 => boss,
                9 => secret,
                _ => songs[floor % 4],
            };
            let map = MapDefinition {
                floor: Some(25),
                ceiling: Some(if floor == 9 { 191 } else { 29 }),
                music: Some(SONGS[song].into()),
                elevator_to: match floor {
                    8 => None,
                    9 => Some(episode * 10 + from + 1),
                    _ => Some(episode * 10 + floor + 1),
                },
                alt_elevator_to: (floor == from).then_some(episode * 10 + 9),
                episode: Some(episode + 1),
                level: Some(floor + 1),
                par_seconds: None,
            };
            maps.insert(episode * 10 + floor, map);
        }
    }

    GameDefinition {
        name: name.into(),
        extension: extension.into(),
        digital_sounds: DIGITIZED.iter().enumerate().map(|(number, name)| (name.to_lowercase(), number)).collect(),
        objects,
        actors: KINDS.iter().map(|kind| (kind.name.to_owned(), actor(kind))).collect(),
        doors,
        pushwalls: HashMap::from([(98, PushwallDefinition { name: "secret".into(), push_sound: Some("PUSHWALLSND".into()), blocked_sound: Some("NOWAYSND".into()), sound_repeat_tics: None })]),
        weapons: HashMap::from([
            weapon(0, "knife", "ATKKNIFESND"),
            weapon(1, "pistol", "ATKPISTOLSND"),
            weapon(2, "machinegun", "ATKMACHINEGUNSND"),
            weapon(3, "chaingun", "ATKGATLINGSND"),
        ]),
        projectiles: HashMap::from([shot("needle", 317, 8.0, 20, 51), shot("fire", 326, 4.0, 0, 31), shot("rocket", 370, 8.0, 30, 61)]),
        audio: Some(AudioDefinition {
            audio_head: format!("AUDIOHED.{extension}"),
            audio_t: format!("AUDIOT.{extension}"),
            start_music: FIRST_SONG,
            start_adlib: Some(FIRST_EFFECT),
            songs: SONGS.iter().enumerate().map(|(number, name)| (number, (*name).to_owned())).collect(),
            effects: EFFECTS.iter().map(|(number, name)| (*number, (*name).to_owned())).collect(),
        }),
        maps,
        turns: ["E", "NE", "N", "NW", "W", "SW", "S", "SE"].into_iter().zip(90..).map(|(direction, number)| (number, direction.to_owned())).collect(),
        alt_elevator_tiles: HashSet::from([107]),
        elevator_switches: HashMap::from([(21, Some(22))]),
        ..GameDefinition::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_soldier_stands_and_walks_in_eight_views() {
        let game = wolf3d("WL6", "Wolfenstein 3-D");
        let guard = &game.actors["guard"];
        assert_eq!(guard.sprite_page, Some(156));
        assert_eq!(guard.walk_frames.iter().map(|frame| frame.page).collect::<Vec<_>>(), [164, 172, 180, 188]);
        assert_eq!(guard.death_frames.last(), Some(&Frame { page: 201, tics: 0 }));
        assert_eq!(game.objects[&(108 + 72 + 7)].direction.as_deref(), Some("S"));
        assert_eq!(game.objects.values().filter(|object| object.class == "actor").count(), 5 * 24 + 7);
        assert!(game.objects.values().filter_map(|object| object.actor.as_ref()).all(|name| game.actors.contains_key(name)));
    }

    #[test]
    fn secret_floors_lead_back_to_where_they_were_found() {
        let maps = wolf3d("WL6", "").maps;
        assert_eq!((maps[&0].alt_elevator_to, maps[&9].elevator_to), (Some(9), Some(1)));
        assert_eq!((maps[&26].alt_elevator_to, maps[&29].elevator_to), (Some(29), Some(27)));
        assert_eq!(maps[&8].elevator_to, None);
    }
}
