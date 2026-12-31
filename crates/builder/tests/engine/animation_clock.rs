//! A machine of the physics step in a running game: a notify arrives inside the
//! physics step whose advance passed it, the same number of steps after the
//! flag that leads to it at any frame rate, and a tree that is not active is not
//! advanced.

use super::{edit, made, project, with_inspector};
use crate::support::{Fixture, Made, Outcome};
use crate::{catalog, launch};
use compiler::{Input, compile};
use std::path::Path;
use std::process::Command;
use visual::authoring::Refactor;
use visual::graph::{DataType, Float, Literal};
use visual::semantic::{
    AnimationCondition, AnimationEdit, Clock, Exported, ParameterValue, TransitionDraft,
};

/// Sets the flag at a physics step and says at which steps the notifies came.
const INSPECTOR: &str = r#"//! Drives a machine of the physics step and says when it is heard.
use godot::classes::animation::{LoopMode, TrackType, UpdateMode};
use godot::classes::animation_mixer::AnimationCallbackModeProcess;
use godot::classes::{
    Animation, AnimationLibrary, AnimationPlayer, AnimationTree, ClassDb, CpuParticles2D, Engine,
    INode, Node, Node2D,
};
use godot::prelude::*;

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct ClockInspector {
    base: Base<Node>,
    step: i64,
    set_at: u64,
    hero: Option<Gd<Node>>,
    stopped: bool,
}

fn say(parts: &[&str]) {
    godot::global::print(&[parts.join(" ").to_variant()]);
}

fn clip(x: f32) -> Gd<Animation> {
    let mut held = Animation::new_gd();
    held.add_track(TrackType::VALUE);
    held.track_set_path(0, "Body:position");
    held.track_insert_key(0, 0.0, &Vector2::new(x, 0.0).to_variant());
    held.set_length(0.5);
    held.set_loop_mode(LoopMode::LINEAR);
    held
}

#[godot_api]
impl ClockInspector {
    #[func]
    fn began(&mut self) {
        self.told("began");
    }

    #[func]
    fn stepped(&mut self) {
        self.told("stepped");
    }
}

impl ClockInspector {
    fn told(&mut self, name: &str) {
        let engine = Engine::singleton();
        let after = engine.get_physics_frames().saturating_sub(self.set_at);
        let inside = engine.is_in_physics_frame().to_string();
        let played = self.played().to_string();
        say(&["TOLD", name, &after.to_string(), &inside, &played]);
        // A tree the engine advances is stopped by what hears it, before it is
        // advanced again: the worst moment for what was heard to be read twice.
        if name == "stepped" && self.step >= 60 && !self.stopped {
            let hero = self.hero.as_ref();
            let tree = hero.and_then(|hero| hero.try_get_node_as::<AnimationTree>("AnimationTree"));
            let by_engine = |held: &Gd<AnimationTree>| {
                held.get_callback_mode_process() != AnimationCallbackModeProcess::MANUAL
            };
            if let Some(mut tree) = tree.filter(by_engine) {
                tree.set_active(false);
                self.stopped = true;
                say(&["STOPPED"]);
            }
        }
    }

    /// Where the clip of Walk is, in steps of the physics.
    fn played(&self) -> i64 {
        let hero = self.hero.as_ref();
        let tree = hero.and_then(|hero| hero.try_get_node_as::<AnimationTree>("AnimationTree"));
        let at = tree.map(|tree| tree.get("parameters/Walk/current_position"));
        let at = at.and_then(|held| held.try_to::<f64>().ok());
        at.map_or(-1, |at| (at * 60.0).round() as i64)
    }

