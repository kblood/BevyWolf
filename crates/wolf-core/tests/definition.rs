//! Parsing of WolfSharp's game XML.

use wolf_core::definition::{ActorDefinition, EndingSlide, Frame, GameDefinition, parse};

fn actor(xml: &str, name: &str) -> ActorDefinition {
    let definition = parse(&format!("<Game><VSwap><Actors>{xml}</Actors></VSwap></Game>")).unwrap();
    definition.actors[name].clone()
}

#[test]
fn everything_in_a_complete_definition() {
    let definition = parse(
        r##"<?xml version="1.0"?>
        <!DOCTYPE Game>
        <Game Name="Test Game" Extension="TST">
          <VgaGraph><Questions><Question Text="A question" Ref="A ref"><Answer>Wrong</Answer><Answer Correct="true">Right</Answer></Question></Questions></VgaGraph>
          <VSwap Sqrt="32" FourBytePageLengths="true" RleSprites="false" VoxelWeapons="true">
            <WallPlane MaxWallTiles="32" DoorWall="58">
              <Door Tile="92" Name="Gold" Page="3" OpenSound="OPEN" CloseSound="CLOSE" LockedSound="LOCKED" />
              <Elevator Tile="21" PressedTile="22" Faces="EastWest"/><AltElevator Tile="107" />
            </WallPlane>
            <Sprites><Sprite Name="SPR_TEST" Page="123" /></Sprites>
            <DigiSounds SampleRate="11111"><DigiSound Name="D_GUNSHTSND" Number="15" /></DigiSounds>
            <Actors>
              <Actor Name="Test Guard" HP="10,20,30,40" Chase="stand" Attack="fire" Death="fire" OnAlert="A_TestAlert" Reaction="7-21" FullVision="true">
                <State Name="stand" Shape="SPR_TEST" Speed="1536" /><State Name="fire" Shape="SPR_TEST" Action="A_TestProjectile" />
              </Actor>
              <Function Name="A_TestAlert">PlayLocalSound("HALTSND")</Function>
              <Function Name="A_TestProjectile">RequestProjectile("test-shot")</Function>
            </Actors>
            <GameplayWeapons><GameplayWeapon Name="testgun" WeaponNumber="2" FireState="fire" AmmoPerShot="3" FireSound="TESTFIRE" NoAmmoSound="NOAMMO" RapidFire="true" /></GameplayWeapons>
            <Projectiles><Projectile Name="test-shot" InitialState="fire" MinDamage="2" MaxDamage="8" Speed="12288" ActorCollisionSize="32768" /></Projectiles>
            <StatInfo>
              <BonusScript Name="FinalPickup">RequestGameplayMapTransition(9, true)</BonusScript>
              <Pushwall Number="98" Name="Secret Door" DigiSound="PUSH" BlockedSound="NOPE" SoundRepeatTics="8" />
              <ObjectType Number="19" ObClass="playerobj" Direction="N" />
              <ObjectType Number="108" ObClass="actor" Actor="Test Guard" Difficulty="2" State="stand" />
              <Turn Number="90" Direction="N" Name="Turn north" />
              <ObjectType Number="43" ObClass="bonus" Page="88" Script="FinalPickup" Name="Final Pickup" />
            </StatInfo>
          </VSwap>
          <Maps Floor="25" Ceiling="29"><Map Number="0" Music="TEST_MUS" Ceiling="191" ElevatorTo="4" AltElevatorTo="9" Par="00:01:30" /></Maps>
          <Audio AudioHead="AUDIOHED.TST" AudioT="AUDIOT.TST" StartMusic="8" StartAdlibSounds="4"><Imf Number="2" Name="TEST_MUS" /><Sound Number="3" Name="HALTSND" /></Audio>
        </Game>"##,
    )
    .unwrap();
    assert_eq!((definition.name.as_str(), definition.extension.as_str()), ("Test Game", "TST"));
    assert_eq!((definition.max_wall_tiles, definition.door_wall, definition.sprite_size, definition.sample_rate), (32, 58, 32, 11111));
    assert!(definition.four_byte_page_lengths && !definition.rle_sprites && definition.voxel_weapons);
    assert_eq!(definition.digital_sounds["d_gunshtsnd"], 15);
    assert_eq!(definition.sprite_pages["SPR_TEST"], 123);

    let door = &definition.doors[&93];
    assert_eq!((door.page, door.open_sound.as_deref(), door.close_sound.as_deref(), door.locked_sound.as_deref()), (3, Some("OPEN"), Some("CLOSE"), Some("LOCKED")));
    let pushwall = &definition.pushwalls[&98];
    assert_eq!((pushwall.push_sound.as_deref(), pushwall.blocked_sound.as_deref(), pushwall.sound_repeat_tics), (Some("PUSH"), Some("NOPE"), Some(8)));
    assert_eq!(definition.elevator_switches[&21], Some(22));
    assert!(definition.alt_elevator_tiles.contains(&107));

    let object = &definition.objects[&108];
    assert_eq!((object.actor.as_deref(), object.page, object.difficulty, object.patrol_speed), (Some("Test Guard"), Some(123), 2, Some(1.640625)));
    assert_eq!(definition.objects[&43].destination_map, Some(9));
    assert_eq!(definition.turns[&90], "N");

    let guard = &definition.actors["test guard"];
    assert_eq!((guard.health.as_slice(), guard.movement_speed), (&[10, 20, 30, 40][..], Some(1.640625)));
    assert_eq!((guard.attack_projectile.as_deref(), guard.alert_sound.as_deref()), (Some("test-shot"), Some("HALTSND")));
    assert_eq!((guard.reaction, guard.full_vision), (Some((7, 21)), true));
    assert_eq!((guard.death_frames.as_slice(), guard.attack_frames.as_slice()), (&[Frame { page: 123, tics: 0 }][..], &[Frame { page: 123, tics: 0 }][..]));

    let weapon = &definition.weapons[&2];
    assert_eq!((weapon.name.as_str(), weapon.ammo_per_shot, weapon.rapid_fire), ("testgun", 3, true));
    assert_eq!((weapon.fire_sound.as_deref(), weapon.no_ammo_sound.as_deref(), weapon.projectile.as_deref()), (Some("TESTFIRE"), Some("NOAMMO"), Some("test-shot")));
    let shot = &definition.projectiles["test-shot"];
    assert_eq!((shot.speed, shot.min_damage, shot.max_damage, shot.collision_radius, shot.sprite_page), (13.125, 2, 8, 0.5, Some(123)));

    let audio = definition.audio.as_ref().unwrap();
    assert_eq!((audio.audio_head.as_str(), audio.audio_t.as_str(), audio.start_music, audio.start_adlib), ("AUDIOHED.TST", "AUDIOT.TST", 8, Some(4)));
    assert_eq!((audio.songs[&2].as_str(), audio.effects[&3].as_str()), ("TEST_MUS", "HALTSND"));
    let map = &definition.maps[&0];
    assert_eq!((map.floor, map.ceiling, map.music.as_deref(), map.par_seconds), (Some(25), Some(191), Some("TEST_MUS"), Some(90.0)));
    assert_eq!((map.elevator_to, map.alt_elevator_to), (Some(4), Some(9)));
    let question = &definition.quiz[0];
    assert_eq!((question.text.as_str(), question.reference.as_str(), question.answers.len(), question.correct), ("A question", "A ref", 2, 1));
}

