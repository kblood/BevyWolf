//! The rules of play, checked against the original's behaviour.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::f64::consts::PI;
use std::sync::Arc;

use wolf_core::definition::{
    ActorDefinition, DoorDefinition, Frame, GameDefinition, MapDefinition, ObjectDefinition, ProjectileDefinition, PushwallDefinition, QuizQuestion,
    WeaponDefinition,
};
use wolf_core::gamemap::WolfMap;
use wolf_core::rng::Rng;
use wolf_core::world::*;

const NORTH: Point = Point::new(0.0, -1.0);
const EAST: Point = Point::new(1.0, 0.0);
const START: Point = Point::new(2.5, 13.5);

fn at(x: f64, z: f64) -> Point {
    Point::new(x, z)
}

fn training() -> World {
    training_with(2, &[0.99])
}

fn training_with(difficulty: u8, dice: &[f64]) -> World {
    World::training(difficulty, Rng::script(dice))
}

/// The first guard, awake and rooted to a spot in front of the player.
fn guard_at(world: &mut World, z: f64) -> &mut Enemy {
    let guard = &mut world.enemies[0];
    guard.position = at(2.5, z);
    guard.alerted = true;
    guard.movement_speed = 0.0;
    guard
}

fn profile(change: impl FnOnce(&mut ActorDefinition)) -> Arc<ActorDefinition> {
    let mut profile = ActorDefinition::default();
    change(&mut profile);
    Arc::new(profile)
}

fn item(kind: ItemKind, position: Point, sound: &str) -> Item {
    let counts_as_treasure = matches!(kind, ItemKind::Treasure(_) | ItemKind::Life { .. });
    Item { position, page: None, kind, label: "Item".into(), counts_as_treasure, sound: Some(sound.into()), collected: false }
}

/// A walled room; `walls` and `objects` place codes at (x, z).
fn room(size: usize, walls: &[(usize, usize, u16)], objects: &[(usize, usize, u16)]) -> WolfMap {
    let mut map = WolfMap { name: "Test".into(), width: size, depth: size, walls: vec![0; size * size], objects: vec![0; size * size], ..WolfMap::default() };
    for i in 0..size {
        for (x, z) in [(i, 0), (i, size - 1), (0, i), (size - 1, i)] {
            map.walls[z * size + x] = 1;
        }
    }
    for (x, z, code) in walls {
        map.walls[z * size + x] = *code;
    }
    for (x, z, code) in objects {
        map.objects[z * size + x] = *code;
    }
    map
}

fn world(map: WolfMap, definition: Option<GameDefinition>) -> World {
    World::new(map, 2, definition.map(Arc::new), Rng::script(&[0.99]))
}

fn object(number: u16, class: &str) -> ObjectDefinition {
    ObjectDefinition { number, class: class.into(), ..ObjectDefinition::default() }
}

fn bonus(number: u16, script: &str, page: usize) -> (u16, ObjectDefinition) {
    (number, ObjectDefinition { script: Some(script.into()), page: Some(page), ..object(number, "bonus") })
}

fn actor(number: u16, name: &str, page: usize) -> (u16, ObjectDefinition) {
    (number, ObjectDefinition { actor: Some(name.into()), page: Some(page), ..object(number, "actor") })
}

fn sounds(world: &World) -> Vec<&str> {
    world
        .events
        .iter()
        .filter_map(|event| match event {
            Event::Sound { cue: Cue::Named(name), .. } => Some(name.as_str()),
            _ => None,
        })
        .collect()
}

fn destinations(world: &World) -> Vec<Option<usize>> {
    world.events.iter().filter_map(|event| if let Event::LevelComplete(destination) = event { Some(*destination) } else { None }).collect()
}

/// Saves through JSON, as the game does.
fn reload(from: &World, mut into: World) -> World {
    let json = serde_json::to_string(&from.snapshot()).unwrap();
    assert!(into.restore(serde_json::from_str(&json).unwrap()));
    into
}

#[test]
fn a_gold_key_opens_its_door() {
    let mut world = world(room(5, &[(3, 2, 92)], &[(2, 2, 43)]), None);
    assert!(!world.use_at(at(2.5, 2.5), EAST));
    world.update(0.0, at(2.5, 2.5));
    assert_eq!(world.player.keys, BTreeSet::from([Key::Gold]));
    assert!(world.use_at(at(2.5, 2.5), EAST));
    world.update(2.0, at(2.5, 2.5));
    assert!(!world.is_wall(3, 2));
}

