//! A state machine of animations built by its class in a running game: which state the engine
//! takes against the winner the model states, the crossfade, what waits for the end of a clip,
//! a variable that a graph sets, and what is told when a clip or the player is missing.

use crate::support::{Fixture, Made, Outcome};
use crate::{TURN, catalog, launch, repository, store_of};
use builder::{Profile, install};
use compiler::{Generated, Input, SourceFile, compile};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use visual::authoring::Refactor;
use visual::graph::{DataType, Float, Kind, Literal, Pin, Refer, SymbolId};
use visual::semantic::{
    Animation, AnimationCondition, AnimationEdit, Exported, ParameterValue, PartId, TransitionDraft,
};

#[path = "animation_blend.rs"]
mod blend;
#[path = "animation_clock.rs"]
mod clock;
#[path = "animation_marks.rs"]
mod marks;
#[path = "animation_reverse.rs"]
mod reverse;
#[path = "animation_rules.rs"]
mod rules;
#[path = "animation_speed.rs"]
mod speed;

/// The flags of the machine, in the order the model is asked about them.
const FLAGS: [&str; 4] = ["moving", "sprint", "attack", "cycle"];

fn edit(fixture: &mut Fixture, id: SymbolId, edit: AnimationEdit) -> Made<Option<PartId>> {
    let made = fixture.commit(&Refactor::EditAnimation { id, edit })?;
    Ok(made.part)
}

fn made(fixture: &mut Fixture, id: SymbolId, what: AnimationEdit) -> Made<PartId> {
    Ok(edit(fixture, id, what)?.ok_or("nothing was added")?)
}

fn machine(fixture: &Fixture, id: SymbolId) -> Made<Animation> {
    let held = fixture.authoring.symbols().content(id);
    let held = held.and_then(|held| held.animation());
    Ok(held.ok_or("no animation")?.clone())
}

/// `Hero`, with its flags and a method that sets one of them.
fn hero(fixture: &mut Fixture) -> Made<SymbolId> {
    let class = fixture.class("Hero")?;
    let mut moving = None;
    for name in FLAGS {
        let off = Literal::Boolean(false);
        let id = fixture.member(class, name, DataType::Boolean, off)?;
        let export = Some(Box::new(Exported::named(name)));
        fixture.commit(&Refactor::SetExport { id, export })?;
        moving = moving.or(Some(id));
    }
    let moving = moving.ok_or("no flag")?;
    let body = fixture.method(class, "start_moving", Vec::new(), Vec::new())?;
    let set = fixture.place_in(body.graph, Kind::Set(moving))?;
    let own = fixture.place_in(body.graph, Kind::Refer(Refer::Itself(class)))?;
    let yes = fixture.literal_in(body.graph, Literal::Boolean(true))?;
    fixture.connect_in(body.graph, (own, Pin::Value), (set, Pin::Target))?;
    fixture.connect_in(body.graph, (yes, Pin::Value), (set, Pin::Value))?;
    fixture.connect_in(body.graph, (body.entry, Pin::Next), (set, Pin::Enter))?;
    Ok(class)
}

struct States {
    id: SymbolId,
    idle: PartId,
    walk: PartId,
    run: PartId,
    hit: PartId,
}