    fn make(&mut self) -> Option<()> {
        let held = ClassDb::singleton().instantiate("Hero");
        let mut hero = held.try_to::<Gd<Node>>().ok()?;
        let mut body = Node2D::new_alloc();
        body.set_name("Body");
        hero.add_child(&body);
        // A one-shot property that the walk keys once, in a discrete track.
        let mut sparks = CpuParticles2D::new_alloc();
        sparks.set_name("Sparks");
        sparks.set_one_shot(true);
        sparks.set_emitting(false);
        hero.add_child(&sparks);
        let mut walk = clip(10.0);
        let track = walk.add_track(TrackType::VALUE);
        walk.track_set_path(track, "Sparks:emitting");
        walk.value_track_set_update_mode(track, UpdateMode::DISCRETE);
        walk.track_insert_key(track, 0.0, &true.to_variant());
        let mut library = AnimationLibrary::new_gd();
        library.add_animation("idle", &clip(0.0));
        library.add_animation("walk", &walk);
        let mut player = AnimationPlayer::new_alloc();
        player.set_name("Player");
        player.add_animation_library("", &library);
        hero.add_child(&player);
        for name in ["began", "stepped"] {
            let heard = self.base().callable(name);
            hero.connect(name, &heard);
        }
        self.base_mut().add_child(&hero);
        self.hero = Some(hero);
        Some(())
    }
}

#[godot_api]
impl INode for ClockInspector {
    fn physics_process(&mut self, _delta: f64) {
        self.step += 1;
        if self.step == 1 && self.make().is_none() {
            say(&["MISSING the class"]);
        }
        let Some(mut hero) = self.hero.clone() else {
            return;
        };
        match self.step {
            10 => {
                self.set_at = Engine::singleton().get_physics_frames();
                hero.set("moving", &true.to_variant());
            }
            // Still in the first turn of the walk: what its key set is set back,
            // and is not set again until the key is passed again.
            15 | 20 => {
                let sparks = hero.try_get_node_as::<CpuParticles2D>("Sparks");
                if let Some(mut sparks) = sparks {
                    let emitting = sparks.is_emitting().to_string();
                    say(&["SPARKS", &self.step.to_string(), &emitting]);
                    sparks.set_emitting(false);
                }
            }
            90 => {
                let tree = hero.try_get_node_as::<AnimationTree>("AnimationTree");
                if let Some(mut tree) = tree {
                    tree.set_active(false);
                    say(&["STOPPED"]);
                }
            }
            150 => self.base().get_tree().quit(),
            _ => {}
        }
    }
}
"#;

fn ran_at(project: &Path, fps: &str) -> Made<String> {
    let done = Command::new(launch::godot()?)
        .args(["--headless", "--fixed-fps", fps, "--quit-after", "900"])
        .arg("--path")
        .arg(project)
        .output()?;
    let said = [done.stdout, done.stderr].concat();
    let said = String::from_utf8_lossy(&said).into_owned();
    if !done.status.success() {
        return Err(["the engine failed\n", &said].concat().into());
    }
    Ok(said)
}

/// `Hero` walks when `moving`, and tells the start and the middle of the walk.
fn hero(fixture: &mut Fixture, clock: Clock) -> Outcome {
    let class = fixture.class("Hero")?;
    let off = Literal::Boolean(false);
    let flag = fixture.member(class, "moving", DataType::Boolean, off)?;
    let export = Some(Box::new(Exported::named("moving")));
    fixture.commit(&Refactor::SetExport { id: flag, export })?;
    for name in ["began", "stepped"] {
        fixture.signal(class, name, Vec::new())?;
    }
    let id = fixture.declare(&Refactor::CreateAnimation)?;
    let held = fixture.authoring.symbols().content(id);
    let held = held.and_then(|held| held.animation());
    let idle = held.ok_or("no animation")?.entry;
    let clip = AnimationEdit::SetClip {
        state: idle,
        clip: "idle".into(),
    };
    edit(fixture, id, clip)?;
    let add = AnimationEdit::AddState {
        name: "Walk".into(),
        clip: "walk".into(),
    };
    let walk = made(fixture, id, add)?;
    let parameter = AnimationEdit::AddParameter {
        name: "moving".into(),
        start: ParameterValue::Flag(false),
    };
    let moving = made(fixture, id, parameter)?;
    let draft = TransitionDraft {
        from: idle,
        to: walk,
        fade: Float::ZERO,
        priority: 0,
        when: vec![AnimationCondition::Parameter(moving)],
    };
    edit(fixture, id, AnimationEdit::AddTransition(draft))?;
    for (name, time) in [("began", 0.0), ("stepped", 0.25)] {
        let add = AnimationEdit::AddNotify {
            part: walk,
            clip: "walk".into(),
            name: name.into(),
        };
        let notify = made(fixture, id, add)?;
        if time > 0.0 {
            let set = AnimationEdit::SetNotify {
                notify,
                clip: "walk".into(),
                name: name.into(),
                time: Float::new(time).ok_or("not finite")?,
            };
            edit(fixture, id, set)?;
        }
    }
    let bound = AnimationEdit::Bind {
        class: Some(class),
        player: "Player".into(),
    };
    edit(fixture, id, bound)?;
    if clock == Clock::Physics {
        edit(fixture, id, AnimationEdit::SetClock(clock))?;
    }
    Ok(())
}