#[test]
fn saves_restore_the_same_world() {
    let mut first = training();
    first.fire(START, NORTH);
    first.update(0.1, START);
    let restored = reload(&first, training());
    assert_eq!(serde_json::to_value(restored.snapshot()).unwrap(), serde_json::to_value(first.snapshot()).unwrap());
}

#[test]
fn saves_of_another_map_are_refused() {
    let mut other = world(room(5, &[], &[]), None);
    assert!(!other.restore(training().snapshot()));
}

#[test]
fn the_automap_reveals_only_where_the_player_has_been() {
    let mut first = training();
    first.update(0.0, START);
    assert!(first.is_explored(2, 13) && !first.is_explored(10, 4));
    let restored = reload(&first, training());
    assert!(restored.is_explored(2, 13) && !restored.is_explored(10, 4));
}

#[test]
fn a_noah_map_reveals_the_whole_floor() {
    let mut first = training();
    first.items.push(item(ItemKind::Automap, START, "D_BONUSSND"));
    first.update(0.0, START);
    assert!(reload(&first, training()).is_explored(10, 4));
}

#[test]
fn every_fiftieth_fruit_is_a_life() {
    let mut world = training();
    world.player.fruit = 49;
    world.items.push(item(ItemKind::Fruit, START, "D_BONUSSND"));
    world.update(0.0, START);
    assert_eq!((world.player.lives, world.player.fruit), (4, 0));
    assert_eq!(sounds(&world), ["D_EXTRASND"]);
}

#[test]
fn sleeping_animals_cycle_their_overlay() {
    let pages = [201, 202, 203];
    assert_eq!([30.0, 64.0, 130.0, 200.0].map(|phase| snooze_page(phase, pages)), [None, Some(201), Some(202), Some(203)]);

    let noah = GameDefinition { snooze_pages: Some(pages), ..GameDefinition::default() };
    for (definition, expected) in [(Some(noah), 210.0), (None, 0.0)] {
        let mut world = world(room(5, &[], &[(1, 1, 108)]), definition);
        world.enemies[0].alive = false;
        world.update(1.0, at(3.5, 3.5));
        assert!((world.enemies[0].snooze - expected).abs() < 1e-6);
    }
}

#[test]
fn death_frames_play_once_and_hold() {
    let frames = [(197, 15), (198, 15), (199, 15), (200, 0)].map(|(page, tics)| Frame { page, tics });
    assert_eq!([0.0, 20.0, 44.0, 45.0, 100_000.0].map(|tics| frame_at(&frames, tics).unwrap()), [197, 198, 199, 200, 200]);
    assert_eq!(frame_at(&[], 3.0), None);
}

#[test]
fn sprites_follow_what_the_actor_does() {
    let mut world = training();
    let guard = &mut world.enemies[0];
    guard.page = Some(1);
    let frame = |page| Frame { page, tics: 10 };
    guard.profile = profile(|profile| {
        profile.rotates = true;
        profile.walk_frames = vec![frame(10), frame(20)];
        profile.attack_frames = vec![frame(30), frame(31)];
        profile.pain_frames = vec![frame(40), frame(41)];
        profile.death_frames = vec![frame(50), frame(51)];
    });
    let shown = |guard: &Enemy| guard.sprite().map(|sprite| (sprite.page, sprite.rotates));
    assert_eq!(shown(guard), Some((1, true)));
    (guard.moving, guard.walk_tics) = (true, 35.0);
    assert_eq!(shown(guard), Some((20, true)));
    (guard.attack_time, guard.attack_tics) = (0.1, 12.0);
    assert_eq!(shown(guard), Some((31, false)));
    (guard.pain_time, guard.pain_pose) = (0.1, 1);
    assert_eq!(shown(guard), Some((41, false)));
    guard.alive = false;
    assert_eq!(shown(guard), Some((50, false)));
}

#[test]
fn wounded_enemies_stay_wounded_after_loading() {
    let mut first = training();
    let guard = &mut first.enemies[0];
    (guard.position, guard.health, guard.attack_cooldown) = (at(6.25, 11.75), 9, 0.6);
    let restored = reload(&first, training());
    let guard = &restored.enemies[0];
    assert_eq!((guard.position, guard.health, guard.alive, guard.attack_cooldown), (at(6.25, 11.75), 9, true, 0.6));
}

#[test]
fn enemies_shout_once_when_they_notice_the_player() {
    let mut world = training();
    world.enemies[0].position = at(2.5, 11.5);
    world.enemies[0].profile = profile(|profile| {
        profile.alert_sound = Some("HALTSND".into());
        profile.reaction = Some((70, 70));
    });
    world.update(0.0, START);
    world.update(0.0, START);
    assert_eq!(sounds(&world), ["HALTSND"]);
    let mut restored = reload(&world, training());
    restored.update(0.0, START);
    assert!(!sounds(&restored).contains(&"HALTSND"));
}

