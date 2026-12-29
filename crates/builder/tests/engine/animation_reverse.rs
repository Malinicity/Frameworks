//! Speeds below zero in a running game: a state of a fixed speed below zero
//! starts at the end of its clip and leaves at its start, a parameter below zero
//! turns a looping clip around where it is, and both tell the notifies passed.

use super::{edit, machine, made, project, ran, switches, with_inspector};
use crate::catalog;
use crate::support::{Fixture, Made, Outcome};
use compiler::{Input, compile};
use visual::authoring::Refactor;
use visual::graph::{DataType, Float, Literal, SymbolId};
use visual::semantic::{
    AnimationCondition, AnimationEdit, Exported, ParameterValue, PartId, TransitionDraft,
};

/// Each state with its clip, its fixed speed, its flag and its signal.
const STATES: [(&str, &str, f64, &str, &str); 4] = [
    ("Back", "walk", -1.0, "backed", "back_step"),
    ("Wound", "stroll", -2.0, "wound", "wound_step"),
    ("Around", "stroll", 1.0, "around", "around_step"),
    ("Turn", "breathe", 1.0, "turned", "turn_step"),
];

const INSPECTOR: &str = r#"//! Drives the machine backwards and says where its body is.
use godot::classes::animation::{LoopMode, TrackType};
use godot::classes::{
    Animation, AnimationLibrary, AnimationNodeStateMachinePlayback, AnimationPlayer,
    AnimationTree, ClassDb, INode, Node, Node2D,
};
use godot::prelude::*;

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct ReverseInspector {
    base: Base<Node>,
    frame: i64,
    hero: Option<Gd<Node>>,
    state: GString,
}

fn say(parts: &[&str]) {
    godot::global::print(&[parts.join(" ").to_variant()]);
}

/// A clip that moves the body to 60 for each second of it.
fn clip(length: f64, mode: LoopMode) -> Gd<Animation> {
    let mut held = Animation::new_gd();
    held.add_track(TrackType::VALUE);
    held.track_set_path(0, "Body:position");
    held.track_insert_key(0, 0.0, &Vector2::ZERO.to_variant());
    let end = Vector2::new(60.0 * length as f32, 0.0);
    held.track_insert_key(0, length, &end.to_variant());
    held.set_length(length);
    held.set_loop_mode(mode);
    held
}

#[godot_api]
impl ReverseInspector {
    #[func]
    fn back_step(&mut self) {
        self.told("back_step");
    }

    #[func]
    fn wound_step(&mut self) {
        self.told("wound_step");
    }

    #[func]
    fn around_step(&mut self) {
        self.told("around_step");
    }

    #[func]
    fn turn_step(&mut self) {
        self.told("turn_step");
    }

    fn told(&self, name: &str) {
        say(&["TOLD", name, &self.frame.to_string()]);
    }

    fn make(&mut self) -> Option<()> {
        let held = ClassDb::singleton().instantiate("Hero");
        let mut hero = held.try_to::<Gd<Node>>().ok()?;
        let mut body = Node2D::new_alloc();
        body.set_name("Body");
        hero.add_child(&body);
        let mut library = AnimationLibrary::new_gd();
        for (name, length, mode) in [
            ("idle", 1.0, LoopMode::LINEAR),
            ("walk", 0.5, LoopMode::NONE),
            ("stroll", 0.5, LoopMode::LINEAR),
            ("breathe", 0.25, LoopMode::PINGPONG),
        ] {
            library.add_animation(name, &clip(length, mode));
        }
        let mut player = AnimationPlayer::new_alloc();
        player.set_name("Player");
        player.add_animation_library("", &library);
        hero.add_child(&player);
        for name in ["back_step", "wound_step", "around_step", "turn_step"] {
            let heard = self.base().callable(name);
            hero.connect(name, &heard);
        }
        self.base_mut().add_child(&hero);
        self.hero = Some(hero);
        Some(())
    }
}

