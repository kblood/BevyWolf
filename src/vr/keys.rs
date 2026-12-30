//! The menus and the pages between the floors are written for keys, so there the controllers press keys: a stick is the arrows,
//! a trigger or a lower button (A, X) is Enter, and an upper button (B, Y) or the menu button is Escape. In play the game reads
//! the controllers itself, and only the menu button is a key.

use bevy::prelude::*;

use super::{Hand, VrPose};
use crate::game::Stage;

/// A stick presses an arrow when pushed past this, and keeps it down until it is back within the other.
const PUSHED: f32 = 0.6;
const LET_GO: f32 = 0.35;

/// What the controllers can ask for: the four ways, accept, back and the menu.
const KEYS: [KeyCode; 7] = [
    KeyCode::ArrowUp, KeyCode::ArrowDown, KeyCode::ArrowLeft, KeyCode::ArrowRight, KeyCode::Enter, KeyCode::Escape, KeyCode::Escape,
];
const MENU: usize = 6;

/// What is down on the controllers, and which of those this has put down on the keyboard.
#[derive(Default)]
pub(super) struct Held {
    down: [bool; 7],
    pressed: [bool; 7],
}

/// Up, down, left and right for a stick (`[right, forward]`), given which of them were down. Only the way that it is pushed
/// furthest counts, so that a slanting thumb does not move two ways.
fn arrows([right, forward]: [f32; 2], down: &[bool]) -> [bool; 4] {
    let upright = forward.abs() >= right.abs();
    let way = [forward, -forward, -right, right];
    std::array::from_fn(|i| way[i] > if down[i] { LET_GO } else { PUSHED } && upright == (i < 2))
}

pub(super) fn press(pose: Res<VrPose>, stage: Res<State<Stage>>, mut keys: ResMut<ButtonInput<KeyCode>>, mut held: Local<Held>) {
    let any = |button: fn(&Hand) -> bool| pose.hands.iter().any(button);
    let push = |stick: [f32; 2]| stick[0].hypot(stick[1]);
    let [left, right] = pose.hands.map(|hand| hand.stick);
    let [up, down, west, east] = arrows(if push(left) > push(right) { left } else { right }, &held.down);
    let now = [up, down, west, east, any(|hand| hand.trigger || hand.lower), any(|hand| hand.upper), any(|hand| hand.menu)];
    let scene = stage.get().scene();
    for (button, key) in KEYS.into_iter().enumerate() {
        // Only what newly goes down is a key: a trigger still held from the fight does not skip the page that follows.
        let new = !std::mem::replace(&mut held.down[button], now[button]) && now[button];
        let taken = !scene || button == MENU;
        if new && taken && !keys.pressed(key) {
            keys.press(key);
            held.pressed[button] = true;
        } else if held.pressed[button] && !(now[button] && taken) {
            // Only what was pressed here: the keyboard keeps its own.
            keys.release(key);
            held.pressed[button] = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stick_is_one_arrow_at_a_time() {
        let none = [false; 4];
        assert_eq!(arrows([0.0, 0.0], &none), none);
        assert_eq!(arrows([0.0, 0.7], &none), [true, false, false, false]);
        assert_eq!(arrows([0.0, -1.0], &none), [false, true, false, false]);
        assert_eq!(arrows([-0.8, 0.7], &none), [false, false, true, false]);
        assert_eq!(arrows([0.9, -0.7], &none), [false, false, false, true]);
        // Held down until well back.
        assert_eq!(arrows([0.0, 0.5], &none), none);
        assert_eq!(arrows([0.0, 0.5], &[true, false, false, false]), [true, false, false, false]);
        assert_eq!(arrows([0.0, 0.3], &[true, false, false, false]), none);
    }
}