#[test]
fn enemies_react_before_they_shoot() {
    let mut world = training_with(2, &[0.1]);
    world.enemies[0].position = at(2.5, 11.5);
    world.enemies[0].profile = profile(|profile| profile.reaction = Some((70, 70)));
    world.update(0.5, START);
    world.update(0.5, START);
    assert_eq!(world.player.health, 100);
    world.update(0.01, START);
    assert!(world.player.health < 100 && world.enemies[0].attack_time > 0.0);
    assert!(sounds(&world).contains(&"NAZIFIRESND"));
}

#[test]
fn a_wound_wakes_an_enemy_at_once() {
    let mut world = training();
    let guard = &mut world.enemies[0];
    (guard.position, guard.health) = (at(2.5, 12.5), 200);
    guard.profile = profile(|profile| {
        profile.reaction = Some((70, 70));
        profile.pain_frames = vec![Frame { page: 1, tics: 10 }, Frame { page: 2, tics: 10 }];
    });
    world.fire(START, NORTH);
    let guard = &world.enemies[0];
    assert!(guard.alerted && guard.reaction_delay == 0.0);
    assert!(guard.pain_time > 0.0 && guard.pain_pose == 1);
}

#[test]
fn enemy_projectiles_hurt_on_impact() {
    let rocket = ProjectileDefinition { name: "rocket".into(), speed: 8.0, min_damage: 10, max_damage: 10, collision_radius: 0.5, sprite_page: None };
    let mut world = training();
    world.definition = Some(Arc::new(GameDefinition { projectiles: HashMap::from([("rocket".into(), rocket)]), ..GameDefinition::default() }));
    guard_at(&mut world, 10.5).profile = profile(|profile| profile.attack_projectile = Some("rocket".into()));
    world.update(0.01, START);
    assert_eq!(world.projectiles.iter().map(|projectile| projectile.owner).collect::<Vec<_>>(), [Owner::Enemy]);
    world.update(0.4, START);
    assert_eq!((world.player.health, world.projectiles.len()), (90, 0));
}

#[test]
fn a_boss_phase_follows_its_predecessor() {
    let second = ActorDefinition { name: "Hitler".into(), health: vec![80], sprite_page: Some(222), ..ActorDefinition::default() };
    let definition = Arc::new(GameDefinition { actors: HashMap::from([("hitler".into(), second)]), ..GameDefinition::default() });
    let mut world = training();
    world.definition = Some(definition.clone());
    let boss = guard_at(&mut world, 12.5);
    boss.health = 1;
    boss.profile = profile(|profile| (profile.morph_actor, profile.morph_delay) = (Some("hitler".into()), Some(0.1)));
    world.fire(START, NORTH);
    assert!(!world.enemies[0].alive);
    assert_eq!(world.player.score, 0);
    world.update(0.1, START);
    world.update(1.0, START);
    let mut fresh = training();
    fresh.definition = Some(definition);
    for world in [&world, &reload(&world, fresh)] {
        let phases: Vec<_> = world.enemies.iter().filter(|enemy| enemy.actor == "hitler").collect();
        assert_eq!(phases.len(), 1);
        assert_eq!((phases[0].kind, phases[0].health, phases[0].alive, phases[0].page), (EnemyKind::Boss, 80, true, Some(222)));
        assert_eq!(phases[0].profile.name, "Hitler");
    }
}

#[test]
fn hitscan_damage_follows_distance_and_difficulty() {
    let noah = GameDefinition { extension: "N3D".into(), ..GameDefinition::default() };
    // 128 / 8 at two tiles, then a quarter or half of it on the easier settings.
    for (difficulty, definition, health) in [(2, None, 84), (0, None, 96), (1, Some(noah), 92)] {
        let mut world = training_with(difficulty, &[0.1, 0.5]);
        world.definition = definition.map(Arc::new);
        guard_at(&mut world, 11.5);
        world.update(0.01, START);
        assert_eq!(world.player.health, health);
    }
}

#[test]
fn ghosts_hurt_by_touch_and_keep_the_remainder() {
    let ghost = || profile(|profile| profile.touch_damage = Some(2.0));
    let mut world = training();
    guard_at(&mut world, 12.6).profile = ghost();
    world.update(0.1, START);
    assert_eq!(world.player.health, 86);

    let mut world = training();
    guard_at(&mut world, 12.6).profile = ghost();
    world.update(0.005, START);
    let mut restored = reload(&world, training());
    restored.enemies[0].profile = ghost();
    restored.update(0.003, START);
    assert_eq!(restored.player.health, 99);
}

