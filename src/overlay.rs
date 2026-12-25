//! 320 x 200 dots before the camera, for the status bar, the messages and the menus, and the weapon behind them.
//!
//! The dots lie on twenty faces with a picture of 64 x 64 each: a size every machine can draw. Only pictures that changed are sent.
use bevy::prelude::*;
use wolf_core::vga::{Font, Picture};

use crate::game::Game;
use crate::view::{Eye, Faces, HALF_HEIGHT, Looks, image, keep_blue};

pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 200;
/// The rest of the height is the status bar's.
pub const VIEW: usize = 160;
const PART: usize = 64;
/// The game's own colour for "nothing here".
pub const CLEAR: u8 = 255;
/// Just behind the nearest that is drawn.
const NEAR: f32 = 0.3;

#[derive(Resource)]
pub struct Canvas {
    pub dots: Vec<u8>,
    sent: Vec<u8>,
}

impl Canvas {
    pub fn fill(&mut self, (x, y): (usize, usize), (width, height): (usize, usize), colour: u8) {
        for row in y..(y + height).min(HEIGHT) {
            self.dots[row * WIDTH + x..row * WIDTH + (x + width).min(WIDTH)].fill(colour);
        }
    }

    pub fn picture(&mut self, (x, y): (usize, usize), picture: &Picture) {
        for (index, dot) in picture.pixels.iter().enumerate() {
            self.dot(x + index % picture.width, y + index / picture.width, *dot);
        }
    }

    pub fn text(&mut self, (mut x, y): (usize, usize), text: &str, font: &Font, colour: u8) {
        for glyph in text.chars().filter_map(|letter| font.glyph(letter)) {
            for (index, _) in glyph.ink.iter().enumerate().filter(|(_, ink)| **ink != 0) {
                self.dot(x + index % glyph.width, y + index / glyph.width, colour);
            }
            x += glyph.width;
        }
    }

    pub fn centred(&mut self, y: usize, text: &str, font: &Font, colour: u8) {
        self.text((WIDTH.saturating_sub(font.measure(text)) / 2, y), text, font, colour);
    }

    fn dot(&mut self, x: usize, y: usize, colour: u8) {
        if x < WIDTH && y < HEIGHT {
            self.dots[y * WIDTH + x] = colour;
        }
    }
}

#[derive(Component)]
struct Part(usize, Handle<Image>);
#[derive(Component)]
struct Weapon;
#[derive(Component)]
struct Pain;

pub fn plugin(app: &mut App) {
    app.insert_resource(Canvas { dots: vec![CLEAR; WIDTH * HEIGHT], sent: vec![CLEAR; WIDTH * HEIGHT] })
        .add_systems(PostStartup, hang)
        .add_systems(PostUpdate, (send, weapon, pain));
}

/// The place of a rectangle of dots before the eye. `depth` 1 is right before it, more is farther back.
fn face(left: f32, top: f32, width: f32, height: f32, depth: f32) -> Mesh {
    let near = NEAR * depth;
    let dot = 2.0 * HALF_HEIGHT * near / HEIGHT as f32;
    let wide = dot * (4.0 / 3.0) * HEIGHT as f32 / WIDTH as f32;
    let corner = |x: f32, y: f32| Vec3::new((x - WIDTH as f32 / 2.0) * wide, (HEIGHT as f32 / 2.0 - y) * dot, -near);
    let mut faces = Faces::default();
    faces.add([corner(left, top + height), corner(left + width, top + height), corner(left + width, top), corner(left, top)], 1.0);
    faces.mesh()
}

