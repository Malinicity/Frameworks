//! Notifies and curves in a running game: each crossing is told once through loops, a step longer
//! than the clip, blend spaces, a ping-pong layer and states left, interrupted and entered again;
//! the curves follow the weights the engine plays with; the author's clips are not touched.

use super::{edit, made, project, ran, with_inspector};
use crate::catalog;
use crate::support::{Fixture, Made, Outcome};
use compiler::{Input, compile};
use visual::authoring::Refactor;
use visual::graph::{DataType, Float, Kind, Literal, Pin, Refer, SymbolId};
use visual::semantic::{
    AnimationCondition, AnimationEdit, AnimationMotion, BlendAxes, BlendPoint, BlendSpace,
    CurveKey, Exported, LayerWeight, ParameterValue, PartId, TransitionDraft,
};

const FLAGS: [&str; 3] = ["moving", "back", "attack"];
const NUMBERS: [&str; 2] = ["speed", "breath"];

fn exported(fixture: &mut Fixture, class: SymbolId, name: &str, ty: DataType) -> Made<SymbolId> {
    let id = fixture.member(class, name, ty, Literal::default_of(ty))?;
    let export = Some(Box::new(Exported::named(name)));
    fixture.commit(&Refactor::SetExport { id, export })?;
    Ok(id)
}

fn float(held: f64) -> Made<Float> {
    Ok(Float::new(held).ok_or("not finite")?)
}

fn notify(
    fixture: &mut Fixture,
    id: SymbolId,
    part: PartId,
    (clip, name, time): (&str, &str, f64),
) -> Outcome {
    let what = AnimationEdit::AddNotify {
        part,
        clip: clip.into(),
        name: name.into(),
    };
    let notify = made(fixture, id, what)?;
    // A new one is at the start of the first clip, which some already want.
    if time == 0.0 {
        return Ok(());
    }
    let what = AnimationEdit::SetNotify {
        notify,
        clip: clip.into(),
        name: name.into(),
        time: float(time)?,
    };
    edit(fixture, id, what)?;
    Ok(())
}

fn curve(
    fixture: &mut Fixture,
    id: SymbolId,
    part: PartId,
    (clip, name, keys): (&str, &str, &[(f64, f64)]),
) -> Outcome {
    let what = AnimationEdit::AddCurve {
        part,
        clip: clip.into(),
        name: name.into(),
    };
    let curve = made(fixture, id, what)?;
    let keys = keys.iter().map(|(time, value)| {
        Ok(CurveKey {
            time: float(*time)?,
            value: float(*value)?,
        })
    });
    let what = AnimationEdit::SetCurve {
        curve,
        clip: clip.into(),
        name: name.into(),
        keys: keys.collect::<Made<_>>()?,
    };
    edit(fixture, id, what)?;
    Ok(())
}

/// `Hero`, which counts the steps it hears in a variable.
fn class(fixture: &mut Fixture) -> Made<SymbolId> {
    let class = fixture.class("Hero")?;
    for name in FLAGS {
        exported(fixture, class, name, DataType::Boolean)?;
    }
    for name in NUMBERS.into_iter().chain(["glow", "hum"]) {
        exported(fixture, class, name, DataType::Float)?;
    }
    let steps = exported(fixture, class, "steps", DataType::Integer)?;
    for name in ["began", "run_step", "puff", "swing"] {
        fixture.signal(class, name, Vec::new())?;
    }
    let step = fixture.signal(class, "step", Vec::new())?;
    let body = fixture.method(class, "count", Vec::new(), Vec::new())?;
    let graph = body.graph;
    let handler = fixture.place_in(graph, Kind::Handler(step))?;
    let own = fixture.place_in(graph, Kind::Refer(Refer::Itself(class)))?;
    let get = fixture.place_in(graph, Kind::Get(steps))?;
    let set = fixture.place_in(graph, Kind::Set(steps))?;
    let one = fixture.literal_in(graph, Literal::Integer(1))?;
    let sum = fixture.place_in(graph, Kind::AddInteger)?;
    fixture.connect_in(graph, (own, Pin::Value), (get, Pin::Target))?;
    fixture.connect_in(graph, (own, Pin::Value), (set, Pin::Target))?;
    fixture.connect_in(graph, (get, Pin::Value), (sum, Pin::Left))?;
    fixture.connect_in(graph, (one, Pin::Value), (sum, Pin::Right))?;
    fixture.connect_in(graph, (sum, Pin::Result), (set, Pin::Value))?;
    fixture.connect_in(graph, (handler, Pin::Next), (set, Pin::Enter))?;
    Ok(class)
}