#[test]
fn throwing_bosses_back_away() {
    let mut world = training();
    let boss = guard_at(&mut world, 10.5);
    boss.movement_speed = 1.0;
    boss.profile = profile(|profile| profile.flee_when_near = true);
    world.update(0.5, START);
    assert!((world.enemies[0].position.z - 10.0).abs() < 1e-9);
}

#[test]
fn the_ubermutant_hurts_at_point_blank_even_when_it_misses() {
    let mut world = training();
    guard_at(&mut world, 12.6).profile = profile(|profile| profile.point_blank_damage = Some(10));
    world.update(0.01, START);
    assert_eq!(world.player.health, 90);
}

#[test]
fn enemies_see_only_what_is_in_front_of_them() {
    let mut world = training();
    (world.enemies[0].position, world.enemies[0].facing) = (at(2.5, 11.5), Some(NORTH));
    world.update(0.0, START);
    assert!(!world.enemies[0].alerted);
    world.enemies[0].profile = profile(|profile| profile.full_vision = true);
    world.update(0.0, START);
    assert!(world.enemies[0].alerted);
}

#[test]
fn a_dead_guard_scores_and_drops_ammunition() {
    let mut world = training();
    guard_at(&mut world, 12.5).health = 5;
    assert!(world.fire(START, NORTH));
    assert_eq!(world.player.score, 100);
    let drops = [ItemKind::Ammo { pool: "bullets".into(), amount: 4 }];
    assert_eq!(world.items.iter().map(|item| item.kind.clone()).collect::<Vec<_>>(), drops);
    assert_eq!(reload(&world, training()).items, world.items);
}

#[test]
fn living_actors_are_solid() {
    let mut world = training();
    let mut player = START;
    world.enemies[0].position = at(3.1, 13.5);
    world.move_player(&mut player, 0.5, 0.0);
    assert_eq!(player, START);

    world.enemies[1].position = at(3.6, 13.5);
    (world.enemies[0].movement_speed, world.enemies[1].movement_speed) = (1.0, 1.0);
    world.update(0.5, player);
    assert!(world.enemies[0].position.distance(world.enemies[1].position) >= 0.48);
}

#[test]
fn walls_stop_the_player_however_slow_the_frame() {
    let world = training();
    let mut player = START;
    world.move_player(&mut player, -40.0, 1.0);
    assert!(player.x >= 1.25 && player.x < 1.5 && player.z > 14.0, "{player:?}");
}

#[test]
fn aiming_straight_up_spends_nothing() {
    let mut world = training();
    assert!(!world.fire(START, at(0.0, 0.0)));
    assert_eq!(world.current_ammo(), 8);
}

#[test]
fn an_empty_weapon_clicks() {
    let pistol = WeaponDefinition { number: 1, ammo_per_shot: 1, no_ammo_sound: Some("NOAMMO".into()), ..WeaponDefinition::default() };
    let mut world = training();
    world.definition = Some(Arc::new(GameDefinition { weapons: HashMap::from([(1, pistol)]), ..GameDefinition::default() }));
    world.player.add_ammo("", -8);
    assert!(!world.fire(START, NORTH));
    assert_eq!(sounds(&world), ["NOAMMO"]);
}

#[test]
fn the_knife_only_reaches_so_far() {
    let mut world = training();
    world.enemies[0].position = at(2.5, 10.5);
    assert!(world.select_weapon(0) && !world.select_weapon(3));
    assert!(world.fire(START, NORTH));
    assert_eq!((world.enemies[0].health, world.current_ammo()), (25, 8));
    world.enemies[0].position = at(2.5, 12.5);
    world.fire(START, NORTH);
    assert_eq!(world.enemies[0].health, 10);
}

#[test]
fn the_player_carries_over_to_the_next_floor() {
    let mut world = training();
    (world.player.health, world.player.lives, world.player.score) = (73, 5, 12_345);
    world.player.add_ammo("", 9);
    world.player.keys.insert(Key::Gold);
    world.items.push(item(ItemKind::Weapon(2), START, "GETMACHINESND"));
    world.update(0.0, START);
    world.fire(START, NORTH);
    let next = world.transition();
    assert!(next.level.is_none() && next.player.keys.is_empty());
    assert_eq!((next.player.health, next.player.lives, next.player.score, next.player.ammo("")), (73, 5, 12_345, 22));
    assert_eq!((next.player.weapon, next.player.weapons), (2, BTreeSet::from([0, 1, 2])));
}

