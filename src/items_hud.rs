//! Item pickups and the text HUD bar.
//!
//! - On `OnEnter(Playing)` a pickup entity is spawned for every item code in `Level.objects`.
//! - Each frame, the player collects a pickup when within half a tile. Collection sends a
//!   `PickupItem` event (an observer event in Bevy 0.20, so it is raised with `Commands::trigger`);
//!   the observer applies the effect to `PlayerState`.
//! - A bottom-of-screen UI bar shows floor, score, lives, health, ammo, keys and a face slot.
//!
//! Item codes and values follow Wolf 3-D's usual pickup rules; the code table below is
//! unverified against the format docs and should be checked by the lead.
use bevy::prelude::*;
use bevy::text::FontSize;

use crate::shared::{AppState, Level, PickupItem, PlayerState, TILE};

/// Plugin entry point. `ItemsHudPlugin` is kept as an alias so `main.rs` compiles either way.
pub struct ItemsHud;

pub type ItemsHudPlugin = ItemsHud;

impl Plugin for ItemsHud {
    fn build(&self, app: &mut App) {
        app.add_observer(apply_pickup)
            .add_systems(
                OnEnter(AppState::Playing),
                (spawn_pickups, spawn_hud),
            )
            .add_systems(
                Update,
                (collect_pickups, update_hud).run_if(in_state(AppState::Playing)),
            );
    }
}

// ---------------------------------------------------------------------------
// Item table
// ---------------------------------------------------------------------------

/// Key bits stored in `PlayerState::keys`.
const KEY_GOLD: u8 = 1;
const KEY_SILVER: u8 = 2;

const HEALTH_MAX: i32 = 100;
const AMMO_MAX: i32 = 99;

/// Pickup distance: about half a tile from the item centre.
const PICKUP_RADIUS: f32 = 0.5 * TILE;

/// Wolf object codes for pickups (unverified; see module doc).
fn is_item_code(code: u16) -> bool {
    matches!(code, 43..=55)
}

/// Applies a pickup to `p`. Returns `true` if the item is taken (and so is removed from the map).
/// Items that would have no effect (health or ammo already full) are left in place, as in Wolf.
fn apply_item(p: &mut PlayerState, code: u16) -> bool {
    match code {
        // Gold / silver key.
        43 => {
            p.keys |= KEY_GOLD;
            true
        }
        44 => {
            p.keys |= KEY_SILVER;
            true
        }
        // Food: +10 health, only when below max.
        45 => heal(p, 10),
        // First aid: +25 health, only when below max.
        46 => heal(p, 25),
        // Ammo clip: +8 ammo, only when below max.
        47 => add_ammo(p, 8),
        // Machine gun / chaingun: 6 ammo each (weapon switching is not modelled here).
        48 | 49 => {
            p.ammo = (p.ammo + 6).min(AMMO_MAX);
            true
        }
        // Treasure: cross 100, chalice 500, chest 1000, crown 5000.
        50 => add_score(p, 100),
        51 => add_score(p, 500),
        52 => add_score(p, 1000),
        53 => add_score(p, 5000),
        // Extra life: +1 life and full health.
        54 => {
            p.lives += 1;
            p.health = HEALTH_MAX;
            true
        }
        _ => false,
    }
}

fn heal(p: &mut PlayerState, amount: i32) -> bool {
    if p.health >= HEALTH_MAX {
        return false;
    }
    p.health = (p.health + amount).min(HEALTH_MAX);
    true
}

fn add_ammo(p: &mut PlayerState, amount: i32) -> bool {
    if p.ammo >= AMMO_MAX {
        return false;
    }
    p.ammo = (p.ammo + amount).min(AMMO_MAX);
    true
}

fn add_score(p: &mut PlayerState, amount: u32) -> bool {
    p.score = p.score.saturating_add(amount);
    true
}

// ---------------------------------------------------------------------------
// Pickups in the world
// ---------------------------------------------------------------------------

/// A pickup lying on the floor. `code` is the Wolf object code.
#[derive(Component, Clone, Copy, Debug)]
pub struct Pickup {
    pub code: u16,
}

/// World position of a tile centre. Assumes the Wolf tile (x, y) maps to world (x, _, y) with
/// tile centres at +0.5. The world_mesh module must use the same convention.
fn tile_centre(x: usize, y: usize) -> Vec3 {
    Vec3::new((x as f32 + 0.5) * TILE, 0.25, (y as f32 + 0.5) * TILE)
}