fn hero(fixture: &mut Fixture) -> Outcome {
    let class = class(fixture)?;
    let id = fixture.declare(&Refactor::CreateAnimation)?;
    let held = fixture.authoring.symbols().content(id);
    let idle = held
        .and_then(|held| held.animation())
        .ok_or("no animation")?
        .entry;
    let mut flags = Vec::new();
    for name in FLAGS {
        let what = AnimationEdit::AddParameter {
            name: name.into(),
            start: ParameterValue::Flag(false),
        };
        flags.push(made(fixture, id, what)?);
    }
    let mut numbers = Vec::new();
    for name in NUMBERS {
        let what = AnimationEdit::AddParameter {
            name: name.into(),
            start: ParameterValue::Number(Float::ZERO),
        };
        numbers.push(made(fixture, id, what)?);
    }
    let what = AnimationEdit::SetClip {
        state: idle,
        clip: "idle".into(),
    };
    edit(fixture, id, what)?;
    let mut states = Vec::new();
    for (name, clip) in [("Move", "walk"), ("Hit", "hit")] {
        let what = AnimationEdit::AddState {
            name: name.into(),
            clip: clip.into(),
        };
        states.push(made(fixture, id, what)?);
    }
    let [moving, back, attack] = flags[..] else {
        return Err("three flags".into());
    };
    let [speed, breath] = numbers[..] else {
        return Err("two numbers".into());
    };
    let [walk, hit] = states[..] else {
        return Err("two states".into());
    };
    let point = |clip: &str, x: f64| -> Made<BlendPoint> {
        Ok(BlendPoint {
            clip: clip.into(),
            x: float(x)?,
            y: Float::ZERO,
            bound: [None; 2],
        })
    };
    let space = BlendSpace::new(
        BlendAxes::One(Some(speed)),
        Vec::from([point("walk", 0.0)?, point("run", 1.0)?]),
    );
    let what = AnimationEdit::SetMotion {
        part: walk,
        motion: AnimationMotion::Space(space),
    };
    edit(fixture, id, what)?;
    for (from, to, flag, fade) in [
        (idle, walk, moving, 0.5),
        (walk, idle, back, 0.2),
        (idle, hit, attack, 0.0),
    ] {
        let draft = TransitionDraft {
            from,
            to,
            fade: float(fade)?,
            priority: 0,
            when: vec![AnimationCondition::Parameter(flag)],
        };
        edit(fixture, id, AnimationEdit::AddTransition(draft))?;
    }
    let what = AnimationEdit::AddLayer {
        name: "Breath".into(),
    };
    let layer = made(fixture, id, what)?;
    let what = AnimationEdit::SetMotion {
        part: layer,
        motion: AnimationMotion::Clip("breathe".into()),
    };
    edit(fixture, id, what)?;
    let what = AnimationEdit::SetLayer {
        layer,
        name: "Breath".into(),
        additive: true,
        weight: LayerWeight::Parameter(breath),
        tracks: Vec::from(["Chest:position".into()]),
    };
    edit(fixture, id, what)?;

    notify(fixture, id, walk, ("walk", "began", 0.0))?;
    notify(fixture, id, walk, ("walk", "step", 0.75))?;
    notify(fixture, id, walk, ("walk", "step", 0.25))?;
    notify(fixture, id, walk, ("run", "run_step", 0.5))?;
    notify(fixture, id, hit, ("hit", "swing", 0.25))?;
    notify(fixture, id, hit, ("hit", "swing", 0.5))?;
    notify(fixture, id, layer, ("breathe", "puff", 0.25))?;
    curve(fixture, id, idle, ("idle", "glow", &[(0.0, 1.0)]))?;
    curve(fixture, id, walk, ("walk", "glow", &[(0.0, 3.0)]))?;
    curve(fixture, id, walk, ("run", "glow", &[(0.0, 5.0)]))?;
    curve(
        fixture,
        id,
        hit,
        ("hit", "glow", &[(0.0, 0.0), (0.5, 10.0)]),
    )?;
    curve(fixture, id, layer, ("breathe", "hum", &[(0.0, 2.0)]))?;
    let bound = AnimationEdit::Bind {
        class: Some(class),
        player: "Player".into(),
    };
    edit(fixture, id, bound)?;
    Ok(())
}

