//! The characters as figures in place of their pictures: 3D models with skeletal animation, or the same made of cubes.
//!
//! The models are not part of the program. They are read at run time from a folder of the player's own, `--figures <dir>`, or
//! else `actors` in the folder of the game's files: one `<name>.glb` for each of [`CAST`] that is there. Without any, or for
//! games other than Wolfenstein 3-D, there are only the pictures. Which of the three is drawn is chosen on the Change View
//! screen; see [`Characters`].
//!
//! A figure stands for an enemy, a shot or the other player of a duel. The rules' own state says what it does (see
//! [`motion`]); where it is ready, `view` leaves its picture out.
mod cubes;
mod motion;
mod template;
mod voxel;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use bevy::asset::AssetApp;
use bevy::asset::io::{AssetSource, AssetSourceBuilder};
use bevy::gltf::{Gltf, GltfLoaderSettings, GltfMaterialName, GltfMesh};
use bevy::platform::future::block_on;
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, poll_once};
use bevy::world_serialization::WorldInstanceReady;
use wolf_core::data::WolfData;
use wolf_core::world::{Enemy, Point, Projectile};

use self::motion::{Clip, Half, Input, MODEL_TILE, Motion, yaw_of};
use self::template::Template;
use crate::game::{Course, Game, Stage};
use crate::options::{self, Options};
use crate::profile::Characters;
use crate::view::{Pictures, Standing, TALL, TILE, Who};

/// Models named after the actors and shots they stand in for. The other player of a duel is an `ss`.
const CAST: [&str; 16] = [
    "guard", "officer", "ss", "dog", "mutant", "hans", "schabbs", "fakehitler", "mechahitler", "hitler", "giftmacher", "gretel",
    "fatface", "needle", "rocket", "fire",
];
/// How much larger the world draws a model than it is, sideways and upwards: [`MODEL_TILE`] metres are a tile and a wall.
const SCALE: Vec3 = Vec3::new(TILE / MODEL_TILE, TILE * TALL / MODEL_TILE, TILE / MODEL_TILE);
/// How high shots fly, in walls.
const SHOT_HEIGHT: f32 = 0.45;
/// The key light comes from above, behind the viewer and to one side.
const KEY_LIGHT: Vec3 = Vec3::new(-0.45, -0.75, -1.0);
/// A picture that took longer counts as this long, as for the rules.
const LONGEST_STEP: f32 = 0.2;

/// The models that are there to be had.
pub struct Models {
    folder: PathBuf,
    names: Vec<&'static str>,
}

impl Models {
    /// `None` if there are none, or if the game is not the one they show the characters of.
    pub fn find(options: &Options, data: &WolfData) -> Option<Self> {
        if !matches!(data.extension.as_str(), "WL1" | "WL6") {
            return None;
        }
        let folder = match &options.figures {
            Some(folder) => options::find(folder),
            None => options::find(&options.data).join("actors"),
        };
        // Bevy would look for a relative one beside the program.
        let folder = std::path::absolute(&folder).unwrap_or(folder);
        let names: Vec<_> = CAST.into_iter().filter(|name| folder.join(format!("{name}.glb")).is_file()).collect();
        if names.is_empty() {
            if options.figures.is_some() {
                eprintln!("--figures: no character models in {}", folder.display());
            }
            return None;
        }
        println!("figures: {} character models in {}", names.len(), folder.display());
        Some(Self { folder, names })
    }

    /// To be done before Bevy's own plugins are added.
    pub fn register(&self, app: &mut App) {
        let reader = AssetSource::get_default_reader(self.folder.to_string_lossy().into_owned());
        app.register_asset_source("figures", AssetSourceBuilder::new(reader));
    }
}

pub struct FiguresPlugin(pub Models);

impl Plugin for FiguresPlugin {
    fn build(&self, app: &mut App) {
        let names = self.0.names.clone();
        app.init_resource::<Troupe>()
            .add_systems(Startup, move |mut commands: Commands, server: Res<AssetServer>| {
                let loading = names.iter().map(|&name| {
                    // The file itself is kept too: the loader does not tell all that is wanted of it.
                    let load = server.load_builder().with_settings(|settings: &mut GltfLoaderSettings| settings.include_source = true);
                    (name, load.load::<Gltf>(format!("figures://{name}.glb")))
                });
                commands.insert_resource(Library { loading: loading.collect(), ..default() });
                light(&mut commands);
            })
            .add_systems(Update, (prepare, make_cubes, cast, aim_light).chain().after(Course).before(Pictures));
    }
}