#[test]
fn damaged_or_foreign_xml_is_refused() {
    assert!(parse("<Game><VSwap></Game>").is_err());
    assert!(parse("<Html />").is_err());
    assert!(parse("\u{feff}<Game />").is_ok());
}

#[test]
fn named_palettes_cover_wall_ranges() {
    let colors = |first: &str| (0..256).map(|index| format!(r#"<Color Hex="{}" />"#, if index == 1 { first } else { "#000000" })).collect::<String>();
    let xml = format!(
        r#"<Game><Palettes><Palette>{}</Palette><Palette Name="Night">{}</Palette></Palettes>
        <VSwap><WallPaletteRanges><WallPaletteRange First="3" Last="4" Palette="night" /></WallPaletteRanges></VSwap></Game>"#,
        colors("#0000A8"),
        colors("#0C2238")
    );
    let definition = parse(&xml).unwrap();
    assert_eq!(definition.palette[1], [0, 0, 168, 255]);
    assert_eq!((definition.wall_palettes[&3][1], definition.wall_palettes[&4][1]), ([12, 34, 56, 255], [12, 34, 56, 255]));
    assert!(!definition.wall_palettes.contains_key(&5));
}

#[test]
fn snoozing_needs_all_three_pages() {
    let snooze = |count: usize| {
        let sprites: String = (1..=count).map(|index| format!(r#"<Sprite Name="SPR_SNOOZE_{index}" Page="{}" />"#, 108 + index)).collect();
        parse(&format!("<Game><VSwap><Sprites>{sprites}</Sprites></VSwap></Game>")).unwrap().snooze_pages
    };
    assert_eq!((snooze(3), snooze(2)), (Some([109, 110, 111]), None));
}

#[test]
fn animations_end_where_they_repeat() {
    let definition = parse(
        r#"<Game><VSwap><Sprites>
          <Sprite Name="WALK" Page="50" /><Sprite Name="AIM" Page="60" /><Sprite Name="SHOOT" Page="61" />
          <Sprite Name="DIE_1" Page="197" /><Sprite Name="DIE_2" Page="198" /><Sprite Name="DEAD" Page="200" />
        </Sprites><Actors>
          <Actor Name="Guard" HP="25" Chase="chase1" Attack="aim" Death="die1" />
          <State Name="chase1" Shape="WALK" Rotate="true" Tics="10" Next="chase1" />
          <State Name="aim" Shape="AIM" Tics="20" Next="shoot" />
          <State Name="shoot" Shape="SHOOT" Tics="20" Next="chase1" />
          <State Name="die1" Shape="DIE_1" Tics="15" Next="die2" />
          <State Name="die2" Shape="DIE_2" Tics="15" Next="die3" />
          <State Name="die3" Shape="DEAD" Tics="0" Next="die3" />
        </Actors></VSwap></Game>"#,
    )
    .unwrap();
    let guard = &definition.actors["guard"];
    let frames = |pages: &[(usize, u32)]| pages.iter().map(|(page, tics)| Frame { page: *page, tics: *tics }).collect::<Vec<_>>();
    assert_eq!(guard.death_frames, frames(&[(197, 15), (198, 15), (200, 0)]));
    assert_eq!(guard.attack_frames, frames(&[(60, 20), (61, 20)]));
    assert_eq!((guard.walk_frames.clone(), guard.sprite_page, guard.rotates), (frames(&[(50, 10)]), Some(50), true));
}

fn ending(xml: &str) -> Vec<(String, f64)> {
    let GameDefinition { ending, .. } = parse(xml).unwrap();
    ending.into_iter().map(|EndingSlide { text, seconds }| (text, seconds)).collect()
}

#[test]
fn endings_follow_the_menus() {
    let spear = ending(
        r#"<Game Extension="SOD"><Menus>
          <Menu Name="EndSpear11"><Picture Name="ENDSCREEN11PIC" X="0" Y="0" /><Pause>NavigateToMenu("EndSpearText1")</Pause></Menu>
          <Menu Name="EndSpearText1"><Text X="20" Y="180">Line one.&#10;Line two.</Text><Pause Duration="00:00:10">NavigateToMenu("EndSpearText2")</Pause></Menu>
          <Menu Name="EndSpearText2"><Text X="16" Y="180">Final line.</Text><Pause Duration="00:00:10">NavigateToMenu("EndSpear4")</Pause></Menu>
          <Menu Name="EndSpear4"><Pause>NavigateToMenu("HighScores")</Pause></Menu>
          <Menu Name="HighScores"><Text Id="Name0" X="16" Y="76"> </Text><Pause Duration="00:00:09">EndGame()</Pause></Menu>
        </Menus></Game>"#,
    );
    assert_eq!(spear, [("Line one.\nLine two.".into(), 10.0), ("Final line.".into(), 10.0)]);
    let looping = ending(
        r#"<Game Extension="N3D"><Menus>
          <Menu Name="CharacterCast_1"><Text>Goat</Text><Pause Duration="00:00:03">NavigateToMenu("CharacterCast_2")</Pause></Menu>
          <Menu Name="CharacterCast_2"><Text>Sheep</Text><Pause Duration="00:00:03">NavigateToMenu("CharacterCast_1")</Pause></Menu>
        </Menus></Game>"#,
    );
    assert_eq!(looping, [("Goat".into(), 3.0), ("Sheep".into(), 3.0)]);
    assert!(ending(r#"<Game Extension="WL6"><Menus><Menu Name="Victory"><Pause>NavigateToArticle("EndArt")</Pause></Menu></Menus></Game>"#).is_empty());
}

#[test]
fn projectiles_are_known_by_action_or_actor() {
    let thrower = actor(
        r#"<Actor Name="Thrower" HP="10" Attack="throw1" /><State Name="throw1" Shape="pose" Next="throw2" /><State Name="throw2" Shape="pose" Action="T_GiftThrow" />"#,
        "thrower",
    );
    assert_eq!(thrower.attack_projectile.as_deref(), Some("rocket"));
    for (name, projectile) in [("Angel", "spark"), ("Death", "hrocket"), ("Will", "rocket")] {
        let xml = format!(r#"<Actor Name="{name}" HP="1" Attack="attack" /><State Name="attack" Shape="pose" Action="T_Launch" />"#);
        assert_eq!(actor(&xml, &name.to_lowercase()).attack_projectile.as_deref(), Some(projectile));
    }
}

#[test]
fn weapons_find_their_projectile_along_the_whole_chain() {
    let definition = parse(
        r#"<Game><VSwap><Actors>
          <Function Name="A_CantaloupeAttack">RequestProjectile("cantaloupe")</Function>
          <State Name="fire1" Shape="pose" Next="fire2" /><State Name="fire2" Shape="pose" Action="A_CantaloupeAttack" />
        </Actors><GameplayWeapons><GameplayWeapon Name="flamethrower" WeaponNumber="4" FireState="fire1" /></GameplayWeapons></VSwap></Game>"#,
    )
    .unwrap();
    assert_eq!(definition.weapons[&4].projectile.as_deref(), Some("cantaloupe"));
}

#[test]
fn death_scripts_become_morphs_and_victories() {
    let mecha = actor(
        r#"<Actor Name="Mecha" HP="10" Death="die1" />
          <State Name="die1" Shape="pose" Tics="10" Next="die2" /><State Name="die2" Shape="pose" Tics="10" Next="die3" />
          <State Name="die3" Shape="pose" Tics="10" Action="A_HitlerMorph" />"#,
        "mecha",
    );
    assert_eq!((mecha.morph_actor.as_deref(), mecha.morph_delay), (Some("hitler"), Some(20.0 / 70.0)));
    let angel = actor(
        r#"<Actor Name="Angel" HP="1" Death="die1" /><State Name="die1" Shape="pose" Tics="10" Next="die2" /><State Name="die2" Shape="pose" Tics="20" Action="A_Victory" />"#,
        "angel",
    );
    assert_eq!(angel.victory_delay, Some(10.0 / 70.0));
}

#[test]
fn think_functions_shape_behaviour() {
    let chaser = |think: &str| actor(&format!(r#"<Actor Name="A" HP="5" Chase="chase" /><State Name="chase" Shape="pose" Think="{think}" Speed="800" />"#), "a");
    assert_eq!(chaser("T_Ghosts").touch_damage, Some(2.0));
    assert!(chaser("T_Gift").flee_when_near && !chaser("T_Chase").flee_when_near);
    let uber = actor(r#"<Actor Name="Uber" HP="1" Attack="shoot" /><State Name="shoot" Shape="pose" Action="T_UShoot" />"#, "uber");
    assert_eq!(uber.point_blank_damage, Some(10));
}