const INSPECTOR: &str = r#"//! Drives the hero and says what it hears and reads.
use godot::classes::animation::{LoopMode, TrackType};
use godot::classes::{
    Animation, AnimationLibrary, AnimationPlayer, ClassDb, Engine, INode, Node, Node2D,
};
use godot::prelude::*;

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct MarkInspector {
    base: Base<Node>,
    frame: i64,
    hero: Option<Gd<Node>>,
}

fn clip(part: &str, length: f64, mode: LoopMode) -> Gd<Animation> {
    let mut held = Animation::new_gd();
    held.set_length(length);
    held.set_loop_mode(mode);
    let track = held.add_track(TrackType::VALUE);
    held.track_set_path(track, &[part, ":position"].concat());
    held.track_insert_key(track, 0.0, &Vector2::ZERO.to_variant());
    held
}

fn made() -> Option<Gd<Node>> {
    let held = ClassDb::singleton().instantiate("Hero");
    let mut hero = held.try_to::<Gd<Node>>().ok()?;
    for name in ["Body", "Chest"] {
        let mut part = Node2D::new_alloc();
        part.set_name(name);
        hero.add_child(&part);
    }
    let mut library = AnimationLibrary::new_gd();
    for (name, part, length, mode) in [
        ("idle", "Body", 1.0, LoopMode::LINEAR),
        ("walk", "Body", 1.0, LoopMode::LINEAR),
        ("run", "Body", 1.0, LoopMode::LINEAR),
        ("hit", "Body", 0.5, LoopMode::NONE),
        ("breathe", "Chest", 0.5, LoopMode::PINGPONG),
    ] {
        library.add_animation(name, &clip(part, length, mode));
    }
    let mut held = AnimationPlayer::new_alloc();
    held.set_name("Player");
    held.add_animation_library("", &library);
    hero.add_child(&held);
    Some(hero)
}

#[godot_api]
impl MarkInspector {
    #[func]
    fn began(&self) {
        self.told("began");
    }

    #[func]
    fn step(&self) {
        self.told("step");
    }

    #[func]
    fn run_step(&self) {
        self.told("run_step");
    }

    #[func]
    fn puff(&self) {
        self.told("puff");
    }

    #[func]
    fn swing(&self) {
        self.told("swing");
    }
}

impl MarkInspector {
    fn told(&self, name: &str) {
        let line = ["TOLD ", name, " ", &self.frame.to_string()].concat();
        godot::global::print(&[line.to_variant()]);
    }

    fn start(&mut self) {
        let Some(mut hero) = made() else {
            godot::global::print(&["MISSING the class".to_variant()]);
            return;
        };
        for name in ["began", "step", "run_step", "puff", "swing"] {
            let heard = self.base().callable(name);
            hero.connect(name, &heard);
        }
        self.base_mut().add_child(&hero);
        self.hero = Some(hero);
        self.refused();
    }

