//! The node that writes input events as the engine stores them. It answers one
//! request file of a temporary project and quits. Development adapter only:
//! never part of a game.

use godot::classes::file_access::ModeFlags;
use godot::classes::{
    FileAccess, INode, InputEvent, InputEventJoypadButton, InputEventJoypadMotion, InputEventKey,
    InputEventMouseButton, InputEventWithModifiers, Node,
};
use godot::global::{JoyAxis, JoyButton, Key, MouseButton, var_to_str};
use godot::obj::EngineEnum;
use godot::prelude::*;

const REQUEST: &str = "res://frameworks_input_request.txt";
const ANSWER: &str = "res://frameworks_input_answer.txt";
/// Ends the answer to one line of the request.
const RECORD: char = '\u{1e}';
/// The device the engine's own dialog gives an event: every one of them.
const EVERY_DEVICE: i32 = -1;

#[derive(GodotClass)]
#[class(init, base=Node)]
struct FrameworksInput {
    base: Base<Node>,
}

#[godot_api]
impl INode for FrameworksInput {
    fn ready(&mut self) {
        let status = match answer() {
            Ok(()) => 0,
            Err(why) => {
                godot::global::printerr(&[why.to_variant()]);
                1
            }
        };
        self.base().get_tree().quit_ex().exit_code(status).done();
    }
}

fn answer() -> Result<(), String> {
    let request = FileAccess::get_file_as_string(REQUEST).to_string();
    let mut answer = String::new();
    for line in request.lines() {
        answer.push_str(&one(line)?);
        answer.push(RECORD);
    }
    let file = FileAccess::open(ANSWER, ModeFlags::WRITE);
    let mut file = file.ok_or("the answer cannot be written")?;
    if !file.store_string(&answer) {
        return Err(String::from("the answer cannot be written"));
    }
    file.close();
    Ok(())
}

fn number<T: std::str::FromStr>(held: Option<&&str>) -> Result<T, String> {
    let read = held.and_then(|held| held.parse().ok());
    read.ok_or_else(|| String::from("the request holds no number"))
}

fn known<T: EngineEnum>(held: Option<&&str>) -> Result<T, String> {
    let read = T::try_from_ord(number(held)?);
    read.ok_or_else(|| String::from("the engine has no such code"))
}

/// The modifiers written as four digits: Ctrl, Alt, Shift and Meta.
fn held_down(event: &mut Gd<InputEventWithModifiers>, bits: Option<&&str>) {
    let mut on = bits.map_or("", |held| held).chars().map(|held| held == '1');
    let mut next = || on.next() == Some(true);
    event.set_ctrl_pressed(next());
    event.set_alt_pressed(next());
    event.set_shift_pressed(next());
    event.set_meta_pressed(next());
}

fn made(event: Gd<InputEvent>) -> String {
    var_to_str(&event.to_variant()).to_string()
}

fn one(line: &str) -> Result<String, String> {
    let fields: Vec<&str> = line.split('\t').collect();
    let mut event: Gd<InputEvent> = match fields.first().copied() {
        Some("key") => {
            let mut event = InputEventKey::new_gd();
            let code: Key = known(fields.get(1))?;
            if fields.get(2) == Some(&"1") {
                event.set_physical_keycode(code);
            } else {
                event.set_keycode(code);
            }
            held_down(&mut event.clone().upcast(), fields.get(3));
            event.upcast()
        }
        Some("mouse") => {
            let mut event = InputEventMouseButton::new_gd();
            event.set_button_index(known::<MouseButton>(fields.get(1))?);
            held_down(&mut event.clone().upcast(), fields.get(2));
            event.upcast()
        }
        Some("button") => {
            let mut event = InputEventJoypadButton::new_gd();
            event.set_button_index(known::<JoyButton>(fields.get(1))?);
            event.upcast()
        }
        Some("axis") => {
            let mut event = InputEventJoypadMotion::new_gd();
            event.set_axis(known::<JoyAxis>(fields.get(1))?);
            event.set_axis_value(number(fields.get(2))?);
            event.upcast()
        }
        _ => return Err(String::from("unknown request")),
    };
    event.set_device(EVERY_DEVICE);
    Ok(made(event))
}