fn states(fixture: &mut Fixture, class: SymbolId) -> Made<States> {
    let id = fixture.declare(&Refactor::CreateAnimation)?;
    let idle = machine(fixture, id)?.entry;
    let clip = AnimationEdit::SetClip {
        state: idle,
        clip: "idle".into(),
    };
    edit(fixture, id, clip)?;
    let mut add = |name: &str| {
        let what = AnimationEdit::AddState {
            name: name.into(),
            clip: name.to_lowercase().into(),
        };
        made(fixture, id, what)
    };
    let (walk, run) = (add("Walk")?, add("Run")?);
    let (hit, cycle) = (add("Hit")?, add("Cycle")?);
    let mut flags = Vec::new();
    for name in FLAGS {
        let parameter = AnimationEdit::AddParameter {
            name: name.into(),
            start: ParameterValue::Flag(false),
        };
        flags.push(AnimationCondition::Parameter(made(fixture, id, parameter)?));
    }
    let [moving, sprint, attack, cycled] = flags[..] else {
        return Err("four flags".into());
    };
    let ends = AnimationCondition::AtEnd;
    for (from, to, priority, condition) in [
        (idle, walk, 1, moving),
        (idle, run, 0, sprint),
        (walk, run, 2, attack),
        (walk, hit, 2, attack),
        (walk, cycle, 3, cycled),
        (run, hit, 1, attack),
        (hit, idle, 0, ends),
        (hit, walk, 5, moving),
        (cycle, idle, 0, ends),
    ] {
        let draft = TransitionDraft {
            from,
            to,
            fade: Float::new(0.2).ok_or("not finite")?,
            priority,
            when: vec![condition],
        };
        made(fixture, id, AnimationEdit::AddTransition(draft))?;
    }
    let bound = AnimationEdit::Bind {
        class: Some(class),
        player: "Player".into(),
    };
    edit(fixture, id, bound)?;
    Ok(States {
        id,
        idle,
        walk,
        run,
        hit,
    })
}

/// Gives each instance a player of its own making and says what its tree does.
const INSPECTOR: &str = r#"//! Drives the trees of the generated class and says where they are.
use godot::classes::animation::{LoopMode, TrackType};
use godot::classes::{
    Animation, AnimationLibrary, AnimationNodeStateMachinePlayback, AnimationPlayer,
    AnimationTree, ClassDb, INode, Node, Node2D,
};
use godot::prelude::*;

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct AnimationInspector {
    base: Base<Node>,
    frame: i64,
    hero: Option<Gd<Node>>,
    state: GString,
}

/// A clip that holds the body at `x`.
fn clip(x: f32, length: f64, mode: LoopMode) -> Gd<Animation> {
    let mut held = Animation::new_gd();
    held.add_track(TrackType::VALUE);
    held.track_set_path(0, "Body:position");
    held.track_insert_key(0, 0.0, &Vector2::new(x, 0.0).to_variant());
    held.set_length(length);
    held.set_loop_mode(mode);
    held
}

fn made(without: &str, player: bool) -> Option<Gd<Node>> {
    let held = ClassDb::singleton().instantiate("Hero");
    let mut hero = held.try_to::<Gd<Node>>().ok()?;
    let mut body = Node2D::new_alloc();
    body.set_name("Body");
    hero.add_child(&body);
    if !player {
        return Some(hero);
    }
    let mut library = AnimationLibrary::new_gd();
    for (name, x, length, mode) in [
        ("idle", 0.0, 1.0, LoopMode::LINEAR),
        ("walk", 10.0, 1.0, LoopMode::LINEAR),
        ("run", 20.0, 1.0, LoopMode::LINEAR),
        ("hit", 30.0, 0.5, LoopMode::NONE),
        ("cycle", 40.0, 0.5, LoopMode::LINEAR),
    ] {
        if name != without {
            library.add_animation(name, &clip(x, length, mode));
        }
    }
    let mut held = AnimationPlayer::new_alloc();
    held.set_name("Player");
    held.add_animation_library("", &library);
    hero.add_child(&held);
    Some(hero)
}

impl AnimationInspector {
    fn watch(&mut self, hero: &Gd<Node>) {
        let tree = hero.get_node_as::<AnimationTree>("AnimationTree");
        let playback = tree.get("parameters/playback");
        let playback = playback.to::<Gd<AnimationNodeStateMachinePlayback>>();
        let now = GString::from(&playback.get_current_node());
        let body = hero.get_node_as::<Node2D>("Body").get_position().x;
        let frame = self.frame.to_string();
        if now != self.state {
            say(&["SWITCH", &frame, &self.state.to_string(), &now.to_string()]);
            self.state = now;
        }
        say(&["AT", &frame, &self.state.to_string(), &body.to_string()]);
    }
}

/// One line of output, its parts apart by a space.
fn say(parts: &[&str]) {
    godot::global::print(&[parts.join(" ").to_variant()]);
}