    /// A player that already holds the library of the copies: the set-up gives
    /// up once its nodes are under the instance, and says what stayed there.
    fn refused(&mut self) {
        let Some(hero) = made() else {
            return;
        };
        let mut player = hero.get_node_as::<AnimationPlayer>("Player");
        player.add_animation_library("animation_values", &AnimationLibrary::new_gd());
        self.base_mut().add_child(&hero);
        let mut line = String::from("KEPT");
        for held in hero.get_children().iter_shared() {
            line.push(' ');
            line.push_str(&held.get_name().to_string());
        }
        godot::global::print(&[line.to_variant()]);
        hero.free();
    }
}

#[godot_api]
impl INode for MarkInspector {
    fn process(&mut self, _delta: f64) {
        self.frame += 1;
        if self.frame == 1 {
            self.start();
            return;
        }
        let Some(mut hero) = self.hero.clone() else {
            return;
        };
        let glow = hero.get("glow").to::<f64>().to_string();
        let hum = hero.get("hum").to::<f64>().to_string();
        let steps = hero.get("steps").to::<i64>().to_string();
        let frame = self.frame.to_string();
        let line = ["AT ", &frame, " ", &glow, " ", &hum, " ", &steps].concat();
        godot::global::print(&[line.to_variant()]);
        let mut set = |name: &str, held: Variant| hero.set(name, &held);
        match self.frame {
            10 => set("moving", true.to_variant()),
            // One step of two and a half seconds.
            130 => Engine::singleton().set_time_scale(150.0),
            131 => Engine::singleton().set_time_scale(1.0),
            150 => set("speed", 0.5.to_variant()),
            210 => set("speed", 1.0.to_variant()),
            270 => set("breath", 1.0.to_variant()),
            390 => set("breath", 0.0.to_variant()),
            400 => {
                set("moving", false.to_variant());
                set("speed", 0.0.to_variant());
                set("back", true.to_variant());
            }
            430 => set("back", false.to_variant()),
            440 => set("moving", true.to_variant()),
            // Back while the crossfade into Move is still going.
            446 => {
                set("moving", false.to_variant());
                set("back", true.to_variant());
            }
            480 => {
                set("back", false.to_variant());
                set("attack", true.to_variant());
            }
            560 => {
                let player = hero.get_node_as::<AnimationPlayer>("Player");
                if let Some(walk) = player.get_animation("walk") {
                    let line = ["TRACKS ", &walk.get_track_count().to_string()].concat();
                    godot::global::print(&[line.to_variant()]);
                }
                self.base().get_tree().quit();
            }
            _ => {}
        }
    }
}
"#;

/// The frames at which `name` was told.
fn told(said: &str, name: &str) -> Vec<i64> {
    let start = ["TOLD ", name, " "].concat();
    let lines = said.lines().filter_map(|line| line.strip_prefix(&start));
    lines.filter_map(|line| line.trim().parse().ok()).collect()
}

/// Glow, hum and the steps counted at `frame`.
fn at(said: &str, frame: i64) -> Made<[f64; 3]> {
    let start = ["AT ", &frame.to_string(), " "].concat();
    let line = said.lines().find_map(|line| line.strip_prefix(&start));
    let line = line.ok_or_else(|| ["not watched\n", said].concat())?;
    let values: Vec<f64> = line
        .split_whitespace()
        .map(str::parse)
        .collect::<Result<_, _>>()?;
    Ok(values.try_into().map_err(|_| "not three values")?)
}

fn between(frames: &[i64], from: i64, to: i64) -> Vec<i64> {
    let held = frames.iter().copied();
    held.filter(|frame| (from..=to).contains(frame)).collect()
}