#[godot_api]
impl INode for ReverseInspector {
    fn process(&mut self, _delta: f64) {
        self.frame += 1;
        if self.frame == 1 {
            if self.make().is_none() {
                say(&["MISSING the class"]);
            }
            return;
        }
        let Some(mut hero) = self.hero.clone() else {
            return;
        };
        let tree = hero.get_node_as::<AnimationTree>("AnimationTree");
        let playback = tree.get("parameters/playback");
        let playback = playback.to::<Gd<AnimationNodeStateMachinePlayback>>();
        let now = GString::from(&playback.get_current_node());
        if now != self.state {
            let frame = self.frame.to_string();
            say(&["SWITCH", &frame, &self.state.to_string(), &now.to_string()]);
            self.state = now;
        }
        let body = hero.get_node_as::<Node2D>("Body").get_position().x;
        say(&["AT", &self.frame.to_string(), &body.to_string()]);
        let mut set = |name: &str, value: Variant| hero.set(name, &value);
        match self.frame {
            10 => set("backed", true.to_variant()),
            11 => set("backed", false.to_variant()),
            60 => set("wound", true.to_variant()),
            61 => set("wound", false.to_variant()),
            100 => {
                set("rate", (-1.0).to_variant());
                set("around", true.to_variant());
            }
            220 => set("around", false.to_variant()),
            240 => set("turned", true.to_variant()),
            360 => set("turned", false.to_variant()),
            380 => self.base().get_tree().quit(),
            _ => {}
        }
    }
}
"#;

fn float(value: f64) -> Made<Float> {
    Ok(Float::new(value).ok_or("not finite")?)
}

fn export(fixture: &mut Fixture, class: SymbolId, name: &str, start: Literal) -> Outcome {
    let ty = match start {
        Literal::Float(_) => DataType::Float,
        _ => DataType::Boolean,
    };
    let id = fixture.member(class, name, ty, start)?;
    let export = Some(Box::new(Exported::named(name)));
    fixture.commit(&Refactor::SetExport { id, export })?;
    Ok(())
}

fn join(
    fixture: &mut Fixture,
    id: SymbolId,
    (from, to): (PartId, PartId),
    when: AnimationCondition,
) -> Outcome {
    let draft = TransitionDraft {
        from,
        to,
        fade: Float::ZERO,
        priority: 0,
        when: vec![when],
    };
    edit(fixture, id, AnimationEdit::AddTransition(draft))?;
    Ok(())
}

/// The machine of `STATES`: the states of a fixed speed below zero leave at
/// their end, the others when their flag is false; `rate` moves the last two.
fn wound(fixture: &mut Fixture) -> Made<SymbolId> {
    let class = fixture.class("Hero")?;
    for (.., flag, signal) in STATES {
        export(fixture, class, flag, Literal::Boolean(false))?;
        fixture.signal(class, signal, Vec::new())?;
    }
    export(fixture, class, "rate", Literal::Float(Float::ONE))?;
    let id = fixture.declare(&Refactor::CreateAnimation)?;
    let idle = machine(fixture, id)?.entry;
    let clip = AnimationEdit::SetClip {
        state: idle,
        clip: "idle".into(),
    };
    edit(fixture, id, clip)?;
    let bound = AnimationEdit::Bind {
        class: Some(class),
        player: "Player".into(),
    };
    edit(fixture, id, bound)?;
    let what = AnimationEdit::AddParameter {
        name: "rate".into(),
        start: ParameterValue::Number(Float::ONE),
    };
    let rate = made(fixture, id, what)?;
    for (name, clip, speed, flag, signal) in STATES {
        let what = AnimationEdit::AddState {
            name: name.into(),
            clip: clip.into(),
        };
        let state = made(fixture, id, what)?;
        let parameter = AnimationEdit::AddParameter {
            name: flag.into(),
            start: ParameterValue::Flag(false),
        };
        let parameter = made(fixture, id, parameter)?;
        let what = AnimationEdit::SetSpeed {
            state,
            speed: float(speed)?,
            parameter: (speed > 0.0).then_some(rate),
        };
        edit(fixture, id, what)?;
        let add = AnimationEdit::AddNotify {
            part: state,
            clip: clip.into(),
            name: signal.into(),
        };
        let notify = made(fixture, id, add)?;
        let at = AnimationEdit::SetNotify {
            notify,
            clip: clip.into(),
            name: signal.into(),
            time: float(0.125)?,
        };
        edit(fixture, id, at)?;
        let set = AnimationCondition::Parameter(parameter);
        join(fixture, id, (idle, state), set)?;
        let back = if speed < 0.0 {
            AnimationCondition::AtEnd
        } else {
            AnimationCondition::Not(parameter)
        };
        join(fixture, id, (state, idle), back)?;
    }
    Ok(id)
}