#[godot_api]
impl INode for AnimationInspector {
    fn process(&mut self, _delta: f64) {
        self.frame += 1;
        if self.frame == 1 {
            for (without, player) in [("run", true), ("", false)] {
                let Some(broken) = made(without, player) else {
                    say(&["MISSING the class"]);
                    return;
                };
                self.base_mut().add_child(&broken);
                say(&["TREE", &broken.has_node("AnimationTree").to_string()]);
            }
            let Some(hero) = made("", true) else {
                return;
            };
            self.base_mut().add_child(&hero);
            say(&["TREE", &hero.has_node("AnimationTree").to_string()]);
            self.hero = Some(hero);
            return;
        }
        let Some(mut hero) = self.hero.clone() else {
            return;
        };
        self.watch(&hero);
        let set = |hero: &mut Gd<Node>, name: &str, on: bool| hero.set(name, &on.to_variant());
        match self.frame {
            10 => {
                set(&mut hero, "moving", true);
                set(&mut hero, "sprint", true);
            }
            13 => {
                set(&mut hero, "moving", false);
                set(&mut hero, "sprint", false);
            }
            // While the crossfade into Run is still going.
            15 => set(&mut hero, "attack", true),
            30 => set(&mut hero, "attack", false),
            110 => {
                hero.call("start_moving", &[]);
            }
            140 => set(&mut hero, "attack", true),
            143 => set(&mut hero, "attack", false),
            170 => {
                set(&mut hero, "moving", false);
                set(&mut hero, "attack", true);
            }
            173 => set(&mut hero, "attack", false),
            // After the crossfade into Hit, before its clip ends.
            185 => set(&mut hero, "moving", true),
            210 => {
                set(&mut hero, "moving", false);
                set(&mut hero, "cycle", true);
            }
            213 => set(&mut hero, "cycle", false),
            290 => self.base().get_tree().quit(),
            _ => {}
        }
    }
}
"#;

fn with_inspector(mut generated: Generated, inspector: &str) -> Made<Generated> {
    generated.files.push(SourceFile {
        path: String::from("src/inspector.rs"),
        text: String::from(inspector),
    });
    let lib = generated.files.iter_mut();
    let lib = { lib }.find(|file| file.path == "src/lib.rs");
    let lib = lib.ok_or("no lib.rs")?;
    lib.text = lib
        .text
        .replace("mod functions;\n", "mod functions;\nmod inspector;\n");
    Ok(generated)
}

fn project(made: &Generated, name: &str, inspector: &str) -> Made<PathBuf> {
    let project = repository().join("target").join(name);
    let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
    let store = store_of(Profile::Debug)?;
    let built = store.build(made, Profile::Debug, &AtomicBool::new(false))?;
    launch::clear(&project)?;
    install(&built.generation, &project)?;
    std::fs::write(
        project.join("project.godot"),
        "config_version=5\n\n[application]\nconfig/name=\"animation\"\nrun/main_scene=\"res://main.tscn\"\n",
    )?;
    let scene = [
        "[gd_scene format=3]\n\n[node name=\"Main\" type=\"",
        inspector,
        "\"]\n",
    ];
    std::fs::write(project.join("main.tscn"), scene.concat())?;
    Ok(project)
}

fn ran(project: &Path) -> Made<String> {
    let done = Command::new(launch::godot()?)
        .args(["--headless", "--fixed-fps", "60", "--quit-after", "900"])
        .arg("--path")
        .arg(project)
        .output()?;
    let said = [done.stdout, done.stderr].concat();
    let said = String::from_utf8_lossy(&said).replace("\r\n", "\n");
    if !done.status.success() {
        return Err(["the engine failed\n", &said].concat().into());
    }
    Ok(said)
}

/// The frame of each change of state, with where it led.
fn switches(said: &str) -> Vec<(i64, String)> {
    let lines = said.lines().filter_map(|line| line.strip_prefix("SWITCH "));
    lines
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let frame = words.next()?.parse().ok()?;
            Some((frame, String::from(words.next_back()?)))
        })
        // The engine's machine begins in a state of its own.
        .filter(|(_, to)| to != "Start")
        .collect()
}

/// Where the body was at `frame`.
fn body(said: &str, frame: i64) -> Option<f64> {
    let start = ["AT ", &frame.to_string(), " "].concat();
    let line = said.lines().find_map(|line| line.strip_prefix(&start))?;
    line.split_whitespace().next_back()?.parse().ok()
}