#[test]
fn notifies_are_told_once_per_crossing_and_curves_follow_the_weights() -> Outcome {
    let engine = catalog::catalog()?;
    let mut fixture = Fixture::new(0x3da3)?;
    hero(&mut fixture)?;
    let input = Input::capture(&fixture.authoring, |_| None)?;
    let made = with_inspector(compile(&input.against(Some(&engine)))?, INSPECTOR)?;
    let made = project(&made, "game-project-animation-marks", "MarkInspector")?;
    let said = ran(&made)?;
    // The only errors are those of the set-up that is refused, which leaves
    // none of its nodes behind.
    let lost = "The libraries of the AnimationPlayer could not be given to the tree.";
    assert_eq!(said.matches("ERROR").count(), 2, "{said}");
    assert!(said.contains(lost), "{said}");
    assert!(
        said.lines().any(|line| line == "KEPT Body Chest Player"),
        "{said}"
    );
    let [began, step, run, puff, swing] =
        ["began", "step", "run_step", "puff", "swing"].map(|name| told(&said, name));

    // Entered once at the start of its clip, then two steps in each second of it.
    let entered = *began.first().ok_or_else(|| said.clone())?;
    assert!((11..=14).contains(&entered), "{said}");
    let walked: Vec<i64> = between(&step, 0, 128)
        .iter()
        .map(|frame| frame - entered)
        .collect();
    assert_eq!(walked.len(), 4, "{said}");
    let due = walked.iter().zip([15, 45, 75, 105]);
    assert!(
        due.into_iter().all(|(seen, due)| (seen - due).abs() <= 1),
        "{said}"
    );
    assert!(between(&run, 0, 148).is_empty(), "{said}");

    // The long step passes five steps and the start two or three times.
    let long = |frames: &[i64]| between(frames, 131, 133).len();
    assert_eq!(long(&step), 5, "{said}");
    assert!((2..=3).contains(&long(&began)), "{said}");

    // Both points of the space tell their own while both are seen, then only one.
    assert!(!between(&step, 152, 209).is_empty(), "{said}");
    assert!(!between(&run, 152, 209).is_empty(), "{said}");
    assert!(between(&step, 213, 398).is_empty(), "{said}");
    assert_eq!(between(&run, 213, 398).len(), 3, "{said}");

    // A ping-pong layer passes its middle twice a second, and only while seen.
    assert!(between(&puff, 0, 270).is_empty(), "{said}");
    assert!((3..=5).contains(&between(&puff, 271, 391).len()), "{said}");
    assert!(between(&puff, 393, 600).is_empty(), "{said}");

    // Left, entered again and left in mid crossfade: nothing once it no longer plays.
    for frames in [&began, &step, &run] {
        assert!(between(frames, 416, 440).is_empty(), "{said}");
        assert!(between(frames, 461, 600).is_empty(), "{said}");
    }
    assert_eq!(between(&began, 441, 446).len(), 1, "{said}");
    assert_eq!(between(&began, 399, 460).len(), 1, "{said}");

    // The clip that ends tells each mark once, and stays at its end.
    assert_eq!(swing.len(), 2, "{said}");

    let near = |seen: f64, wanted: f64| (seen - wanted).abs() < 0.01;
    let glow = |frame: i64| at(&said, frame).map(|[glow, ..]| glow);
    assert!(near(glow(8)?, 1.0), "{said}");
    assert!((1.2..2.8).contains(&glow(27)?), "{said}");
    for (frame, wanted) in [(100, 3.0), (200, 4.0), (260, 5.0), (550, 10.0)] {
        assert!(near(glow(frame)?, wanted), "frame {frame}: {said}");
    }
    assert!(near(at(&said, 100)?[1], 0.0), "{said}");
    assert!(near(at(&said, 330)?[1], 2.0), "{said}");
    // The graph heard every step.
    let [.., counted] = at(&said, 559)?;
    assert!(near(counted, step.len() as f64), "{said}");
    assert!(said.contains("TRACKS 1"), "{said}");
    Ok(())
}