fn hang(
    mut commands: Commands,
    eye: Single<Entity, With<Eye>>,
    game: Res<Game>,
    (mut meshes, mut images, mut materials): (ResMut<Assets<Mesh>>, ResMut<Assets<Image>>, ResMut<Assets<StandardMaterial>>),
) {
    let size = PART as f32;
    let mut hung = Vec::new();
    for index in 0..WIDTH / PART * HEIGHT.div_ceil(PART) {
        let (x, y) = (index % (WIDTH / PART) * PART, index / (WIDTH / PART) * PART);
        let picture = images.add(image(PART as u32, vec![0; PART * PART * 4]));
        let material = StandardMaterial { base_color_texture: Some(picture.clone()), alpha_mode: AlphaMode::Mask(0.5), unlit: true, fog_enabled: false, ..default() };
        let mesh = Mesh3d(meshes.add(face(x as f32, y as f32, size, size, 1.0)));
        hung.push(commands.spawn((Part(index, picture), mesh, MeshMaterial3d(materials.add(material)), Transform::default(), Visibility::Hidden)).id());
    }
    // As high as the view, in its middle, standing on the status bar.
    let high = VIEW as f32;
    let mesh = Mesh3d(meshes.add(face((WIDTH as f32 - high) / 2.0, 0.0, high, high, 1.1)));
    hung.push(commands.spawn((Weapon, mesh, MeshMaterial3d::<StandardMaterial>(Handle::default()), Transform::default(), Visibility::Hidden)).id());
    let red = StandardMaterial { base_color: Color::srgba(0.8, 0.0, 0.0, 0.35), alpha_mode: AlphaMode::Blend, unlit: true, fog_enabled: false, ..default() };
    let mesh = Mesh3d(meshes.add(face(-(WIDTH as f32), 0.0, WIDTH as f32 * 3.0, high, 1.2)));
    hung.push(commands.spawn((Pain, mesh, MeshMaterial3d(materials.add(red)), Transform::default(), Visibility::Hidden)).id());
    // A screen wider than the old ones shows the bar's own colour beside it.
    let bar = game.data.graphics.hud.as_ref().and_then(|hud| game.data.graphics.picture(hud.status_bar)).and_then(|bar| bar.pixels.first());
    let [red, green, blue, _] = game.data.vswap.options.palette[usize::from(*bar.unwrap_or(&0))];
    let colour = materials.add(StandardMaterial { base_color: Color::srgb_u8(red, green, blue), unlit: true, fog_enabled: false, ..default() });
    for left in [-(WIDTH as f32), WIDTH as f32] {
        let mesh = Mesh3d(meshes.add(face(left, high, WIDTH as f32, HEIGHT as f32 - high, 1.0)));
        hung.push(commands.spawn((mesh, MeshMaterial3d(colour.clone()), Transform::default())).id());
    }
    commands.entity(*eye).add_children(&hung);
}

fn send(mut canvas: ResMut<Canvas>, game: Res<Game>, mut parts: Query<(&Part, &mut Visibility)>, mut images: ResMut<Assets<Image>>) {
    let canvas = canvas.bypass_change_detection();
    if canvas.dots == canvas.sent {
        return;
    }
    let palette = &game.data.vswap.options.palette;
    for (Part(index, picture), mut visible) in &mut parts {
        let (left, top) = (index % (WIDTH / PART) * PART, index / (WIDTH / PART) * PART);
        let rows = || (top..(top + PART).min(HEIGHT)).map(|y| y * WIDTH + left..y * WIDTH + left + PART);
        if rows().all(|row| canvas.dots[row.clone()] == canvas.sent[row]) {
            continue;
        }
        visible.set_if_neq(if rows().any(|row| canvas.dots[row].iter().any(|dot| *dot != CLEAR)) { Visibility::Inherited } else { Visibility::Hidden });
        let mut rgba = Vec::with_capacity(PART * PART * 4);
        for dot in rows().flat_map(|row| &canvas.dots[row]) {
            rgba.extend(if *dot == CLEAR { [0; 4] } else { palette[usize::from(*dot)] });
        }
        rgba.as_chunks_mut().0.iter_mut().for_each(keep_blue);
        rgba.resize(PART * PART * 4, 0);
        if let Some(mut image) = images.get_mut(picture) {
            image.data = Some(rgba);
        }
    }
    canvas.sent.copy_from_slice(&canvas.dots);
}

fn weapon(
    game: Res<Game>,
    stage: Res<State<crate::game::Stage>>,
    mut looks: ResMut<Looks>,
    weapon: Single<(&mut Visibility, &mut MeshMaterial3d<StandardMaterial>), With<Weapon>>,
    (mut images, mut materials): (ResMut<Assets<Image>>, ResMut<Assets<StandardMaterial>>),
) {
    let (mut visible, mut material) = weapon.into_inner();
    let page = game.weapon_page().filter(|_| *stage.get() == crate::game::Stage::Playing);
    visible.set_if_neq(if page.is_some() { Visibility::Inherited } else { Visibility::Hidden });
    if let Some(page) = page {
        let look = looks.page(page, &game, &mut images, &mut materials);
        if material.0 != look {
            material.0 = look;
        }
    }
}

fn pain(game: Res<Game>, mut pain: Single<&mut Visibility, With<Pain>>) {
    pain.set_if_neq(if game.world.is_some() && game.pain > 0.4 { Visibility::Inherited } else { Visibility::Hidden });
}
