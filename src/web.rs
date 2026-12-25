//! What is different in a browser: the page `web/index.html` hands over the files, and the browser has its own mind about the mouse.
use bevy::prelude::*;
use js_sys::{Array, Object, Reflect, Uint8Array};
use wasm_bindgen::JsCast;
use wolf_core::data::Files;

use crate::game::{Course, Game, Stage};
use crate::script::Script;

/// `window.bevywolf`: `files`, names and their bytes, and `words`, the command line.
fn given(what: &str) -> Option<wasm_bindgen::JsValue> {
    let all = Reflect::get(&js_sys::global(), &"bevywolf".into()).ok()?;
    Reflect::get(&all, &what.into()).ok().filter(|value| value.is_object())
}

pub fn words() -> impl Iterator<Item = String> {
    let words = given("words").map(|words| Array::from(&words)).unwrap_or_default();
    words.iter().filter_map(|word| word.as_string()).collect::<Vec<_>>().into_iter()
}

pub fn files() -> Files {
    let mut files = Files::default();
    if let Some(given) = given("files") {
        for entry in Object::entries(given.unchecked_ref()).iter() {
            let entry = Array::from(&entry);
            if let Some(name) = entry.get(0).as_string() {
                files.insert(&name, Uint8Array::new(&entry.get(1)).to_vec());
            }
        }
    }
    files
}

pub fn plugin(app: &mut App) {
    app.add_systems(OnEnter(Stage::Playing), allow_pointer_lock)
        .add_systems(OnExit(Stage::Playing), release_pointer_lock)
        .add_systems(Update, mouse.after(Course))
        .add_systems(Last, leave);
}

fn allow_pointer_lock(script: Option<Res<Script>>) {
    if script.is_none()
        && let Some(canvas) = web_sys::window().and_then(|window| window.document()).and_then(|document| document.get_element_by_id("game"))
    {
        let _ = canvas.set_attribute("data-pointer-lock", "");
    }
}

fn release_pointer_lock() {
    if let Some(document) = web_sys::window().and_then(|window| window.document())
        && let Some(canvas) = document.get_element_by_id("game")
    {
        let _ = canvas.remove_attribute("data-pointer-lock");
        if document.pointer_lock_element().as_ref() == Some(&canvas) {
            document.exit_pointer_lock();
        }
    }
}

/// Escape takes the mouse out of the page without a word to the game, and so does another window: the game stops at its menu then.
fn mouse(
    stage: Res<State<Stage>>,
    script: Option<Res<Script>>,
    mut game: ResMut<Game>,
    mut next: ResMut<NextState<Stage>>,
    mut held: Local<bool>,
) {
    let Some(document) = web_sys::window().and_then(|window| window.document()) else { return };
    let holds = document.pointer_lock_element().is_some();
    if script.is_none() && *stage.get() == Stage::Playing && *held && !holds {
        game.line = crate::frontend::RESUME;
        next.set(Stage::Menu);
    }
    *held = holds;
}

/// Quit leads back to the page as it was. After a script the title says how it went.
fn leave(mut exits: MessageReader<AppExit>, script: Option<Res<Script>>) {
    let (Some(exit), Some(window)) = (exits.read().next(), web_sys::window()) else { return };
    if script.is_none() {
        let _ = window.location().reload();
    } else if let Some(document) = window.document() {
        document.set_title(if exit.is_success() { "script: done" } else { "script: failed" });
    }
}
