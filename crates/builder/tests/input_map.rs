//! The engine writes the new events of an input map and loads what is in the
//! settings afterwards. It takes Godot and the development library. What the
//! engine loaded is asked by a node of a generated game.

#[path = "engine/launch.rs"]
mod launch;
#[path = "../../compiler/tests/cases/support.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod support;

use builder::{
    Binding, InputAction, InputEvent, Modifiers, Profile, Store, Writer, input_actions, install,
    key_code, with_input,
};
use compiler::{Input, SourceFile, compile};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use support::{Fixture, Made, Outcome};

/// Writes each action the project declares, its dead zone and its events.
const INSPECTOR: &str = r#"//! Says what the engine loaded of the input map.
use godot::classes::file_access::ModeFlags;
use godot::classes::{FileAccess, INode, InputMap, Node};
use godot::global::var_to_str;
use godot::prelude::*;

#[derive(GodotClass)]
#[class(init, base=Node)]
struct InputInspector {
    base: Base<Node>,
}

#[godot_api]
impl INode for InputInspector {
    fn ready(&mut self) {
        let mut map = InputMap::singleton();
        let mut said = String::new();
        for name in map.get_actions().iter_shared() {
            // The engine's own.
            if name.to_string().starts_with("ui_") {
                continue;
            }
            said.push_str(&name.to_string());
            said.push('\u{1f}');
            said.push_str(&map.action_get_deadzone(&name).to_string());
            for event in map.action_get_events(&name).iter_shared() {
                said.push('\u{1f}');
                said.push_str(&var_to_str(&event.to_variant()).to_string());
            }
            said.push('\u{1e}');
        }
        let file = FileAccess::open("res://loaded.txt", ModeFlags::WRITE);
        let written = file.is_some_and(|mut file| {
            let written = file.store_string(&said);
            file.close();
            written
        });
        self.base().get_tree().quit_ex().exit_code(i32::from(!written)).done();
    }
}
"#;

/// What the engine loads for each action of `settings`, the text of a
/// `project.godot`: its name, its dead zone and its events.
fn loaded(settings: &str) -> Made<Vec<(String, String, Vec<String>)>> {
    let mut fixture = Fixture::new(0x1a9)?;
    fixture.class("Hero")?;
    let mut made = compile(&Input::capture(&fixture.authoring, |_| None)?)?;
    made.files.push(SourceFile {
        path: String::from("src/inspector.rs"),
        text: String::from(INSPECTOR),
    });
    let lib = made.files.iter_mut().find(|file| file.path == "src/lib.rs");
    let lib = lib.ok_or("no lib.rs")?;
    lib.text = lib
        .text
        .replace("mod functions;\n", "mod functions;\nmod inspector;\n");

    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let store = Store::open(&repository.join("target/game-store-debug"))?;
    let built = store.build(&made, Profile::Debug, &AtomicBool::new(false))?;
    let project = repository.join("target/game-project-input-map");
    launch::clear(&project)?;
    install(&built.generation, &project)?;
    std::fs::write(project.join("project.godot"), settings)?;
    let scene = "[gd_scene format=3]\n\n[node name=\"Run\" type=\"InputInspector\"]\n";
    std::fs::write(project.join("run.tscn"), scene)?;
    let done = Command::new(launch::godot()?)
        .args(["--headless", "--quit-after", "100", "--path"])
        .arg(&project)
        .arg("res://run.tscn")
        .output()?;
    let said = [done.stdout, done.stderr].concat();
    let said = String::from_utf8_lossy(&said);
    if !done.status.success() || said.contains("ERROR:") {
        return Err(["the engine failed\n", &said].concat().into());
    }
    let answer = std::fs::read_to_string(project.join("loaded.txt"))?;
    Ok(answer
        .split_terminator('\u{1e}')
        .map(|record| {
            let mut fields = record.split('\u{1f}').map(|held| String::from(held.trim()));
            let name = fields.next().into_iter().collect();
            let deadzone = fields.next().into_iter().collect();
            (name, deadzone, fields.collect())
        })
        .collect())
}

const HELD: &str = "config_version=5\n\n[application]\n\nconfig/name=\"Game\"\n\n[input]\n\n\"old jump\"={\n\"deadzone\": 0.5,\n\"events\": [Object(InputEventKey,\"resource_local_to_scene\":false,\"resource_name\":\"\",\"device\":-1,\"window_id\":0,\"alt_pressed\":false,\"shift_pressed\":false,\"ctrl_pressed\":false,\"meta_pressed\":false,\"pressed\":false,\"keycode\":32,\"physical_keycode\":0,\"key_label\":0,\"unicode\":32,\"location\":0,\"echo\":false,\"script\":null)\n]\n}\ngone={\n\"deadzone\": 0.2,\n\"events\": []\n}\n\n[rendering]\n\nrenderer/rendering_method=\"mobile\"\n";

fn events() -> Option<[InputEvent; 4]> {
    let modifiers = Modifiers {
        ctrl: true,
        shift: true,
        ..Modifiers::default()
    };
    Some([
        InputEvent::Key {
            code: key_code("A")?,
            physical: true,
            modifiers,
        },
        InputEvent::Mouse {
            button: 2,
            modifiers: Modifiers::default(),
        },
        InputEvent::JoyButton { button: 0 },
        InputEvent::JoyAxis {
            axis: 0,
            positive: false,
        },
    ])
}

#[test]
fn the_engine_loads_the_map_as_it_was_written() -> Outcome {
    let engine = std::env::var_os("GDRUST_GODOT_BIN").ok_or("GDRUST_GODOT_BIN is not set")?;
    let engine = PathBuf::from(engine);
    let scratch = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("input-map");
    let cancel = AtomicBool::new(false);
    let writer = Writer {
        engine: Some(&engine),
        scratch: &scratch,
        cancel: &cancel,
    };
    let wanted = events().ok_or("no such key")?;
    let mut actions = input_actions(HELD)?;
    actions.retain(|action| action.name != "gone");
    let mut fire = InputAction::new("fire");
    fire.deadzone = 0.3;
    fire.events = wanted.map(Binding::New).to_vec();
    actions.push(fire);
    let made = with_input(HELD, &actions, &writer)?;

    // What was not changed stays byte by byte.
    let (before, _) = HELD.split_once("gone={").ok_or("no action")?;
    assert!(made.starts_with(before), "{made}");
    assert!(made.ends_with("\n[rendering]\n\nrenderer/rendering_method=\"mobile\"\n"));
    assert!(!made.contains("gone={"));

    let read = input_actions(&made)?;
    let fire = read.iter().find(|action| action.name == "fire");
    let fire = fire.ok_or("the new action is not there")?;
    let said: Vec<_> = fire.events.iter().map(Binding::event).collect();
    assert_eq!(said, wanted.map(Some));

    let names: Vec<_> = read.iter().map(|action| action.name.as_str()).collect();
    assert_eq!(names, ["old jump", "fire"]);
    let loaded = loaded(&made)?;
    // The engine keeps its map by name, in no order of the file.
    assert_eq!(loaded.len(), read.len(), "{loaded:?}");
    for action in &read {
        let engine = loaded.iter().find(|held| held.0 == action.name);
        let (_, deadzone, events) = engine.ok_or("the engine did not load an action")?;
        let written: Vec<_> = action
            .events
            .iter()
            .filter_map(|binding| match binding {
                Binding::Held { text, .. } => Some(text.clone()),
                Binding::New(_) => None,
            })
            .collect();
        assert_eq!(*events, written);
        assert_eq!(*deadzone, action.deadzone.to_string());
    }
    Ok(())
}
