//! A widget that follows the 3D actor that holds it, as the camera sees it.

use super::{add, edges, ran, set, widget};
use crate::desk::Desk;
use crate::support::Outcome;
use crate::{TURN, launch, repository, store_of};
use builder::{Profile, install};
use compiler::{Input, SourceFile, compile};
use std::sync::atomic::AtomicBool;
use visual::authoring::Refactor;
use visual::graph::Float;
use visual::semantic::{Follow, WidgetClass, WidgetProperty};

/// Holds the widget under an actor and says where the game draws it.
const INSPECTOR: &str = r#"use godot::classes::{Camera3D, ClassDb, Control, INode3D, Node3D};
use godot::prelude::*;

#[derive(GodotClass)]
#[class(init, base=Node3D)]
pub struct FollowInspector {
    base: Base<Node3D>,
    frame: i64,
    held: Option<(Gd<Camera3D>, Gd<Node3D>, Gd<Control>)>,
}

#[godot_api]
impl INode3D for FollowInspector {
    fn ready(&mut self) {
        let mut camera = Camera3D::new_alloc();
        camera.set_position(Vector3::new(0.0, 0.0, 10.0));
        self.base_mut().add_child(&camera);
        camera.make_current();
        let mut actor = Node3D::new_alloc();
        actor.set_position(Vector3::new(2.0, 0.0, 0.0));
        self.base_mut().add_child(&actor);
        let made = ClassDb::singleton().instantiate("Overhead");
        let shown = made.to::<Gd<Control>>();
        actor.add_child(&shown);
        self.held = Some((camera, actor, shown));
    }

    fn process(&mut self, _delta: f64) {
        self.frame += 1;
        let Some((camera, mut actor, shown)) = self.held.clone() else {
            return;
        };
        let say = |word: &str, held: bool| {
            godot::global::print(&[[word, " ", &held.to_string()].concat().to_variant()]);
        };
        let there = || {
            let at = actor.get_global_position() + Vector3::new(0.0, 2.0, 0.0);
            let screen = camera.unproject_position(at);
            let size = shown.get_size();
            let pinned = shown.get_global_position() + size * Vector2::new(0.5, 1.0);
            pinned.distance_to(screen) < 0.5 && size == Vector2::new(80.0, 10.0)
        };
        match self.frame {
            3 => {
                say("PLACED", there());
                actor.set_position(Vector3::new(-3.0, 1.0, 0.0));
            }
            5 => {
                say("MOVED", there());
                actor.set_position(Vector3::new(0.0, 0.0, 20.0));
            }
            7 => {
                say("BEHIND", shown.get_visibility_layer() == 0);
                say("KEPT", shown.is_visible());
                actor.set_position(Vector3::new(1.0, 0.0, 0.0));
            }
            9 => {
                say("BACK", shown.get_visibility_layer() == 1 && there());
                self.base().get_tree().quit();
            }
            _ => {}
        }
    }
}
"#;

#[test]
fn a_widget_follows_the_actor_that_holds_it() -> Outcome {
    let mut desk = Desk::new(0x7e4)?;
    let fixture = &mut desk.fixture;
    let (id, root) = widget(fixture)?;
    fixture.commit(&Refactor::Rename {
        id,
        name: "Overhead".into(),
    })?;
    let size = edges([0.0, 0.0, 80.0, 10.0])?;
    set(fixture, id, root, WidgetProperty::Offsets(size))?;
    add(fixture, id, root, WidgetClass::ProgressBar)?;
    let real = |value| Float::new(value).ok_or("not finite");
    let follow = Follow {
        offset: [real(0.0)?, real(2.0)?, real(0.0)?],
        pivot: [real(0.5)?, real(1.0)?],
    };
    set(fixture, id, root, WidgetProperty::Follow(Some(follow)))?;
    let input = Input::capture(&desk.fixture.authoring, |_| None)?;
    let mut generated = compile(&input)?;
    generated.files.push(SourceFile {
        path: String::from("src/follow_inspector.rs"),
        text: String::from(INSPECTOR),
    });
    let lib = generated.files.iter_mut();
    let lib = { lib }.find(|file| file.path == "src/lib.rs");
    let lib = lib.ok_or("no lib.rs")?;
    lib.text = lib.text.replace(
        "mod functions;\n",
        "mod functions;\nmod follow_inspector;\n",
    );
    let project = repository().join("target/game-project-widget-follow");
    {
        let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
        let store = store_of(Profile::Debug)?;
        let built = store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
        launch::clear(&project)?;
        install(&built.generation, &project)?;
    }
    std::fs::write(
        project.join("project.godot"),
        "config_version=5\n\n[application]\nrun/main_scene=\"res://main.tscn\"\n",
    )?;
    std::fs::write(
        project.join("main.tscn"),
        "[gd_scene format=3]\n\n[node name=\"Main\" type=\"FollowInspector\"]\n",
    )?;
    let said = ran(&project, &[])?;
    for word in ["PLACED", "MOVED", "BEHIND", "KEPT", "BACK"] {
        let line = [word, " true"].concat();
        assert!(said.contains(&line), "{word}: {said}");
    }
    Ok(())
}
