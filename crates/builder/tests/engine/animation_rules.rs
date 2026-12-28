//! Comparisons of numbers and state aliases in a running game: which state the engine takes
//! against the winner the model states from the same values.

use super::{edit, machine, made, project, ran, switches, with_inspector};
use crate::catalog;
use crate::support::{Fixture, Made, Outcome};
use compiler::{Input, compile};
use visual::authoring::Refactor;
use visual::graph::{DataType, Float, Literal, SymbolId};
use visual::semantic::{
    AnimationCondition, AnimationEdit, Comparison, Exported, ParameterValue, PartId, StateAlias,
    TransitionDraft,
};

/// `Hero` with the number `speed` and the flag `attack`.
fn hero(fixture: &mut Fixture) -> Made<SymbolId> {
    let class = fixture.class("Hero")?;
    for (name, ty, start) in [
        ("speed", DataType::Float, Literal::Float(Float::ZERO)),
        ("attack", DataType::Boolean, Literal::Boolean(false)),
    ] {
        let id = fixture.member(class, name, ty, start)?;
        let export = Some(Box::new(Exported::named(name)));
        fixture.commit(&Refactor::SetExport { id, export })?;
    }
    Ok(class)
}

struct States {
    id: SymbolId,
    speed: PartId,
    attack: PartId,
}

/// Idle, Walk, Run and Hit, with `Moving` for walk and run and `Any` for every state.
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
    let (walk, run, hit) = (add("Walk")?, add("Run")?, add("Hit")?);
    let mut alias = |name: &str, stands: StateAlias| {
        let what = AnimationEdit::AddAlias { name: name.into() };
        let state = made(fixture, id, what)?;
        let what = AnimationEdit::SetAlias {
            state,
            alias: stands,
        };
        edit(fixture, id, what)?;
        Made::Ok(state)
    };
    let moving = alias("Moving", StateAlias::Of(vec![walk, run]))?;
    let any = alias("Any", StateAlias::Every)?;
    let mut parameter = |name: &str, start| {
        let what = AnimationEdit::AddParameter {
            name: name.into(),
            start,
        };
        made(fixture, id, what)
    };
    let speed = parameter("speed", ParameterValue::Number(Float::ZERO))?;
    let attack = parameter("attack", ParameterValue::Flag(false))?;
    let compares = |comparison, against: f64| {
        Float::new(against).map(|against| AnimationCondition::Compare {
            parameter: speed,
            comparison,
            against,
        })
    };
    for (from, to, condition) in [
        (idle, walk, compares(Comparison::Greater, 0.5)),
        (walk, run, compares(Comparison::AtLeast, 5.0)),
        (run, walk, compares(Comparison::Equal, 3.0)),
        (moving, idle, compares(Comparison::AtMost, 0.5)),
        (any, hit, Some(AnimationCondition::Parameter(attack))),
        (hit, idle, Some(AnimationCondition::AtEnd)),
    ] {
        let draft = TransitionDraft {
            from,
            to,
            fade: Float::new(0.2).ok_or("not finite")?,
            priority: 0,
            when: vec![condition.ok_or("not finite")?],
        };
        made(fixture, id, AnimationEdit::AddTransition(draft))?;
    }
    let bound = AnimationEdit::Bind {
        class: Some(class),
        player: "Player".into(),
    };
    edit(fixture, id, bound)?;
    Ok(States { id, speed, attack })
}

const INSPECTOR: &str = r#"//! Sets the numbers of the generated class and says where its tree is.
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

fn clip(length: f64, mode: LoopMode) -> Gd<Animation> {
    let mut held = Animation::new_gd();
    held.add_track(TrackType::VALUE);
    held.track_set_path(0, "Body:position");
    held.track_insert_key(0, 0.0, &Vector2::ZERO.to_variant());
    held.set_length(length);
    held.set_loop_mode(mode);
    held
}

