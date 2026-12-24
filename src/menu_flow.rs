//! Menu, death and level-complete flow.
//!
//! - Menu: title + "press Enter"; Enter starts a game (Playing).
//! - Dead: short message; after a delay, lives > 0 means respawn in Playing
//!   with health reset and lives - 1, otherwise back to Menu.
//! - LevelFinished (observer event): stores `NextLevel`, shows a level-complete
//!   message, then goes to `Loading` so the loader can load `NextLevel` and
//!   switch to Playing.
use std::time::Duration;

use bevy::prelude::*;

use crate::shared::{AppState, LevelFinished, PlayerState};

/// Seconds the death and level-complete messages stay on screen.
const MESSAGE_SECS: f32 = 2.5;

/// Index of the level to load next. Inserted when `LevelFinished` arrives.
/// The loader reads it with `Option<Res<NextLevel>>` when entering `Loading`.
#[derive(Resource, Clone, Copy, Debug)]
pub struct NextLevel(pub usize);

/// One-shot delay used by the Dead and LevelDone states.
#[derive(Resource)]
struct FlowTimer(Timer);

pub struct MenuFlow;

impl Plugin for MenuFlow {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::Menu), spawn_menu)
            .add_systems(Update, menu_input.run_if(in_state(AppState::Menu)))
            .add_systems(OnEnter(AppState::Dead), spawn_dead)
            .add_systems(Update, dead_timeout.run_if(in_state(AppState::Dead)))
            .add_systems(OnEnter(AppState::LevelDone), spawn_level_done)
            .add_systems(Update, level_done_timeout.run_if(in_state(AppState::LevelDone)))
            .add_observer(on_level_finished);
    }
}

/// Full-screen centred column with the given lines, removed on leaving `state`.
fn spawn_screen(commands: &mut Commands, state: AppState, lines: &[(&str, f32)]) {
    commands
        .spawn((
            Node {
                width: percent(100.0),
                height: percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                row_gap: px(16.0),
                ..default()
            },
            BackgroundColor(Color::srgb(0.0, 0.0, 0.0)),
            DespawnOnExit(state),
        ))
        .with_children(|parent| {
            for (text, size) in lines {
                parent.spawn((
                    Text::new(*text),
                    TextFont { font_size: (*size).into(), ..default() },
                    TextColor(Color::WHITE),
                ));
            }
        });
}

fn spawn_menu(mut commands: Commands) {
    spawn_screen(
        &mut commands,
        AppState::Menu,
        &[("WOLFENSTEIN 3-D", 72.0), ("Press Enter to start", 32.0)],
    );
}

/// Enter starts a new game. Existing player state is reset to defaults
/// (3 lives, full health). If no player entity exists yet, the player module
/// is expected to spawn one with `PlayerState::default()`.
fn menu_input(
    keys: Res<ButtonInput<KeyCode>>,
    mut players: Query<&mut PlayerState>,
    mut next: ResMut<NextState<AppState>>,
) {
    if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::NumpadEnter) {
        for mut player in &mut players {
            *player = PlayerState::default();
        }
        next.set(AppState::Playing);
    }
}

fn spawn_dead(mut commands: Commands) {
    commands.insert_resource(FlowTimer(Timer::from_seconds(MESSAGE_SECS, TimerMode::Once)));
    spawn_screen(&mut commands, AppState::Dead, &[("You are dead", 64.0)]);
}

fn dead_timeout(
    time: Res<Time>,
    mut timer: ResMut<FlowTimer>,
    mut players: Query<&mut PlayerState>,
    mut next: ResMut<NextState<AppState>>,
) {
    timer.0.tick(time.delta());
    if !timer.0.is_finished() {
        return;
    }
    // The player entity is assumed to still exist while Dead.
    let Ok(mut player) = players.single_mut() else {
        next.set(AppState::Menu);
        return;
    };
    if player.lives > 0 {
        player.lives -= 1;
        player.health = PlayerState::default().health;
        next.set(AppState::Playing);
    } else {
        next.set(AppState::Menu);
    }
}

/// Observer for `LevelFinished`: remember the next level and show the
/// level-complete state. The actual level switch happens after the delay.
fn on_level_finished(
    event: On<LevelFinished>,
    mut commands: Commands,
    mut next: ResMut<NextState<AppState>>,
) {
    commands.insert_resource(NextLevel(event.event().next));
    next.set(AppState::LevelDone);
}

fn spawn_level_done(mut commands: Commands) {
    commands.insert_resource(FlowTimer(Timer::new(
        Duration::from_secs_f32(MESSAGE_SECS),
        TimerMode::Once,
    )));
    spawn_screen(&mut commands, AppState::LevelDone, &[("Level complete", 64.0)]);
}

fn level_done_timeout(
    time: Res<Time>,
    mut timer: ResMut<FlowTimer>,
    mut next: ResMut<NextState<AppState>>,
) {
    timer.0.tick(time.delta());
    if timer.0.is_finished() {
        // The loader handles Loading: it reads NextLevel, loads that level
        // and sets AppState::Playing.
        next.set(AppState::Loading);
    }
}