#[test]
fn stats_count_kills_secrets_and_treasure() {
    let mut world = world(room(7, &[(3, 2, 2), (3, 4, 2)], &[(3, 2, 98), (3, 4, 98), (1, 1, 108), (2, 1, 108), (5, 1, 52), (5, 2, 53), (5, 3, 56), (5, 4, 48)]), None);
    world.enemies[0].alive = false;
    world.pushwalls[0].activated = true;
    world.items[0].collected = true;
    world.items[2].collected = true;
    assert_eq!(world.stats(), LevelStats { kills: 1, total_kills: 2, secrets: 1, total_secrets: 2, treasure: 2, total_treasure: 3 });
}

#[test]
fn some_pickups_lead_to_another_map() {
    let mut world = training();
    world.items.push(item(ItemKind::Exit(Some(7)), START, ""));
    world.update(0.0, START);
    assert_eq!(destinations(&world), [Some(7)]);
}

#[test]
fn noah_quizzes_reward_the_right_answer() {
    let question = QuizQuestion { text: "Who?".into(), reference: "Gen 1:1".into(), answers: vec!["Wrong".into(), "Right".into()], correct: 1 };
    let mut world = training_with(1, &[0.99]);
    world.definition = Some(Arc::new(GameDefinition { extension: "N3D".into(), quiz: vec![question], ..GameDefinition::default() }));
    world.player.health = 75;
    world.player.add_ammo("feed", -3);
    world.items.push(item(ItemKind::Quiz, START, ""));
    world.update(0.0, START);
    assert_eq!(world.quiz.as_ref().and_then(|quiz| quiz.reference.as_deref()), Some("Gen 1:1"));
    assert!(world.events.contains(&Event::Quiz));
    world.answer_quiz(1);
    assert_eq!((world.player.health, world.player.ammo("feed"), world.player.score), (100, 15, 1000));
    assert!(world.quiz.is_none() && sounds(&world).contains(&"PERCENT100SND"));
}

#[test]
fn pickups_wait_until_they_are_useful() {
    let mut world = training();
    world.player.add_ammo("", 99);
    let row = [
        item(ItemKind::Health { amount: 25, below: 100 }, at(2.5, 13.5), "HEALTH2SND"),
        item(ItemKind::Ammo { pool: "bullets".into(), amount: 4 }, at(3.5, 13.5), "GETAMMOSND"),
        item(ItemKind::Treasure(5000), at(4.5, 13.5), "BONUS4SND"),
        item(ItemKind::Life { health: 100, ammo: 25 }, at(5.5, 13.5), "BONUS1UPSND"),
    ];
    world.items.extend(row);
    world.update(0.0, at(2.5, 13.5));
    world.update(0.0, at(3.5, 13.5));
    assert!(world.items.iter().all(|item| !item.collected));

    world.player.health = 75;
    world.player.add_ammo("", -89);
    for x in [2.5, 3.5, 4.5, 5.5] {
        world.update(0.0, at(x, 13.5));
    }
    assert_eq!((world.player.health, world.current_ammo(), world.player.score, world.player.lives), (100, 39, 5000, 4));
    assert_eq!(sounds(&world), ["HEALTH2SND", "GETAMMOSND", "BONUS4SND", "BONUS1UPSND"]);
}

#[test]
fn forty_thousand_points_are_a_life() {
    let mut world = training();
    world.items.push(item(ItemKind::Treasure(40_000), START, "BONUS4SND"));
    world.update(0.0, START);
    assert_eq!((world.player.lives, world.player.next_extra_life), (4, 80_000));
}

#[test]
fn doors_open_hold_and_close() {
    let map = room(5, &[(3, 2, 90)], &[]);
    let mut first = world(map.clone(), None);
    assert!(first.use_at(at(2.5, 2.5), EAST));
    first.update(0.75, at(2.5, 2.5));
    let half = first.doors[0].openness;
    assert!(half > 0.0 && half < 1.0);
    let mut world = reload(&first, world(map, None));
    assert_eq!(world.doors[0].openness, half);

    let away = at(1.5, 1.5);
    world.update(1.25, away);
    assert!(!world.is_wall(3, 2));
    world.update(4.4, away);
    world.update(1.0, away);
    assert!(world.is_wall(3, 2));
}

