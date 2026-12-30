//! 320 x 200 dots before the camera, for the status bar, the messages and the menus, and the weapon behind them.
#[cfg(feature = "pc")]
use bevy::prelude::*;
use wolf_core::vga::{Font, Picture};


pub use wolf_core::retro::{HEIGHT, VIEW_HEIGHT as VIEW, WIDTH};
/// The game's own colour for "nothing here".
pub const CLEAR: u8 = 255;

#[cfg_attr(feature = "pc", derive(Resource))]
pub struct Canvas {
    pub dots: Vec<u8>,
}

impl Default for Canvas {
    fn default() -> Self {
        Self { dots: vec![CLEAR; WIDTH * HEIGHT] }
    }
}

impl Canvas {
    pub fn fill(&mut self, (x, y): (usize, usize), (width, height): (usize, usize), colour: u8) {
        for row in y..(y + height).min(HEIGHT) {
            self.dots[row * WIDTH + x..row * WIDTH + (x + width).min(WIDTH)].fill(colour);
        }
    }

    pub fn picture(&mut self, (x, y): (usize, usize), picture: &Picture) {
        self.picture_region((x, y), picture, (0, 0), (picture.width, picture.height));
    }

    pub fn picture_region(&mut self, (x, y): (usize, usize), picture: &Picture, (left, top): (usize, usize), (width, height): (usize, usize)) {
        let width = width.min(picture.width.saturating_sub(left)).min(WIDTH.saturating_sub(x));
        let height = height.min(picture.height.saturating_sub(top)).min(HEIGHT.saturating_sub(y));
        if width == 0 || height == 0 {
            return;
        }
        for row in 0..height {
            let from = (top + row) * picture.width + left;
            let to = (y + row) * WIDTH + x;
            self.dots[to..to + width].copy_from_slice(&picture.pixels[from..from + width]);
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

    /// Ordered reveal of small blocks, stable across frames and independent of simulation RNG.
    pub fn dissolve(&mut self, phase: usize) {
        let limit = phase.min(20) * 16_384 / 20;
        if limit == 16_384 {
            self.fill((0, 0), (WIDTH, VIEW), 41);
            return;
        }
        for i in 0..WIDTH * VIEW / 4 {
            let scrambled = (i ^ (i >> 7)).wrapping_mul(7_873) & 16_383;
            if scrambled < limit {
                self.fill((2 * (i % (WIDTH / 2)), 2 * (i / (WIDTH / 2))), (2, 2), 41);
            }
        }
    }

    fn dot(&mut self, x: usize, y: usize, colour: u8) {
        if x < WIDTH && y < HEIGHT {
            self.dots[y * WIDTH + x] = colour;
        }
    }
}

#[cfg(feature = "pc")]
pub use gpu::plugin;
#[cfg(all(feature = "vr", not(target_arch = "wasm32")))]
pub use gpu::{SHEET_AWAY, SHEET_DROP, SHEET_WIDE, Sheet, flash};

#[cfg(feature = "pc")]
mod gpu {
    use bevy::image::{ImageAddressMode, ImageSampler};

    use super::*;
    use crate::game::Game;
    use crate::view::{Eye, Faces, HALF_HEIGHT, Looks, image, keep_blue};

    const PART: usize = 64;
    const NEAR: f32 = 0.3;
    /// How far before the eye the canvas hangs, and how wide it is there; a headset takes it from there to a panel.
    #[cfg(all(feature = "vr", not(target_arch = "wasm32")))]
    pub const SHEET_AWAY: f32 = NEAR;
    #[cfg(all(feature = "vr", not(target_arch = "wasm32")))]
    pub const SHEET_WIDE: f32 = 2.0 * HALF_HEIGHT * NEAR * 4.0 / 3.0;
    /// How far the middle of the canvas is below straight ahead there: half the status bar, as the eye looks at the middle of the view.
    #[cfg(all(feature = "vr", not(target_arch = "wasm32")))]
    pub const SHEET_DROP: f32 = 2.0 * HALF_HEIGHT * NEAR * (HEIGHT - VIEW) as f32 / 2.0 / HEIGHT as f32;

    /// One of the pieces of the canvas.
    #[derive(Component)]
    pub struct Sheet;
    /// The bar's own colour beside the status bar.
    #[derive(Component)]
    struct Side;
    #[derive(Component)]
    struct Part(usize, Handle<Image>);
    #[derive(Component)]
    struct Weapon;
    #[derive(Component)]
    struct Pain;

    pub fn plugin(app: &mut App) {
        app.init_resource::<Canvas>()
            .add_systems(PostStartup, hang)
            .add_systems(PostUpdate, (send, weapon, pain, sides));
    }

    /// The place of a rectangle of dots before the eye. `depth` 1 is right before it, more is farther back.
    fn face(left: f32, top: f32, width: f32, height: f32, depth: f32) -> Mesh {
        let near = NEAR * depth;
        let dot = 2.0 * HALF_HEIGHT * near / HEIGHT as f32;
        let wide = dot * (4.0 / 3.0) * HEIGHT as f32 / WIDTH as f32;
        // Straight ahead is the middle of the view above the status bar (see `view::Lens`).
        let corner = |x: f32, y: f32| Vec3::new((x - WIDTH as f32 / 2.0) * wide, (VIEW as f32 / 2.0 - y) * dot, -near);
        let mut faces = Faces::default();
        faces.add([corner(left, top + height), corner(left + width, top + height), corner(left + width, top), corner(left, top)], 1.0);
        faces.mesh()
    }

    /// The picture of one piece of the canvas. It does not repeat: with several samples to a dot of the screen, one on a piece's
    /// edge can be worked out from just outside the picture, and would then show the piece's other side as a thin line.
    fn piece() -> Image {
        let mut piece = image(PART as u32, vec![0; PART * PART * 4]);
        if let ImageSampler::Descriptor(sampler) = &mut piece.sampler {
            sampler.address_mode_u = ImageAddressMode::ClampToEdge;
        }
        piece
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
            let picture = images.add(piece());
            let material = StandardMaterial { base_color_texture: Some(picture.clone()), alpha_mode: AlphaMode::Mask(0.5), unlit: true, fog_enabled: false, ..default() };
            let mesh = Mesh3d(meshes.add(face(x as f32, y as f32, size, size, 1.0)));
            let look = MeshMaterial3d(materials.add(material));
            hung.push(commands.spawn((Sheet, Part(index, picture), mesh, look, Transform::default(), Visibility::Hidden)).id());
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
            hung.push(commands.spawn((Side, mesh, MeshMaterial3d(colour.clone()), Transform::default())).id());
        }
        commands.entity(*eye).add_children(&hung);
    }

    fn send(canvas: Res<Canvas>, game: Res<Game>, mut parts: Query<(&Part, &mut Visibility)>, mut images: ResMut<Assets<Image>>, mut sent: Local<Vec<u8>>) {
        if sent.is_empty() {
            sent.resize(WIDTH * HEIGHT, CLEAR);
        }
        if canvas.dots == *sent {
            return;
        }
        let palette = &game.data.vswap.options.palette;
        for (Part(index, picture), mut visible) in &mut parts {
            let (left, top) = (index % (WIDTH / PART) * PART, index / (WIDTH / PART) * PART);
            let rows = || (top..(top + PART).min(HEIGHT)).map(|y| y * WIDTH + left..y * WIDTH + left + PART);
            if rows().all(|row| canvas.dots[row.clone()] == sent[row]) {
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
        sent.copy_from_slice(&canvas.dots);
    }

    fn weapon(
        game: Res<Game>,
        stage: Res<State<crate::game::Stage>>,
        mut looks: ResMut<Looks>,
        weapon: Single<(&mut Visibility, &mut MeshMaterial3d<StandardMaterial>, &mut Transform), With<Weapon>>,
        (mut images, mut materials): (ResMut<Assets<Image>>, ResMut<Assets<StandardMaterial>>),
    ) {
        let (mut visible, mut material, mut place) = weapon.into_inner();
        // In a headset the weapon is in the hand.
        let page = game.weapon_page().filter(|_| *stage.get() == crate::game::Stage::Playing && !game.in_headset());
        visible.set_if_neq(if page.is_some() { Visibility::Inherited } else { Visibility::Hidden });
        if let Some(page) = page {
            // Smaller around the middle of the view, which keeps it standing on the lower edge of a smaller view.
            let scale = game.profile.width as f32 / WIDTH as f32;
            place.set_if_neq(Transform::from_scale(Vec3::new(scale, scale, 1.0)));
            let look = looks.page(page, &game, &mut images, &mut materials);
            if material.0 != look {
                material.0 = look;
            }
        }
    }

    fn pain(
        game: Res<Game>,
        stage: Res<State<crate::game::Stage>>,
        overlay: Single<(&mut Visibility, &MeshMaterial3d<StandardMaterial>), With<Pain>>,
        mut materials: ResMut<Assets<StandardMaterial>>,
    ) {
        let (mut visible, handle) = overlay.into_inner();
        let colour = flash(&game).filter(|_| stage.get().scene() && !game.in_headset());
        visible.set_if_neq(if colour.is_some() { Visibility::Inherited } else { Visibility::Hidden });
        if let Some(next) = colour
            && materials.get(&handle.0).is_some_and(|material| material.base_color != next)
        {
            materials.get_mut(&handle.0).expect("flash material").base_color = next;
        }
    }

    /// What the screen is coloured with just after pain or a find.
    pub fn flash(game: &Game) -> Option<Color> {
        let amount = (game.pain.max(game.bonus_flash) * 5.0) as u8;
        let [r, g, b] = if game.pain > 0.0 { [0.8, 0.0, 0.0] } else { [1.0, 0.82, 0.12] };
        (amount > 0).then(|| Color::srgba(r, g, b, f32::from(amount) * 0.07))
    }

    fn sides(game: Res<Game>, mut sides: Query<&mut Visibility, With<Side>>) {
        let shown = if game.in_headset() { Visibility::Hidden } else { Visibility::Inherited };
        for mut side in &mut sides {
            side.set_if_neq(shown);
        }
    }

    #[cfg(test)]
    mod tests {
        use bevy::camera::CameraProjection;
        use bevy::mesh::VertexAttributeValues;

        use super::*;
        use crate::view::Lens;

        #[test]
        fn the_canvas_fills_an_old_screen() {
            let mut lens = Lens::default();
            lens.update(1280.0, 960.0);
            for depth in [1.0, 1.1] {
                let mesh = face(0.0, 0.0, WIDTH as f32, HEIGHT as f32, depth);
                let Some(VertexAttributeValues::Float32x3(corners)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { panic!("no corners") };
                // Lower left, lower right, upper right, upper left.
                for (corner, on_screen) in corners.iter().zip([[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]]) {
                    let at = lens.get_clip_from_view().project_point3(Vec3::from(*corner));
                    assert!(at.truncate().abs_diff_eq(Vec2::from(on_screen), 1e-4), "{at}");
                }
            }
        }

        #[test]
        fn a_piece_of_the_canvas_does_not_show_its_other_side_at_an_edge() {
            let ImageSampler::Descriptor(sampler) = piece().sampler else { panic!("no sampler") };
            assert!(matches!(sampler.address_mode_u, ImageAddressMode::ClampToEdge));
            assert!(matches!(sampler.address_mode_v, ImageAddressMode::ClampToEdge));
        }
    }
}