#[test]
fn a_class_animates_by_its_machine_and_the_engine_takes_the_winner_of_the_model() -> Outcome {
    let engine = catalog::catalog()?;
    let mut fixture = Fixture::new(0x3da1)?;
    let class = hero(&mut fixture)?;
    let held = states(&mut fixture, class)?;
    let model = machine(&fixture, held.id)?;
    // What the model says wins from a state with these flags true, by name.
    let winner = |from: PartId, on: &[&str], ended: bool| {
        let holds = |id| {
            let parameter = model.parameter(id);
            let set = parameter.is_some_and(|held| on.contains(&&*held.name));
            Some(ParameterValue::Flag(set))
        };
        let taken = model.winner(from, holds, ended);
        let to = taken.and_then(|held| model.state(held.to));
        to.map(|state| String::from(&*state.name))
    };
    let expected = [
        Some(String::from("Idle")),
        // Both ready: the lowest number.
        winner(held.idle, &["moving", "sprint"], false),
        winner(held.run, &["attack"], false),
        winner(held.hit, &[], true),
        winner(held.idle, &["moving"], false),
        // The same number: the oldest.
        winner(held.walk, &["attack", "moving"], false),
        winner(held.run, &["attack"], false),
        // A flag is heard while another waits for the end of the clip.
        winner(held.hit, &["moving"], false),
        Some(String::from("Cycle")),
        Some(String::from("Idle")),
    ];
    let expected = expected.into_iter().collect::<Option<Vec<_>>>();
    let expected = expected.ok_or("the model takes nothing somewhere")?;

    let input = Input::capture(&fixture.authoring, |_| None)?;
    let made = with_inspector(compile(&input.against(Some(&engine)))?, INSPECTOR)?;
    let made = project(&made, "game-project-animation", "AnimationInspector")?;
    let said = ran(&made)?;

    let taken = switches(&said);
    let names: Vec<&str> = taken.iter().map(|(_, to)| to.as_str()).collect();
    assert_eq!(names, expected, "{said}");
    let frames: Vec<i64> = taken.iter().map(|(frame, _)| *frame).collect();
    let [_, run, hit, ended, walk, tied, again, heard, cycle, looped] = frames[..] else {
        return Err(["not ten changes\n", &said].concat().into());
    };
    // A flag is taken at the step it is set at, seen here one step later.
    for (at, set) in [
        (run, 10),
        (walk, 110),
        (tied, 140),
        (again, 170),
        (heard, 185),
        (cycle, 210),
    ] {
        assert_eq!(at, set + 1, "{said}");
    }
    // The engine does not interrupt a crossfade: what became ready during one,
    // at step 15, waits for its 0.2 s to pass. The model has no such wait.
    assert!((11..=13).contains(&(hit - run)), "{}\n{said}", hit - run);
    // The fade of one that waits for the end ends with the clip: it begins the
    // fade before, 0.3 s into the half second, not at the end.
    assert!(
        (17..=21).contains(&(ended - hit)),
        "{}\n{said}",
        ended - hit
    );
    // A looping clip reaches its end at each turn.
    assert!(
        (17..=21).contains(&(looped - cycle)),
        "{}\n{said}",
        looped - cycle
    );
    // Half way through a crossfade the body is between the two clips.
    let half = body(&said, run + 5).ok_or("not watched")?;
    assert!((2.0..18.0).contains(&half), "{half}\n{said}");
    // Once it is over the body is where the clip holds it.
    let after = body(&said, tied + 20).ok_or("not watched")?;
    assert!((after - 20.0).abs() < 0.01, "{after}\n{said}");

    // What is missing is told, and no tree is made of it.
    assert_eq!(said.matches("TREE false").count(), 2, "{said}");
    assert_eq!(said.matches("TREE true").count(), 1, "{said}");
    for told in [
        "The AnimationPlayer has no clip run of the state Run.",
        "There is no AnimationPlayer at Player.",
    ] {
        assert!(said.contains(told), "missing `{told}` in:\n{said}");
    }
    assert_eq!(said.matches("Frameworks fault Failed").count(), 2, "{said}");
    assert_eq!(said.matches("ERROR").count(), 2, "{said}");
    Ok(())
}
