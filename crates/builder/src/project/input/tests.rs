use super::engine::cleared;
use super::{
    Binding, DEADZONE, InputAction, InputEvent, Modifiers, Writer, input_actions, key_code,
    key_name, with_input,
};
use crate::paths;
use crate::project::settings::actions_from;
use crate::project::text::Text;
use std::fs::{self, OpenOptions};
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::atomic::AtomicBool;

const HELD: &str = "config_version=5\n\n[application]\n\nconfig/name=\"Game\"\n\n[input]\n\nui_accept={\n\"deadzone\": 0.5,\n\"events\": [Object(InputEventKey,\"resource_local_to_scene\":false,\"resource_name\":\"\",\"device\":-1,\"window_id\":0,\"alt_pressed\":false,\"shift_pressed\":false,\"ctrl_pressed\":true,\"meta_pressed\":false,\"pressed\":false,\"keycode\":0,\"physical_keycode\":83,\"key_label\":0,\"unicode\":115,\"location\":0,\"echo\":false,\"script\":null)\n, Object(InputEventJoypadMotion,\"device\":-1,\"axis\":1,\"axis_value\":-1.0,\"script\":null)\n]\n}\nmove={\n\"deadzone\": 0.2,\n\"events\": [Object(InputEventScreenTouch,\"index\":0,\"note\":\"a, ] }\")\n]\n}\nodd=3\n\n[rendering]\n\nrenderer/rendering_method=\"mobile\"\n";

fn offline(cancel: &AtomicBool) -> Writer<'_> {
    Writer {
        engine: None,
        scratch: Path::new("unused"),
        cancel,
    }
}

fn written(actions: &[InputAction]) -> io::Result<String> {
    with_input(HELD, actions, &offline(&AtomicBool::new(false)))
}

#[test]
fn an_answer_of_the_engine_stands_when_its_temporary_project_stays() -> io::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    fs::create_dir_all(&root)?;
    let scratch = paths::sibling(&root.join("builder-unit-input-held"))?;
    fs::create_dir(&scratch)?;
    let library = scratch.join("library.dll");
    fs::write(&library, "library")?;
    // As a scanner holds the copied library: it may be read, not removed.
    let holder = OpenOptions::new().read(true).share_mode(1).open(&library)?;
    let answer = cleared(&scratch, Ok(["event"]))?;
    assert_eq!(answer, ["event"]);
    assert!(library.is_file(), "it was removed all the same");
    drop(holder);
    cleared(&scratch, Ok(()))?;
    assert!(!scratch.exists());
    Ok(())
}

#[test]
fn actions_and_their_events_are_read() -> io::Result<()> {
    let held = input_actions(HELD)?;
    let names: Vec<_> = held.iter().map(|action| action.name.as_str()).collect();
    assert_eq!(names, ["ui_accept", "move", "odd"]);
    let labels: Vec<_> = held
        .iter()
        .flat_map(|action| action.events.iter().map(Binding::label))
        .collect();
    assert_eq!(
        labels,
        ["Ctrl+S (physical)", "Gamepad LeftY -", "Other event"]
    );
    let editable: Vec<_> = held.iter().map(InputAction::editable).collect();
    assert_eq!(editable, [true, true, false]);
    Ok(())
}

#[test]
fn only_what_changed_is_rewritten() -> io::Result<()> {
    let mut actions = input_actions(HELD)?;
    assert_eq!(written(&actions)?, HELD);
    if let Some(action) = actions.first_mut() {
        action.deadzone = 1.0;
        action.events.truncate(1);
    }
    let made = written(&actions)?;
    let expected = HELD.replacen("0.5", "1.0", 1).replacen(
        "\n, Object(InputEventJoypadMotion,\"device\":-1,\"axis\":1,\"axis_value\":-1.0,\"script\":null)",
        "",
        1,
    );
    assert_eq!(made, expected);
    actions.remove(1);
    actions.push(InputAction::new("open door"));
    let made = written(&actions)?;
    assert!(!made.contains("move={"));
    assert!(made.contains("odd=3\n\"open door\"={\n\"deadzone\": 0.2,\n\"events\": []\n}\n"));
    Ok(())
}

#[test]
fn what_cannot_be_written_is_refused() -> io::Result<()> {
    let held = input_actions(HELD)?;
    let refused = |actions: Vec<InputAction>| {
        written(&actions).is_err_and(|error| error.kind() == io::ErrorKind::InvalidInput)
    };
    let with = |action: InputAction| {
        let mut actions = held.clone();
        actions.push(action);
        actions
    };
    for name in ["", " a", "a/b", "a=b", "a\"b", "ui_accept"] {
        assert!(refused(with(InputAction::new(name))), "{name}");
    }
    let mut wide = InputAction::new("wide");
    wide.deadzone = 1.5;
    assert!(refused(with(wide)));
    let mut unread = held.clone();
    if let Some(action) = unread.last_mut() {
        action.deadzone = DEADZONE / 2.0;
    }
    assert!(refused(unread));
    let mut bound = InputAction::new("jump");
    bound.events.push(Binding::New(InputEvent::Key {
        code: 32,
        physical: true,
        modifiers: Modifiers::default(),
    }));
    assert!(refused(with(bound)), "no engine is set");
    Ok(())
}

#[test]
fn every_key_name_is_read_back() {
    for code in (32..128).chain((1 << 22)..(1 << 22) + 200) {
        assert_eq!(key_code(&key_name(code)), Some(code));
    }
    assert_eq!(key_code("nothing"), None);
}

#[test]
fn every_reader_of_the_map_takes_every_input_section() -> io::Result<()> {
    // The engine joins two sections of one name; the last of two actions wins.
    let split = "[input]\n\na={}\nb={}\n\n[rendering]\n\n[input]\n\nc={}\na={}\n";
    let listed: Vec<String> = input_actions(split)?
        .into_iter()
        .map(|action| action.name)
        .collect();
    assert_eq!(listed, ["a", "b", "c"]);
    let text = Text::read(String::from(split)).map_err(|_| io::ErrorKind::InvalidData)?;
    assert_eq!(actions_from(&text), listed);
    Ok(())
}

#[test]
fn an_event_is_bound_to_an_action_once() -> io::Result<()> {
    let key = InputEvent::Key {
        code: 32,
        physical: true,
        modifiers: Modifiers::default(),
    };
    let mut twice = input_actions(HELD)?;
    let mut jump = InputAction::new("jump");
    jump.events = vec![Binding::New(key), Binding::New(key)];
    twice.push(jump);
    let told = written(&twice).map_err(|error| error.to_string());
    assert_eq!(
        told,
        Err(String::from(
            "Space (physical) is already bound to the action jump"
        ))
    );
    let mut once = InputAction::new("jump");
    assert_eq!(once.bind(key), Ok(()));
    assert_eq!(
        once.bind(key),
        Err(String::from("Space (physical) is already bound to it"))
    );
    assert_eq!(once.events, [Binding::New(key)]);
    Ok(())
}
