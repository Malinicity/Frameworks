//! The Input Map of Project Settings: what is saved of it and what is refused.

use super::{Outcome, SETTINGS, form, held, opened, say, send};
use crate::studio::Studio;
use crate::studio::files::{Action, FileCommand};
use crate::studio::project_settings::Msg;
use crate::studio::project_settings::input::Msg as Input;
use builder::{Binding, InputEvent, Modifiers, input_actions, key_code};
use iced::Event;

const MAP: &str = "\r\n[input]\r\n\r\nmove={\r\n\"deadzone\": 0.5,\r\n\"events\": [Object(InputEventJoypadMotion,\"device\":-1,\"axis\":0,\"axis_value\":1.0,\"script\":null)\r\n]\r\n}\r\nold={\r\n\"deadzone\": 0.2,\r\n\"events\": []\r\n}\r\n";

fn input(studio: &mut Studio, message: Input) {
    say(studio, Msg::Input(message));
}

fn settings() -> String {
    [SETTINGS, MAP].concat()
}

#[test]
fn the_actions_of_the_project_are_listed_and_cancel_writes_nothing() -> Outcome {
    let (mut studio, dir) = opened("listed", &settings())?;
    let rows = form(&studio)?.input().rows();
    let names: Vec<_> = rows.iter().map(|row| row.action().name.as_str()).collect();
    assert_eq!(names, ["move", "old"]);
    input(&mut studio, Input::Remove(1));
    drop(studio.update(crate::studio::Message::Escape));
    studio.deliver();
    assert_eq!(held(&dir)?, settings());
    Ok(())
}

#[test]
fn a_bound_action_is_saved_and_the_engine_writes_its_events() -> Outcome {
    let (mut studio, dir) = opened("bound", &settings())?;
    studio.build.store = Some(dir.join("store"));
    let jump = InputEvent::Key {
        code: key_code("Space").ok_or("no key")?,
        physical: true,
        modifiers: Modifiers::default(),
    };
    input(&mut studio, Input::Name(String::from("jump")));
    input(&mut studio, Input::Add);
    input(&mut studio, Input::Listen(2));
    assert_eq!(form(&studio)?.input().listening(), Some(2));
    drop(studio.view());
    input(&mut studio, Input::Bind(2, jump));
    input(
        &mut studio,
        Input::Bind(2, InputEvent::JoyButton { button: 0 }),
    );
    input(&mut studio, Input::Remove(1));
    send(&mut studio, Action::Submit);
    assert!(studio.files.dialog.is_none(), "{}", studio.status);

    let saved = held(&dir)?;
    let (before, _) = settings()
        .split_once("old={")
        .map(split)
        .ok_or("no action")?;
    assert!(saved.starts_with(&before), "{saved}");
    assert!(!saved.contains("old={"));
    let actions = input_actions(&saved)?;
    let jumps = actions.iter().find(|action| action.name == "jump");
    let jumps = jumps.ok_or("jump was not written")?;
    let events: Vec<_> = jumps.events.iter().map(Binding::event).collect();
    assert_eq!(
        events,
        [Some(jump), Some(InputEvent::JoyButton { button: 0 })]
    );

    send(&mut studio, Action::Command(FileCommand::ProjectSettings));
    assert_eq!(form(&studio)?.input().rows().len(), 2);
    Ok(())
}

fn split((before, after): (&str, &str)) -> (String, String) {
    (before.to_owned(), after.to_owned())
}

#[test]
fn a_bad_name_or_dead_zone_is_said_and_nothing_is_written() -> Outcome {
    let (mut studio, dir) = opened("refused", &settings())?;
    for name in ["", "move", "a/b"] {
        input(&mut studio, Input::Name(String::from(name)));
        input(&mut studio, Input::Add);
        assert!(form(&studio)?.error().is_some(), "{name}");
    }
    input(&mut studio, Input::Deadzone(0, String::from("2")));
    send(&mut studio, Action::Submit);
    assert!(form(&studio)?.error().is_some());
    assert_eq!(held(&dir)?, settings());
    Ok(())
}

#[test]
fn a_map_changed_outside_is_left_alone() -> Outcome {
    let (mut studio, dir) = opened("moved", &settings())?;
    let outside = [settings().as_str(), "; theirs\r\n"].concat();
    std::fs::write(dir.join("project.godot"), &outside)?;
    input(&mut studio, Input::Remove(0));
    send(&mut studio, Action::Submit);
    assert!(form(&studio)?.error().is_some());
    assert_eq!(held(&dir)?, outside);
    Ok(())
}

#[test]
fn a_pressed_key_is_named_by_its_place_on_the_keyboard() {
    use crate::studio::project_settings::capture::typed_for_test;
    use iced::keyboard::key::{Code, Physical};
    use iced::keyboard::{self, Key, Location, Modifiers as Held};

    let press = |code, modifiers| {
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Unidentified,
            modified_key: Key::Unidentified,
            physical_key: Physical::Code(code),
            location: Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        })
    };
    let release = |code| {
        Event::Keyboard(keyboard::Event::KeyReleased {
            key: Key::Unidentified,
            modified_key: Key::Unidentified,
            physical_key: Physical::Code(code),
            location: Location::Standard,
            modifiers: Held::empty(),
        })
    };
    let labels = |events: &[Event]| -> Vec<String> {
        let taken = typed_for_test(events);
        taken.into_iter().map(InputEvent::label).collect()
    };
    assert_eq!(
        labels(&[press(Code::KeyS, Held::CTRL)]),
        ["Ctrl+S (physical)"]
    );
    // A modifier alone is bound when it is let go.
    assert_eq!(
        labels(&[
            press(Code::ShiftLeft, Held::SHIFT),
            release(Code::ShiftLeft)
        ]),
        ["Shift (physical)"]
    );
    // One that was held for another key is not.
    let held = [
        press(Code::ShiftLeft, Held::SHIFT),
        press(Code::Digit1, Held::SHIFT),
        release(Code::ShiftLeft),
    ];
    assert_eq!(labels(&held), ["Shift+1 (physical)"]);
    let named = [
        Code::Escape,
        Code::Numpad7,
        Code::F12,
        Code::ArrowUp,
        Code::Backslash,
        Code::Enter,
        Code::Tab,
        Code::Space,
    ];
    let events: Vec<_> = named.map(|code| press(code, Held::empty())).to_vec();
    assert_eq!(labels(&events).len(), named.len());
}