#[test]
fn using_an_open_door_closes_it() {
    let mut world = world(room(7, &[(4, 2, 90)], &[]), None);
    assert!(world.use_at(at(3.5, 2.5), EAST));
    world.update(2.0, at(3.1, 2.5));
    assert!(world.use_at(at(3.1, 2.5), EAST));
    world.update(2.0, at(3.1, 2.5));
    assert!(world.is_wall(4, 2));
}

#[test]
fn alerted_enemies_open_doors_in_their_way() {
    let mut world = world(room(5, &[(2, 2, 90)], &[(3, 2, 108)]), None);
    world.enemies[0].alerted = true;
    world.update(0.0, at(1.5, 2.5));
    assert_eq!(world.doors[0].motion, DoorMotion::Opening);
}

fn secret_door(sound_repeat_tics: Option<u32>) -> World {
    let secret = PushwallDefinition { name: "Secret door".into(), push_sound: Some("PUSH".into()), blocked_sound: None, sound_repeat_tics };
    let definition = GameDefinition { pushwalls: HashMap::from([(98, secret)]), ..GameDefinition::default() };
    world(room(7, &[(3, 2, 2)], &[(3, 2, 98)]), Some(definition))
}

#[test]
fn secret_walls_slide_two_tiles() {
    let mut world = secret_door(None);
    assert!(world.use_at(at(2.5, 2.5), EAST));
    world.update(4.0, at(2.5, 2.5));
    let world = reload(&world, secret_door(None));
    let wall = &world.pushwalls[0];
    assert_eq!((wall.position, wall.moving, wall.activated), (at(5.5, 2.5), false, true));
    assert!(!world.is_wall(3, 2) && world.is_wall(5, 2));
}

#[test]
fn noah_repeats_the_secret_wall_sound() {
    for (repeat, several) in [(Some(8), true), (None, false)] {
        let mut world = secret_door(repeat);
        assert!(world.use_at(at(2.5, 2.5), EAST));
        for _ in 0..20 {
            world.update(0.02, at(2.5, 2.5));
        }
        assert!(world.pushwalls[0].moving);
        assert_eq!(sounds(&world).len() > 1, several);
    }
}

#[test]
fn harder_settings_add_enemies() {
    let map = room(5, &[], &[(1, 1, 108), (2, 1, 144), (3, 1, 180)]);
    let count = |difficulty| World::new(map.clone(), difficulty, None, Rng::seeded(1)).enemies.len();
    assert_eq!([0, 1, 2, 3].map(count), [1, 1, 2, 3]);
}

#[test]
fn definitions_replace_the_built_in_tables() {
    let custom = ActorDefinition { health: vec![10, 20, 30, 40], movement_speed: Some(1.6), ..ActorDefinition::default() };
    let machinegun = WeaponDefinition { number: 2, name: "machinegun".into(), ammo_per_shot: 2, rapid_fire: true, ..WeaponDefinition::default() };
    let door = DoorDefinition { page: 3, name: "Unlocked".into(), ..DoorDefinition::default() };
    let hard = |(number, object): (u16, ObjectDefinition), difficulty| (number, ObjectDefinition { difficulty, ..object });
    let definition = GameDefinition {
        max_wall_tiles: 32,
        door_wall: 58,
        doors: HashMap::from([(90, door)]),
        actors: HashMap::from([("custom actor".into(), custom)]),
        weapons: HashMap::from([(2, machinegun)]),
        objects: HashMap::from([
            (19, ObjectDefinition { direction: Some("S".into()), ..object(19, "playerobj") }),
            hard(actor(108, "Custom actor", 222), 2),
            hard(actor(180, "Custom actor", 223), 3),
            bonus(43, "key_gold", 77),
            bonus(50, "weapon_machinegun", 79),
            (24, ObjectDefinition { page: Some(78), ..object(24, "block") }),
        ]),
        ..GameDefinition::default()
    };
    let map = room(7, &[(5, 1, 90)], &[(1, 1, 19), (1, 3, 108), (2, 3, 43), (1, 4, 180), (2, 4, 24), (3, 3, 50)]);
    let mut world = world(map, Some(definition));
    assert_eq!(world.spawn, Spawn { position: at(1.5, 1.5), yaw: PI });
    let [enemy] = &world.enemies[..] else { panic!("one enemy at this difficulty") };
    assert_eq!((enemy.health, enemy.page, enemy.movement_speed), (30, Some(222), 1.6));
    assert_eq!((&world.items[0].kind, world.items[0].page), (&ItemKind::Key(Key::Gold), Some(77)));
    assert_eq!((world.fixtures[0].page, world.fixtures[0].blocking), (78, true));
    assert_eq!(world.doors[0].page, 61);
    world.update(0.0, at(3.5, 3.5));
    assert_eq!(world.player.weapon, 2);
    assert!(world.weapon().rapid_fire);
}