fn spawn_pickups(mut commands: Commands, level: Res<Level>) {
    if level.width == 0 {
        return;
    }
    for (idx, &code) in level.objects.iter().enumerate() {
        if !is_item_code(code) {
            continue;
        }
        let x = idx % level.width;
        let y = idx / level.width;
        commands.spawn((
            Pickup { code },
            Transform::from_translation(tile_centre(x, y)),
            DespawnOnExit(AppState::Playing),
        ));
    }
}

/// Collects pickups near the player. The player's state is simulated on a copy so that several
/// pickups reached in the same frame are checked against each other's effects.
fn collect_pickups(
    mut commands: Commands,
    player: Query<(&Transform, &PlayerState), With<PlayerState>>,
    pickups: Query<(Entity, &Transform, &Pickup)>,
) {
    let Ok((player_tf, player_state)) = player.single() else {
        return;
    };
    let player_pos = player_tf.translation;
    let mut sim = player_state.clone();

    for (entity, tf, pickup) in &pickups {
        let dx = tf.translation.x - player_pos.x;
        let dz = tf.translation.z - player_pos.z;
        if dx * dx + dz * dz > PICKUP_RADIUS * PICKUP_RADIUS {
            continue;
        }
        if apply_item(&mut sim, pickup.code) {
            commands.trigger(PickupItem { code: pickup.code });
            commands.entity(entity).despawn();
        }
    }
}

/// Applies a `PickupItem` to the player.
fn apply_pickup(event: On<PickupItem>, mut players: Query<&mut PlayerState>) {
    let code = event.event().code;
    for mut p in &mut players {
        apply_item(&mut p, code);
    }
}

// ---------------------------------------------------------------------------
// HUD
// ---------------------------------------------------------------------------

#[derive(Component)]
struct HudRoot;

#[derive(Component, Clone, Copy)]
enum HudField {
    Floor,
    Score,
    Lives,
    Health,
    Ammo,
    Keys,
    Face,
}

const HUD_FIELDS: [HudField; 7] = [
    HudField::Floor,
    HudField::Score,
    HudField::Lives,
    HudField::Health,
    HudField::Ammo,
    HudField::Keys,
    HudField::Face,
];

fn spawn_hud(mut commands: Commands) {
    commands
        .spawn((
            HudRoot,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                bottom: Val::Px(0.0),
                width: Val::Percent(100.0),
                height: Val::Px(56.0),
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::srgb(0.12, 0.07, 0.03)),
            DespawnOnExit(AppState::Playing),
        ))
        .with_children(|bar| {
            for field in HUD_FIELDS {
                match field {
                    HudField::Face => {
                        // Face slot: a box with a text label.
                        bar.spawn((
                            Node {
                                width: Val::Px(48.0),
                                height: Val::Px(48.0),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                ..default()
                            },
                            BackgroundColor(Color::srgb(0.35, 0.25, 0.15)),
                        ))
                        .with_children(|face| {
                            face.spawn((
                                Text(String::new()),
                                TextFont {
                                    font_size: FontSize::Px(18.0),
                                    ..default()
                                },
                                TextColor(Color::WHITE),
                                field,
                            ));
                        });
                    }
                    _ => {
                        bar.spawn((
                            Text(String::new()),
                            TextFont {
                                font_size: FontSize::Px(22.0),
                                ..default()
                            },
                            TextColor(Color::srgb(0.95, 0.85, 0.4)),
                            field,
                        ));
                    }
                }
            }
        });
}

fn update_hud(
    player: Query<&PlayerState>,
    mut texts: Query<(&HudField, &mut Text)>,
) {
    let Ok(p) = player.single() else {
        return;
    };
    for (field, mut text) in &mut texts {
        let s = match field {
            HudField::Floor => format!("FLOOR {}", p.floor),
            HudField::Score => format!("SCORE {}", p.score),
            HudField::Lives => format!("LIVES {}", p.lives),
            HudField::Health => format!("HEALTH {}%", p.health),
            HudField::Ammo => format!("AMMO {}", p.ammo),
            HudField::Keys => format!(
                "KEYS {}{}",
                if p.keys & KEY_GOLD != 0 { 'G' } else { '-' },
                if p.keys & KEY_SILVER != 0 { 'S' } else { '-' },
            ),
            HudField::Face => face_label(p.health).to_string(),
        };
        // Only write when the text differs, so Bevy does not re-layout every frame.
        if text.0 != s {
            text.0 = s;
        }
    }
}

/// Placeholder face: health bands until the sprite face is drawn.
fn face_label(health: i32) -> &'static str {
    match health {
        h if h > 66 => ":)",
        h if h > 33 => ":|",
        h if h > 0 => ":(",
        _ => "X_X",
    }
}