/// The frames at which `name` was told.
fn told(said: &str, name: &str) -> Vec<i64> {
    let start = ["TOLD ", name, " "].concat();
    let lines = said.lines().filter_map(|line| line.strip_prefix(&start));
    lines.filter_map(|line| line.trim().parse().ok()).collect()
}

/// Where the body was at `frame`.
fn body(said: &str, frame: i64) -> Made<f64> {
    let start = ["AT ", &frame.to_string(), " "].concat();
    let line = said.lines().find_map(|line| line.strip_prefix(&start));
    Ok(line.ok_or("not watched")?.trim().parse()?)
}

/// When `name` was entered and left, the first time.
fn visit(said: &str, name: &str) -> Made<(i64, i64)> {
    let taken = switches(said);
    let at = taken.iter().position(|(_, to)| to == name);
    let at = at.ok_or_else(|| ["never ", name, "\n", said].concat())?;
    let entered = taken.get(at).ok_or("no switch")?.0;
    let left = taken
        .get(at + 1)
        .ok_or_else(|| ["stuck in ", name, "\n", said].concat())?
        .0;
    Ok((entered, left))
}

#[test]
fn speeds_below_zero_play_backwards_and_tell_what_they_pass() -> Outcome {
    let engine = catalog::catalog()?;
    let mut fixture = Fixture::new(0x3db0)?;
    let id = wound(&mut fixture)?;
    let model = machine(&fixture, id)?;
    assert!(model.faults().is_empty(), "{:?}", model.faults());

    let input = Input::capture(&fixture.authoring, |_| None)?;
    let generated = compile(&input.against(Some(&engine)))?;
    let made = with_inspector(generated, INSPECTOR)?;
    let made = project(&made, "game-project-animation-reverse", "ReverseInspector")?;
    let said = ran(&made)?;
    assert!(!said.contains("ERROR"), "{said}");

    // Half a second of clip backwards: from its end to its start.
    let (entered, left) = visit(&said, "Back")?;
    assert!(
        (29..=32).contains(&(left - entered)),
        "{entered} {left}\n{said}"
    );
    let early = body(&said, entered + 3)?;
    let late = body(&said, entered + 20)?;
    assert!(early > 24.0 && late < 12.0, "{early} {late}\n{said}");
    let back = told(&said, "back_step");
    assert_eq!(back.len(), 1, "{said}");
    let after = back.first().ok_or("not told")? - entered;
    assert!((20..=25).contains(&after), "{after}\n{said}");

    // A looping clip at twice the speed backwards also has an end to leave at.
    let (entered, left) = visit(&said, "Wound")?;
    assert!(
        (14..=17).contains(&(left - entered)),
        "{entered} {left}\n{said}"
    );
    assert_eq!(told(&said, "wound_step").len(), 1, "{said}");

    // A parameter below zero turns it around: once for each lap, half a second
    // apart.
    let (entered, _) = visit(&said, "Around")?;
    let early = body(&said, entered + 3)?;
    let late = body(&said, entered + 20)?;
    assert!(early > late && late > 0.0, "{early} {late}\n{said}");
    let around = told(&said, "around_step");
    assert_eq!(around.len(), 4, "{said}");
    let apart = |held: &[i64]| {
        let pairs = held.iter().zip(held.iter().skip(1));
        pairs.map(|(first, next)| next - first).collect::<Vec<_>>()
    };
    let laps = apart(&around);
    assert!(laps.iter().all(|held| (29..=31).contains(held)), "{said}");

    // There and back: each way passes it once, a quarter of a second apart.
    let turned = told(&said, "turn_step");
    assert!((7..=9).contains(&turned.len()), "{turned:?}\n{said}");
    let ways = apart(&turned);
    assert!(ways.iter().all(|held| (14..=16).contains(held)), "{said}");
    Ok(())
}