#[derive(Resource, Default)]
struct Library {
    loading: Vec<(&'static str, Handle<Gltf>)>,
    ready: HashMap<&'static str, Template>,
    /// By the material's name in the files: the models share them.
    materials: HashMap<String, Handle<StandardMaterial>>,
    cubes: HashMap<&'static str, Cubes>,
}

/// The cube meshes of a model, one for each of its parts, or the work of making them.
enum Cubes {
    Making(Task<Vec<Option<Mesh>>>),
    Made(Vec<Option<Handle<Mesh>>>),
}

fn prepare(
    mut library: ResMut<Library>,
    server: Res<AssetServer>,
    (gltfs, files, meshes, clips): (Res<Assets<Gltf>>, Res<Assets<GltfMesh>>, Res<Assets<Mesh>>, Res<Assets<AnimationClip>>),
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    if library.loading.is_empty() {
        return;
    }
    let library = &mut *library;
    library.loading.retain(|(name, handle)| {
        if server.load_state(handle).is_failed() {
            warn!("The model of {name} cannot be read; its pictures are shown instead.");
            return false;
        }
        let Some(gltf) = gltfs.get(handle).filter(|_| server.is_loaded_with_dependencies(handle)) else { return true };
        match Template::new(gltf, &files, &meshes, &clips, &mut graphs) {
            Some(template) => {
                if template.parts.iter().any(|part| part.rigid) {
                    warn!("The model of {name} has parts without skin weights; they are not made into cubes.");
                }
                // What flies does not die.
                if !template.timing.has(Clip::Death) && !template.timing.has(Clip::Fly) {
                    warn!("The model of {name} has no Death animation; its dead are shown as pictures.");
                }
                library.ready.insert(name, template);
            }
            None => warn!("The model of {name} lacks something; its pictures are shown instead."),
        }
        false
    });
}

/// Makes the cubes once they are asked for, on threads of their own.
fn make_cubes(game: Res<Game>, mut library: ResMut<Library>, mut meshes: ResMut<Assets<Mesh>>) {
    if game.characters != Characters::Voxels {
        return;
    }
    let Library { ready, cubes: made, .. } = &mut *library;
    for (&name, template) in ready.iter() {
        match made.get_mut(name) {
            None => {
                let parts = template.parts.iter().map(|part| cubes::Triangles::of(meshes.get(&part.mesh)?, part.glass));
                let (parts, apart) = (parts.collect::<Vec<_>>(), template.apart.clone());
                let task = AsyncComputeTaskPool::get().spawn(async move { cubes::make(&parts, &apart) });
                made.insert(name, Cubes::Making(task));
            }
            Some(Cubes::Making(task)) => {
                if let Some(done) = block_on(poll_once(task)) {
                    let done = done.into_iter().map(|mesh| mesh.map(|mesh| meshes.add(mesh))).collect();
                    made.insert(name, Cubes::Made(done));
                }
            }
            Some(Cubes::Made(_)) => {}
        }
    }
}

/// One model in the world, on the same entity as its scene.
#[derive(Component)]
struct Figure {
    name: &'static str,
    motion: Motion,
    /// The skeleton's player and the meshes by their part, once the scene is there.
    player: Option<Entity>,
    parts: Vec<(Entity, usize)>,
    /// It wears the cubes.
    cubed: bool,
    /// The pose on its bones is final.
    resting: bool,
}

/// The figures of the floor being played.
#[derive(Resource, Default)]
struct Troupe {
    floor: u32,
    figures: HashMap<Who, Entity>,
}

/// What a figure stands for.
#[derive(Clone, Copy)]
enum Role<'a> {
    Enemy(&'a Enemy),
    Shot(&'a Projectile),
}

impl Role<'_> {
    fn name(self) -> &'static str {
        let name = match self {
            Role::Enemy(enemy) => &enemy.actor,
            Role::Shot(shot) => &shot.name,
        };
        CAST.into_iter().find(|figure| figure.eq_ignore_ascii_case(name)).unwrap_or_default()
    }

    fn position(self) -> Point {
        match self {
            Role::Enemy(enemy) => enemy.position,
            Role::Shot(shot) => shot.position,
        }
    }
}

fn input(enemy: &Enemy) -> Input {
    Input {
        id: enemy.id,
        position: [enemy.position.x, enemy.position.z],
        facing: enemy.facing.map(|facing| [facing.x, facing.z]),
        alive: enemy.alive,
        health: enemy.health,
        attack_time: enemy.attack_time,
        attack_tics: enemy.attack_tics,
        pain_time: enemy.pain_time,
        pain_pose: enemy.pain_pose,
        death_tics: enemy.death_tics,
    }
}

fn place(role: Role, motion: &Motion, shrink: f32) -> Transform {
    let at = role.position();
    let up = match role {
        Role::Enemy(_) => 0.0,
        Role::Shot(_) => SHOT_HEIGHT * TILE * TALL,
    };
    Transform {
        translation: Vec3::new(at.x as f32 * TILE, up, at.z as f32 * TILE),
        rotation: Quat::from_rotation_y(motion.yaw()),
        scale: SCALE * shrink,
    }
}

