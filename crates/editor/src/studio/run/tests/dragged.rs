//! A drag of `input`, against a real headless game: a button step with a
//! `pointer` step while it is held.

use super::unattended::{asked, made};
use std::error::Error;
use std::fs;

/// The two controls are placed in the view, which the window doubles.
const PROJECT: &str = "config_version=5\n\n[application]\nrun/main_scene=\"res://main.tscn\"\n\
    \n[display]\nwindow/size/viewport_width=640\nwindow/size/viewport_height=360\n\
    window/size/window_width_override=1280\nwindow/size/window_height_override=720\n\
    window/stretch/mode=\"canvas_items\"\n";

const SCENE: &str = "[gd_scene format=3]\n\n[node name=\"Seen\" type=\"Control\"]\n\n\
    [node name=\"Card\" type=\"DragSeen\" parent=\".\"]\n\
    offset_right = 100.0\noffset_bottom = 100.0\n\n\
    [node name=\"Slot\" type=\"DragSeen\" parent=\".\"]\n\
    offset_left = 300.0\noffset_right = 400.0\noffset_bottom = 100.0\n";

/// A control that says what the engine's drag and drop asks of it.
const DRAGGED: &str = r#"use godot::classes::{Control, IControl, InputEvent, InputEventMouseMotion};
use godot::prelude::*;

#[derive(GodotClass)]
#[class(init, base=Control)]
pub struct DragSeen {
    base: Base<Control>,
}

#[godot_api]
impl IControl for DragSeen {
    fn get_drag_data(&mut self, _at: Vector2) -> Variant {
        self.say("drags", "");
        "card".to_variant()
    }

    fn can_drop_data(&self, _at: Vector2, _data: Variant) -> bool {
        true
    }

    fn drop_data(&mut self, _at: Vector2, data: Variant) {
        self.say("takes ", &data.to_string());
    }

    fn input(&mut self, event: Gd<InputEvent>) {
        if self.base().get_name().to_string() != "Card" {
            return;
        }
        if let Ok(moved) = event.try_cast::<InputEventMouseMotion>() {
            let held = moved.get_button_mask().to_godot().to_string();
            let far = moved.get_relative().to_string();
            godot::global::print(&[["[motion] ", &far, " ", &held].concat().to_variant()]);
        }
    }
}

impl DragSeen {
    fn say(&self, what: &str, more: &str) {
        let name = self.base().get_name().to_string();
        let line = ["[seen] ", &name, " ", what, more].concat();
        godot::global::print(&[line.to_variant()]);
    }
}
"#;

/// The button goes down on the first control and, while it is held, the
/// pointer goes to the second: the engine starts a drag there and drops what
/// was taken here. A pointer moved with no button held drags nothing.
#[test]
#[ignore = "builds the game library with the engine"]
fn a_button_held_while_the_pointer_moves_drags_and_drops() -> Result<(), Box<dyn Error>> {
    let (scratch, workspace, _) = made(PROJECT, SCENE)?;
    fs::create_dir_all(scratch.file("rust_modules"))?;
    fs::write(scratch.file("rust_modules/drag_seen.rs"), DRAGGED)?;
    let params = concat!(
        r#"{"seconds":3,"headless":true,"input":["#,
        r#"{"at":500,"x":100,"y":100,"button":"left","for":600},"#,
        r#"{"at":800,"x":700,"y":100}]}"#,
    );
    let ran = asked(&workspace, "run_game", params)?;
    let said = ran.write().ok_or("not written")?;
    assert!(said.contains("[seen] Card drags"), "{said}");
    assert!(said.contains("[seen] Slot takes card"), "{said}");
    // In the view: half of the window, with the left button down.
    assert!(said.contains("[motion] (300, 0) 1"), "{said}");

    let params = concat!(
        r#"{"seconds":3,"headless":true,"input":["#,
        r#"{"at":500,"x":100,"y":100},{"at":800,"x":700,"y":100}]}"#,
    );
    let ran = asked(&workspace, "run_game", params)?;
    let said = ran.write().ok_or("not written")?;
    assert!(said.contains("[input] every step was applied"), "{said}");
    assert!(said.contains("[motion] (300, 0) 0"), "{said}");
    assert!(!said.contains("[seen] "), "{said}");
    Ok(())
}