#[test]
fn a_machine_of_the_physics_step_tells_its_notifies_at_the_same_steps() -> Outcome {
    let engine = catalog::catalog()?;
    let mut fixture = Fixture::new(0x3dac)?;
    hero(&mut fixture, Clock::Physics)?;
    let input = Input::capture(&fixture.authoring, |_| None)?;
    let made = with_inspector(compile(&input.against(Some(&engine)))?, INSPECTOR)?;
    let made = project(&made, "game-project-animation-clock", "ClockInspector")?;

    let mut runs = Vec::new();
    for fps in ["144", "25"] {
        let said = ran_at(&made, fps)?;
        assert!(!said.contains("ERROR"), "{said}");
        assert!(said.contains("STOPPED"), "{said}");
        // Nothing is told once the tree is not active.
        let after = said.split("STOPPED").nth(1).ok_or("not stopped")?;
        assert!(!after.contains("TOLD"), "{said}");
        let told: Vec<String> = said
            .lines()
            .filter(|line| line.starts_with("TOLD "))
            .map(String::from)
            .collect();
        // The engine takes the transition in the step the flag was set at and
        // plays the new clip from the next one, which is when its start is told:
        // one step, at any frame rate, with the clip one step in.
        assert_eq!(
            told.first().map(String::as_str),
            Some("TOLD began 1 true 0"),
            "{said}"
        );
        assert!(told.iter().all(|line| line.contains(" true ")), "{said}");
        // Told in the step whose advance reached it: 15 steps into the clip.
        let stepped = told.iter().filter(|line| line.starts_with("TOLD stepped "));
        let at: Vec<&str> = stepped
            .filter_map(|line| line.split_whitespace().next_back())
            .collect();
        assert!(!at.is_empty(), "{said}");
        assert!(at.iter().all(|held| matches!(*held, "15" | "16")), "{said}");
        runs.push(told);
    }
    // 80 steps of a clip of 30: each of its turns is told, and alike.
    let [fast, slow] = &runs[..] else {
        return Err("two runs".into());
    };
    assert_eq!(fast, slow);
    assert!(fast.len() >= 5, "{fast:?}");
    Ok(())
}

#[test]
fn a_tree_that_is_not_active_tells_no_notify_again() -> Outcome {
    let engine = catalog::catalog()?;
    let mut fixture = Fixture::new(0x3dad)?;
    hero(&mut fixture, Clock::Idle)?;
    let input = Input::capture(&fixture.authoring, |_| None)?;
    let made = with_inspector(compile(&input.against(Some(&engine)))?, INSPECTOR)?;
    let made = project(&made, "game-project-animation-stopped", "ClockInspector")?;
    let said = ran_at(&made, "60")?;
    assert!(!said.contains("ERROR"), "{said}");
    let after = said.split("STOPPED").nth(1).ok_or("not stopped")?;
    // What the last advance passed was told once, by what stopped the tree.
    assert!(!after.contains("TOLD"), "{said}");
    assert!(said.contains("TOLD stepped "), "{said}");
    Ok(())
}

#[test]
fn a_discrete_track_of_the_tree_is_set_when_its_key_is_passed() -> Outcome {
    let engine = catalog::catalog()?;
    let mut fixture = Fixture::new(0x3dae)?;
    hero(&mut fixture, Clock::Idle)?;
    let input = Input::capture(&fixture.authoring, |_| None)?;
    let made = with_inspector(compile(&input.against(Some(&engine)))?, INSPECTOR)?;
    let made = project(&made, "game-project-animation-discrete", "ClockInspector")?;
    let said = ran_at(&made, "60")?;
    assert!(!said.contains("oneshot property"), "{said}");
    assert!(said.contains("SPARKS 15 true"), "{said}");
    assert!(said.contains("SPARKS 20 false"), "{said}");
    Ok(())
}