/// Keeps a figure for everyone there is one of, moves and poses them, and says which of them are ready to be seen.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn cast(
    mut commands: Commands,
    mut game: ResMut<Game>,
    stage: Res<State<Stage>>,
    time: Res<Time>,
    library: Res<Library>,
    mut troupe: ResMut<Troupe>,
    mut standing: ResMut<Standing>,
    mut figures: Query<(&mut Figure, &mut Transform, &mut Visibility)>,
    mut parts: Query<(&mut Mesh3d, &mut Visibility), Without<Figure>>,
    mut players: Query<&mut AnimationPlayer>,
) {
    let game = game.bypass_change_detection();
    standing.0.clear();
    let floor = game.world.is_some().then_some(game.floor).filter(|_| game.characters != Characters::Sprites);
    if floor != Some(troupe.floor) {
        troupe.figures.drain().for_each(|(_, entity)| commands.entity(entity).despawn());
        troupe.floor = floor.unwrap_or(0);
    }
    game.figures = 0;
    let Some(world) = game.world.as_ref().filter(|_| floor.is_some()) else { return };

    let rival = game.duel.as_ref().and_then(|duel| duel.figure());
    let enemies = world.enemies.iter().map(|enemy| (Who::Enemy(enemy.id), Role::Enemy(enemy)));
    let shots = world.projectiles.iter().map(|shot| (Who::Shot(shot.id), Role::Shot(shot)));
    let roles = enemies.chain(shots).chain(rival.map(|enemy| (Who::Rival, Role::Enemy(enemy))));

    let delta = if stage.get().scene() { time.delta_secs().min(LONGEST_STEP) } else { 0.0 };
    // The player's death stops the world, but not that of a duel.
    let stopped = *stage.get() == Stage::Dead && game.duel.is_none();
    let player = [game.at.x, game.at.z];
    let mut seen = HashSet::new();
    for (who, role) in roles {
        let Some((&name, template)) = library.ready.get_key_value(role.name()) else { continue };
        // The other player of a duel attacks the way it looks, not towards this one.
        let target = (who != Who::Rival).then_some(player);
        seen.insert(who);
        let Some(&entity) = troupe.figures.get(&who) else {
            let motion = match role {
                Role::Enemy(enemy) => {
                    let mut motion = Motion::new(&template.timing, &input(enemy));
                    motion.update(&input(enemy), target, 0.0);
                    motion
                }
                Role::Shot(shot) => {
                    let mut motion = Motion::looping(&template.timing, yaw_of(shot.direction.x as f32, shot.direction.z as f32));
                    motion.play(Clip::Fly, 0.0);
                    motion
                }
            };
            let at = place(role, &motion, template.shrink);
            let figure = Figure { name, motion, player: None, parts: Vec::new(), cubed: false, resting: false };
            let mut entity = commands.spawn((WorldAssetRoot(template.scene.clone()), figure, at, Visibility::Hidden));
            entity.observe(dress);
            troupe.figures.insert(who, entity.id());
            continue;
        };
        let Ok((mut figure, mut transform, mut visible)) = figures.get_mut(entity) else { continue };
        let figure = &mut *figure;
        if delta > 0.0 {
            match role {
                Role::Enemy(enemy) if stopped => figure.motion.linger(&input(enemy), delta),
                Role::Enemy(enemy) => figure.motion.update(&input(enemy), target, delta),
                Role::Shot(_) if stopped => {}
                Role::Shot(_) => figure.motion.play(Clip::Fly, delta),
            }
        }
        transform.set_if_neq(place(role, &figure.motion, template.shrink));

        // Smooth or cubes, as soon as there are cubes to put on.
        let cubed = game.characters == Characters::Voxels;
        let cubes = match library.cubes.get(name) {
            Some(Cubes::Made(cubes)) => Some(cubes),
            _ => None,
        };
        if figure.cubed != cubed && !figure.parts.is_empty() && (!cubed || cubes.is_some()) {
            for &(part, number) in &figure.parts {
                let Ok((mut mesh, mut shown)) = parts.get_mut(part) else { continue };
                let model = &template.parts[number];
                let worn = match cubes.filter(|_| cubed && !model.rigid) {
                    Some(cubes) => cubes[number].clone(),
                    None => Some(model.mesh.clone()),
                };
                *shown = if worn.is_some() { Visibility::Inherited } else { Visibility::Hidden };
                if let Some(worn) = worn {
                    mesh.0 = worn;
                }
            }
            figure.cubed = cubed;
        }

        let mut posed = figure.resting && figure.motion.settled();
        if !posed && let Some(mut animation) = figure.player.and_then(|player| players.get_mut(player).ok()) {
            pose(&mut animation, &template.nodes, &figure.motion);
            (posed, figure.resting) = (true, figure.motion.settled());
        }
        // A model that has no fall would stand there alive; then the pictures show the dying and the dead.
        let unfallen = matches!(role, Role::Enemy(enemy) if !enemy.alive) && !template.timing.has(Clip::Death);
        if posed && figure.cubed == cubed && !unfallen {
            standing.0.insert(who, entity);
        } else {
            visible.set_if_neq(Visibility::Hidden);
        }
    }
    troupe.figures.retain(|who, entity| {
        let stays = seen.contains(who);
        if !stays {
            commands.entity(*entity).despawn();
        }
        stays
    });
    game.figures = standing.0.len();
}