#[test]
fn noah_weapons_draw_on_their_own_ammunition() {
    let weapon = |number, name: &str, pool: &str, projectile: Option<&str>| {
        let weapon = WeaponDefinition { number, name: name.into(), ammo_type: Some(pool.into()), ammo_per_shot: 1, ..WeaponDefinition::default() };
        (number, WeaponDefinition { projectile: projectile.map(str::to_owned), ..weapon })
    };
    let watermelon = ProjectileDefinition { name: "watermelon".into(), speed: 13.125, min_damage: 20, max_damage: 20, collision_radius: 0.5, sprite_page: Some(109) };
    let definition = GameDefinition {
        extension: "N3D".into(),
        weapons: HashMap::from([
            weapon(2, "machinegun", "feed", None),
            weapon(4, "flamethrower", "gas", None),
            weapon(5, "missile", "missile", Some("watermelon")),
        ]),
        projectiles: HashMap::from([("watermelon".into(), watermelon)]),
        objects: HashMap::from([
            bonus(41, "feed_bag", 90),
            bonus(55, "slingshot_4", 105),
            bonus(56, "gascan", 106),
            bonus(57, "slingshot_5", 107),
            bonus(58, "missiles_ammo", 108),
        ]),
        ..GameDefinition::default()
    };
    let map = room(8, &[], &[(1, 2, 55), (2, 2, 56), (3, 2, 57), (4, 2, 58), (5, 2, 41), (6, 2, 108)]);
    let mut first = world(map.clone(), Some(definition.clone()));
    first.update(0.0, at(1.5, 2.5));
    first.update(0.0, at(2.5, 2.5));
    assert_eq!(first.current_ammo(), 34);
    first.update(0.0, at(3.5, 2.5));
    first.update(0.0, at(4.5, 2.5));
    assert_eq!(first.current_ammo(), 10);

    let mut target = Enemy::new(99, EnemyKind::Guard, "", at(5.5, 2.5), Arc::default());
    target.health = 10;
    first.enemies.push(target);
    first.fire(at(4.5, 2.5), EAST);
    assert_eq!((first.current_ammo(), first.projectiles.len()), (9, 1));
    first.update(0.05, at(4.5, 2.5));
    assert!(first.projectiles.is_empty() && !first.enemies.last().unwrap().alive);

    first.player.add_ammo("feed", 99);
    first.update(0.0, at(5.5, 2.5));
    let mut restored = reload(&first, world(map, Some(definition)));
    assert_eq!((restored.player.ammo("feed"), restored.player.ammo_maximum("feed")), (109, 199));
    assert!(restored.select_weapon(5));
    assert_eq!(restored.current_ammo(), 10);
}

#[test]
fn noah_animals_are_known_by_name() {
    let camel = ActorDefinition { health: vec![10], ..ActorDefinition::default() };
    let definition = GameDefinition {
        extension: "N3D".into(),
        actors: HashMap::from([("carl the camel".into(), camel)]),
        objects: HashMap::from([bonus(39, "gold_key", 88), bonus(45, "feed", 94), actor(108, "Carl the Camel", 210)]),
        ..GameDefinition::default()
    };
    let mut world = world(room(5, &[], &[(3, 2, 108)]), Some(definition));
    assert_eq!((world.enemies[0].kind, world.enemies[0].actor.as_str()), (EnemyKind::Boss, "carl the camel"));
    let mut ram = Enemy::new(9, EnemyKind::Dog, "white ram", at(2.5, 2.5), Arc::default());
    ram.health = 1;
    world.enemies = vec![ram];
    world.fire(at(2.5, 3.5), NORTH);
    assert_eq!(world.player.score, 100);
    assert_eq!(world.items[0].kind, ItemKind::Ammo { pool: "feed".into(), amount: 5 });
}

#[test]
fn spear_bosses_fight_and_score_as_bosses() {
    let angel = ActorDefinition { health: vec![1450], ..ActorDefinition::default() };
    let definition = GameDefinition {
        actors: HashMap::from([("angel".into(), angel)]),
        objects: HashMap::from([actor(108, "Angel", 210)]),
        ..GameDefinition::default()
    };
    let mut world = world(room(5, &[], &[(2, 2, 108)]), Some(definition));
    assert_eq!((world.enemies[0].kind, world.enemies[0].health, world.enemies[0].reach().0), (EnemyKind::Boss, 1450, 6.0));
    world.enemies[0].health = 1;
    world.fire(at(2.5, 3.5), NORTH);
    assert_eq!(world.player.score, 5000);
}

