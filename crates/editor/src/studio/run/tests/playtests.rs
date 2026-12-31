//! The playtests `run_tests` plays, against a real headless game.

use super::unattended::{asked, made};
use std::error::Error;
use std::fs;

const PROJECT: &str = "config_version=5\n\n[application]\nrun/main_scene=\"res://main.tscn\"\n";

/// A button that opens a door: the door says so and the button goes away. Its
/// playtests are tests of the module.
const DOOR: &str = r#"use godot::classes::Button;
use godot::global::Error;
use godot::prelude::*;

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct Door {
    base: Base<Node>,
}

#[godot_api]
impl INode for Door {
    fn ready(&mut self) {
        let mut button = self.base().get_node_as::<Button>("Open");
        let mut shut = button.clone();
        let opened = Callable::from_fn("opened", move |_| {
            shut.hide();
            godot::global::print(&["[door] opened".to_variant()]);
            Variant::nil()
        });
        if button.connect("pressed", &opened) != Error::OK {
            godot::global::push_error(&["not connected".to_variant()]);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::playtest::Playtest;

    #[test]
    fn opens() {
        Playtest::new()
            .wait(300)
            .expect_control("Door/Open")
            .wait(300)
            .click(50, 30)
            .wait(600)
            .expect_hidden("Door/Open")
            .expect_log("[door] opened")
            .play();
    }

    #[test]
    fn stays() {
        Playtest::new()
            .wait(600)
            .click(50, 30)
            .wait(600)
            .expect_control("Door/Open")
            .play();
    }
}
"#;

const SCENE: &str = "[gd_scene format=3]\n\n[node name=\"Door\" type=\"Door\"]\n\n\
    [node name=\"Open\" type=\"Button\" parent=\".\"]\noffset_right = 200.0\n\
    offset_bottom = 60.0\ntext = \"Open\"\n";

/// A door that keeps in the user data that it was played.
const KEEPER: &str = r#"use godot::classes::FileAccess;
use godot::classes::file_access::ModeFlags;
use godot::prelude::*;

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct Door {
    base: Base<Node>,
}

#[godot_api]
impl INode for Door {
    fn ready(&mut self) {
        let before = FileAccess::file_exists("user://played");
        let said = if before { "[door] played before" } else { "[door] never played" };
        godot::global::print(&[said.to_variant()]);
        drop(FileAccess::open("user://played", ModeFlags::WRITE));
    }
}

#[cfg(test)]
mod tests {
    use crate::playtest::Playtest;

    fn fresh() {
        Playtest::new()
            .wait(300)
            .expect_log("[door] never played")
            .play();
    }

    #[test]
    fn first() {
        fresh();
    }

    #[test]
    fn second() {
        fresh();
    }
}
"#;

#[test]
#[ignore = "builds the game library with the engine"]
fn each_playtest_has_user_data_of_its_own() -> Result<(), Box<dyn Error>> {
    // A name nothing was kept under before.
    let name = ["frameworks-keeper-", &std::process::id().to_string()].concat();
    let project = [PROJECT, "config/name=\"", &name, "\"\n"].concat();
    let (scratch, workspace, _) = made(&project, SCENE)?;
    fs::create_dir_all(scratch.file("rust_modules"))?;
    fs::write(scratch.file("rust_modules/door.rs"), KEEPER)?;
    for _ in 0..2 {
        let ran = asked(&workspace, "run_tests", r#"{"profile":"debug"}"#)?;
        let ran = ran.write().ok_or("not written")?;
        assert!(ran.contains(r#""passed":2,"failed":0,"#), "{ran}");
    }
    // Nothing was kept where the player's saves are.
    let data = std::env::var_os("APPDATA").ok_or("APPDATA is not set")?;
    let data = std::path::PathBuf::from(data).join("Godot/app_userdata");
    assert!(!data.join(&name).join("played").exists());
    Ok(())
}

/// A door with more controls than a watch answers lines for.
const CROWD: &str = r#"use godot::classes::Control;
use godot::prelude::*;

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct Door {
    base: Base<Node>,
}

#[godot_api]
impl INode for Door {
    fn ready(&mut self) {
        for _ in 0..1200 {
            self.base_mut().add_child(&Control::new_alloc());
        }
        let mut last = Control::new_alloc();
        last.set_name("Last");
        self.base_mut().add_child(&last);
    }
}

#[cfg(test)]
mod tests {
    use crate::playtest::Playtest;

    #[test]
    fn sees() {
        Playtest::new()
            .wait(300)
            .expect_control("Door/Last")
            .wait(300)
            .expect_control("Door/Last")
            .play();
    }
}
"#;

#[test]
#[ignore = "builds the game library with the engine"]
fn a_playtest_is_judged_by_all_it_watched() -> Result<(), Box<dyn Error>> {
    let (scratch, workspace, _) = made(PROJECT, SCENE)?;
    fs::create_dir_all(scratch.file("rust_modules"))?;
    fs::write(scratch.file("rust_modules/door.rs"), CROWD)?;
    let ran = asked(&workspace, "run_tests", r#"{"profile":"debug"}"#)?;
    let ran = ran.write().ok_or("not written")?;
    assert!(ran.contains(r#""passed":1,"failed":0,"#), "{ran}");
    Ok(())
}

#[test]
#[ignore = "builds the game library with the engine"]
fn run_tests_plays_the_playtests_and_names_the_failing_step() -> Result<(), Box<dyn Error>> {
    let (scratch, workspace, _) = made(PROJECT, SCENE)?;
    fs::create_dir_all(scratch.file("rust_modules"))?;
    fs::write(scratch.file("rust_modules/door.rs"), DOOR)?;
    let ran = asked(&workspace, "run_tests", r#"{"profile":"debug"}"#)?;
    let ran = ran.write().ok_or("not written")?;
    assert!(ran.contains(r#""passed":1,"failed":1,"#), "{ran}");
    let failing = "modules::door::tests::stays: step 2: no control Door/Open is visible";
    assert!(ran.contains(failing), "{ran}");
    // A filter names a playtest as it names a test.
    let params = r#"{"profile":"debug","filter":"opens"}"#;
    let one = asked(&workspace, "run_tests", params)?;
    let one = one.write().ok_or("not written")?;
    assert!(one.contains(r#""passed":1,"failed":0,"#), "{one}");
    Ok(())
}