/// Puts what the motion says on the bones: the clips and their weights, each held at its own time.
fn pose(player: &mut AnimationPlayer, nodes: &[[Option<AnimationNodeIndex>; Clip::ALL.len()]; 2], motion: &Motion) {
    for (half, nodes) in [Half::Upper, Half::Lower].into_iter().zip(nodes) {
        for (clip, node) in Clip::ALL.into_iter().zip(nodes) {
            let Some(node) = *node else { continue };
            match motion.playing(half).find(|playing| playing.clip == clip) {
                Some(playing) => {
                    player.play(node).pause().set_weight(playing.weight).set_seek_time(playing.time);
                }
                None => {
                    player.stop(node);
                }
            }
        }
    }
}

/// Runs once the model's scene exists: finds its skeleton and meshes, and gives them the shared materials.
fn dress(
    ready: On<WorldInstanceReady>,
    mut figures: Query<&mut Figure>,
    children: Query<&Children>,
    players: Query<(), With<AnimationPlayer>>,
    meshes: Query<(&Mesh3d, Option<&GltfMaterialName>)>,
    mut library: ResMut<Library>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut commands: Commands,
) {
    let Ok(mut figure) = figures.get_mut(ready.entity) else { return };
    let Library { ready: templates, materials: shared, .. } = &mut *library;
    let Some(template) = templates.get(figure.name) else { return };
    for child in children.iter_descendants(ready.entity) {
        if players.contains(child) {
            figure.player = Some(child);
            commands.entity(child).insert(AnimationGraphHandle(template.graph.clone()));
        }
        let Ok((mesh, name)) = meshes.get(child) else { continue };
        if let Some(number) = template.parts.iter().position(|part| part.mesh == mesh.0) {
            figure.parts.push((child, number));
        }
        if let Some(name) = name {
            let material = shared.entry(name.0.clone()).or_insert_with(|| materials.add(material(&name.0)));
            commands.entity(child).insert(MeshMaterial3d(material.clone()));
        }
    }
}

/// Colours are painted on the vertices, except for what glows, so a handful of materials serves the whole cast.
fn material(name: &str) -> StandardMaterial {
    let base = StandardMaterial { perceptual_roughness: 0.95, reflectance: 0.15, ..default() };
    if let Some(colour) = name.strip_prefix("glow") {
        // Blender numbers names that occur twice, as in `glow#ff0000.001`.
        let colour = Srgba::hex(colour.get(..7).unwrap_or_default()).unwrap_or(Srgba::WHITE);
        StandardMaterial { base_color: colour.into(), unlit: true, ..base }
    } else if name.starts_with("metal") {
        StandardMaterial { perceptual_roughness: 0.42, reflectance: 0.3, ..base }
    } else if name.starts_with("glass") {
        let base_color = Color::WHITE.with_alpha(0.28);
        StandardMaterial { base_color, alpha_mode: AlphaMode::Blend, perceptual_roughness: 0.15, reflectance: 0.6, ..base }
    } else {
        base
    }
}

#[derive(Component)]
struct KeyLight;

/// The floor and its pictures take no light; the figures are the only things these fall on.
fn light(commands: &mut Commands) {
    commands.insert_resource(GlobalAmbientLight { color: Color::srgb(1.0, 0.98, 0.95), brightness: 700.0, ..default() });
    let sun = DirectionalLight { color: Color::srgb(1.0, 0.97, 0.9), illuminance: 2500.0, ..default() };
    commands.spawn((sun, Transform::default(), KeyLight));
}

/// The key light turns with the player, so that what is faced is lit from his side. Not with the head in a headset.
fn aim_light(game: Res<Game>, mut lights: Query<&mut Transform, With<KeyLight>>) {
    let turn = Quat::from_rotation_y(game.yaw as f32) * Transform::default().looking_to(KEY_LIGHT, Vec3::Y).rotation;
    for mut light in &mut lights {
        light.set_if_neq(Transform::from_rotation(turn));
    }
}