#[test]
fn the_final_boss_ends_the_campaign_once() {
    let last = || profile(|profile| profile.victory_delay = Some(0.1));
    let mut world = training();
    let boss = guard_at(&mut world, 12.5);
    (boss.health, boss.profile) = (1, last());
    world.fire(START, NORTH);
    world.update(0.04, START);
    assert!(destinations(&world).is_empty());
    let mut restored = reload(&world, training());
    restored.enemies[0].profile = last();
    restored.update(0.06, START);
    restored.update(1.0, START);
    assert_eq!(destinations(&restored), [None]);
}

#[test]
fn death_costs_one_life_and_is_announced_once() {
    let mut world = training_with(2, &[0.1, 0.1, 0.5]);
    world.player.health = 8;
    world.player.weapons.insert(2);
    world.enemies[0].position = START;
    world.update(0.0, START);
    world.update(1.0, START);
    assert_eq!(world.events.iter().filter(|event| **event == Event::PlayerDied).count(), 1);
    assert!(world.can_continue());
    let again = world.restart().player;
    assert_eq!((again.health, again.lives, again.ammo(""), again.weapons), (100, 2, 8, BTreeSet::from([0, 1])));
}

#[test]
fn guards_shoot_from_afar_and_dogs_must_come_close() {
    let mut world = training_with(2, &[0.1, 0.1, 0.25]);
    world.enemies[0].position = at(2.5, 10.5);
    (world.enemies[1].position, world.enemies[1].kind) = (at(2.5, 10.5), EnemyKind::Dog);
    world.update(0.0, START);
    assert_eq!(world.player.health, 92);
}

#[test]
fn patrols_follow_the_arrows_on_the_map() {
    let guard = ActorDefinition { movement_speed: Some(1.0), ..ActorDefinition::default() };
    let patrol = ObjectDefinition { direction: Some("E".into()), state: Some("s_grdpath1".into()), patrol_speed: Some(1.0), ..actor(108, "Guard", 1).1 };
    let definition = GameDefinition {
        turns: HashMap::from([(90, "N".into())]),
        actors: HashMap::from([("guard".into(), guard)]),
        objects: HashMap::from([(108, patrol)]),
        ..GameDefinition::default()
    };
    let mut world = world(room(5, &[], &[(2, 2, 108), (3, 2, 90)]), Some(definition));
    world.update(0.5, at(0.9, 3.5));
    assert_eq!(world.enemies[0].position, at(3.0, 2.5));
    world.update(0.5, at(0.9, 3.5));
    assert_eq!((world.enemies[0].position, world.enemies[0].facing), (at(3.0, 2.0), Some(NORTH)));
}

fn elevator(switches: HashMap<u16, Option<u16>>) -> World {
    let map = MapDefinition { elevator_to: Some(1), alt_elevator_to: Some(9), ..MapDefinition::default() };
    let elevator = DoorDefinition { name: "Elevator".into(), ..DoorDefinition::default() };
    let definition = GameDefinition {
        maps: HashMap::from([(0, map)]),
        doors: HashMap::from([(100, elevator)]),
        alt_elevator_tiles: HashSet::from([107]),
        elevator_switches: switches,
        ..GameDefinition::default()
    };
    // Row 2: corridor, elevator door, car, switch. Row 4 starts on the secret-floor marker.
    let walls = [(2, 2, 100), (4, 2, 21), (2, 4, 107), (3, 4, 100)];
    world(room(7, &walls, &[]), Some(definition))
}

#[test]
fn an_elevator_door_ends_the_level_when_there_is_no_switch() {
    let mut world = elevator(HashMap::new());
    assert!(world.use_at(at(1.5, 2.5), EAST));
    assert!(world.use_at(at(2.5, 4.5), EAST));
    assert_eq!(destinations(&world), [Some(1), Some(9)]);
}

#[test]
fn an_elevator_switch_ends_the_level_when_there_is_one() {
    let mut world = elevator(HashMap::from([(21, Some(22))]));
    assert!(world.use_at(at(1.5, 2.5), EAST));
    assert!(destinations(&world).is_empty());
    world.update(2.0, at(1.5, 2.5));
    assert!(!world.is_wall(2, 2));
    assert!(world.use_at(at(3.5, 2.5), EAST));
    assert_eq!((destinations(&world), world.map.walls[2 * 7 + 4]), (vec![Some(1)], 22));
    assert!(sounds(&world).contains(&"LEVELDONESND"));
}