fn made() -> Option<Gd<Node>> {
    let held = ClassDb::singleton().instantiate("Hero");
    let mut hero = held.try_to::<Gd<Node>>().ok()?;
    let mut body = Node2D::new_alloc();
    body.set_name("Body");
    hero.add_child(&body);
    let mut library = AnimationLibrary::new_gd();
    for (name, length, mode) in [
        ("idle", 1.0, LoopMode::LINEAR),
        ("walk", 1.0, LoopMode::LINEAR),
        ("run", 1.0, LoopMode::LINEAR),
        ("hit", 0.5, LoopMode::NONE),
    ] {
        library.add_animation(name, &clip(length, mode));
    }
    let mut held = AnimationPlayer::new_alloc();
    held.set_name("Player");
    held.add_animation_library("", &library);
    hero.add_child(&held);
    Some(hero)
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
            let Some(hero) = made() else {
                say(&["MISSING the class"]);
                return;
            };
            self.base_mut().add_child(&hero);
            self.hero = Some(hero);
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
        let mut speed = |held: f64| hero.set("speed", &held.to_variant());
        match self.frame {
            10 => speed(1.0),
            40 => speed(6.0),
            70 => speed(3.0),
            100 => speed(0.0),
            130 => speed(7.0),
            170 => speed(0.0),
            200 => hero.set("attack", &true.to_variant()),
            203 => hero.set("attack", &false.to_variant()),
            260 => speed(1.0),
            290 => hero.set("attack", &true.to_variant()),
            293 => hero.set("attack", &false.to_variant()),
            360 => self.base().get_tree().quit(),
            _ => {}
        }
    }
}
"#;

#[test]
fn compared_numbers_and_aliases_move_the_engine_as_the_model_says() -> Outcome {
    let engine = catalog::catalog()?;
    let mut fixture = Fixture::new(0x3da7)?;
    let class = hero(&mut fixture)?;
    let held = states(&mut fixture, class)?;
    let model = machine(&fixture, held.id)?;
    assert!(model.faults().is_empty(), "{:?}", model.faults());

    // The path the model takes through the values the inspector sets.
    let named = |id: PartId| model.state(id).map(|state| String::from(&*state.name));
    let mut at = model.entry;
    let mut expected = vec![named(at).ok_or("no entry")?];
    for (speed, attack, ended) in [
        (1.0, false, false),
        (6.0, false, false),
        (3.0, false, false),
        (0.0, false, false),
        (7.0, false, false),
        (7.0, false, false),
        (0.0, false, false),
        (0.0, true, false),
        (0.0, false, true),
        (1.0, false, false),
        (1.0, true, false),
        (1.0, false, true),
        (1.0, false, false),
    ] {
        let given = |id| {
            if id == held.speed {
                Float::new(speed).map(ParameterValue::Number)
            } else {
                Some(ParameterValue::Flag(attack && id == held.attack))
            }
        };
        let taken = model.winner(at, given, ended);
        at = taken.ok_or("the model takes nothing somewhere")?.to;
        expected.push(named(at).ok_or("no state")?);
    }

    let input = Input::capture(&fixture.authoring, |_| None)?;
    let made = with_inspector(compile(&input.against(Some(&engine)))?, INSPECTOR)?;
    let made = project(&made, "game-project-animation-rules", "AnimationInspector")?;
    let said = ran(&made)?;

    let taken = switches(&said);
    let names: Vec<&str> = taken.iter().map(|(_, to)| to.as_str()).collect();
    assert_eq!(names, expected, "{said}");
    // A comparison is heard at the step its number is set, seen here one later.
    let frames: Vec<i64> = taken.iter().map(|(frame, _)| *frame).collect();
    for set in [10, 40, 70, 100, 130, 170, 200, 260, 290] {
        assert!(frames.contains(&(set + 1)), "{set}\n{said}");
    }
    assert_eq!(said.matches("ERROR").count(), 0, "{said}");
    Ok(())
}
