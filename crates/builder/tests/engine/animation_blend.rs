//! Blend spaces, layers and root motion in a running game: the engine mixes the clips by the
//! float variables of the class, a filtered layer touches only its tracks, and the class reads the
//! movement of the root track in its variables.

use super::{edit, made, project, ran, with_inspector};
use crate::catalog;
use crate::support::{Fixture, Made, Outcome};
use compiler::{Input, compile};
use visual::authoring::Refactor;
use visual::graph::{Builtin, DataType, Float, Literal, SymbolId};
use visual::semantic::{
    AnimationEdit, AnimationMotion, BlendAxes, BlendPoint, BlendSpace, BlendSync, Exported,
    LayerWeight, ParameterValue, PartId, RootMotion,
};

const NUMBERS: [&str; 4] = ["speed", "aim", "lean", "side"];

fn exported(fixture: &mut Fixture, class: SymbolId, name: &str, ty: DataType) -> Outcome {
    let id = fixture.member(class, name, ty, Literal::default_of(ty))?;
    let export = Some(Box::new(Exported::named(name)));
    fixture.commit(&Refactor::SetExport { id, export })?;
    Ok(())
}

fn point(clip: &str, x: f64, y: f64) -> Made<BlendPoint> {
    Ok(BlendPoint {
        clip: clip.into(),
        x: Float::new(x).ok_or("not finite")?,
        y: Float::new(y).ok_or("not finite")?,
        bound: [None; 2],
    })
}

fn played(fixture: &mut Fixture, id: SymbolId, part: PartId, motion: AnimationMotion) -> Outcome {
    edit(fixture, id, AnimationEdit::SetMotion { part, motion })?;
    Ok(())
}

fn layer(
    fixture: &mut Fixture,
    id: SymbolId,
    (name, additive): (&str, bool),
    (weight, track): (LayerWeight, &str),
) -> Made<PartId> {
    let what = AnimationEdit::AddLayer { name: name.into() };
    let layer = made(fixture, id, what)?;
    let what = AnimationEdit::SetLayer {
        layer,
        name: name.into(),
        additive,
        weight,
        tracks: Vec::from([track.into()]),
    };
    edit(fixture, id, what)?;
    Ok(layer)
}

/// `Hero`: one state mixing idle and run by `speed`, an arm replaced by `aim`, a head nudged by a
/// plane of `lean` and `side`, and the movement of `Root` given to `moved` and `turned`.
fn hero(fixture: &mut Fixture) -> Outcome {
    let class = fixture.class("Hero")?;
    for name in NUMBERS {
        exported(fixture, class, name, DataType::Float)?;
    }
    for (name, of) in [("moved", Builtin::Vector3), ("turned", Builtin::Quaternion)] {
        exported(fixture, class, name, DataType::Builtin(of))?;
    }
    let id = fixture.declare(&Refactor::CreateAnimation)?;
    let held = fixture.authoring.symbols().content(id);
    let held = held.and_then(|held| held.animation());
    let entry = held.ok_or("no animation")?.entry;
    let mut numbers = Vec::new();
    for name in NUMBERS {
        let what = AnimationEdit::AddParameter {
            name: name.into(),
            start: ParameterValue::Number(Float::ZERO),
        };
        numbers.push(made(fixture, id, what)?);
    }
    let [speed, aim, lean, side] = numbers[..] else {
        return Err("four numbers".into());
    };
    let mut line = BlendSpace::new(
        BlendAxes::One(Some(speed)),
        Vec::from([point("idle", 0.0, 0.0)?, point("run", 10.0, 0.0)?]),
    );
    line.sync = BlendSync::Independent;
    line.axis[0].smoothing = Float::new(0.02).ok_or("not finite")?;
    played(fixture, id, entry, AnimationMotion::Space(line))?;

    let weight = (LayerWeight::Parameter(aim), "Arm:position");
    let arm = layer(fixture, id, ("Arm", false), weight)?;
    played(fixture, id, arm, AnimationMotion::Clip("wave".into()))?;
    let what = AnimationEdit::TuneLayer {
        layer: arm,
        sync: true,
        branches: Vec::from(["Bones:Upper".into()]),
    };
    edit(fixture, id, what)?;
    let half = LayerWeight::Fixed(Float::new(0.5).ok_or("not finite")?);
    let head = layer(fixture, id, ("Head", true), (half, "Head:position"))?;
    let mut plane = BlendSpace::new(
        BlendAxes::Two([Some(lean), Some(side)]),
        Vec::from([
            point("still", 0.0, 0.0)?,
            point("right", 1.0, 0.0)?,
            point("up", 0.0, 1.0)?,
        ]),
    );
    plane.sync = BlendSync::Cyclic;
    plane.axis[0].smoothing = Float::new(0.03).ok_or("not finite")?;
    played(fixture, id, head, AnimationMotion::Space(plane))?;

    let root = RootMotion {
        track: "Root".into(),
        position: "moved".into(),
        rotation: "turned".into(),
    };
    edit(fixture, id, AnimationEdit::SetRootMotion(root))?;
    let bound = AnimationEdit::Bind {
        class: Some(class),
        player: "Player".into(),
    };
    edit(fixture, id, bound)?;
    Ok(())
}

const INSPECTOR: &str = r#"//! Sets the numbers of the hero and says where its parts are.
use godot::classes::animation::{LoopMode, TrackType};
use godot::classes::{
    Animation, AnimationLibrary, AnimationNodeBlendTree, AnimationNodeSync, AnimationPlayer,
    AnimationTree, ClassDb, INode, Node, Node2D, Node3D, Skeleton3D,
};
use godot::prelude::*;

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct BlendInspector {
    base: Base<Node>,
    frame: i64,
    hero: Option<Gd<Node>>,
}

/// A looping second that holds each of the three parts at a place.
fn clip(places: [(f32, f32); 3]) -> Gd<Animation> {
    let mut held = Animation::new_gd();
    held.set_length(1.0);
    held.set_loop_mode(LoopMode::LINEAR);
    for (track, (name, (x, y))) in ["Body", "Arm", "Head"].into_iter().zip(places).enumerate() {
        let track = track as i32;
        held.add_track(TrackType::VALUE);
        held.track_set_path(track, &[name, ":position"].concat());
        held.track_insert_key(track, 0.0, &Vector2::new(x, y).to_variant());
    }
    held
}

/// Give `held` a root that goes six units and turns a quarter in its second.
fn rooted(held: &mut Gd<Animation>, far: f32) {
    let moves = held.add_track(TrackType::POSITION_3D);
    held.track_set_path(moves, "Root");
    held.position_track_insert_key(moves, 0.0, Vector3::ZERO);
    held.position_track_insert_key(moves, 1.0, Vector3::new(far, 0.0, 0.0));
    let turns = held.add_track(TrackType::ROTATION_3D);
    held.track_set_path(turns, "Root");
    let angle = if far > 0.0 { std::f32::consts::FRAC_PI_2 } else { 0.0 };
    let quarter = Quaternion::from_axis_angle(Vector3::UP, angle);
    held.rotation_track_insert_key(turns, 0.0, Quaternion::IDENTITY);
    held.rotation_track_insert_key(turns, 1.0, quarter);
}

fn made() -> Option<Gd<Node>> {
    let held = ClassDb::singleton().instantiate("Hero");
    let mut hero = held.try_to::<Gd<Node>>().ok()?;
    for name in ["Body", "Arm", "Head"] {
        let mut part = Node2D::new_alloc();
        part.set_name(name);
        hero.add_child(&part);
    }
    let mut root = Node3D::new_alloc();
    root.set_name("Root");
    hero.add_child(&root);
    let mut library = AnimationLibrary::new_gd();
    let far = (500.0, 0.0);
    let none = (0.0, 0.0);
    let mut idle = clip([none, none, none]);
    rooted(&mut idle, 0.0);
    let mut run = clip([(20.0, 0.0), none, none]);
    rooted(&mut run, 6.0);
    library.add_animation("idle", &idle);
    library.add_animation("run", &run);
    library.add_animation("wave", &clip([far, (8.0, 0.0), none]));
    library.add_animation("still", &clip([far, none, none]));
    library.add_animation("right", &clip([far, none, (4.0, 0.0)]));
    library.add_animation("up", &clip([far, none, (0.0, 4.0)]));
    // A bone, its child and one beside them.
    let mut bones = Skeleton3D::new_alloc();
    bones.set_name("Bones");
    let upper = bones.add_bone("Upper");
    let hand = bones.add_bone("Hand");
    bones.set_bone_parent(hand, upper);
    bones.add_bone("Other");
    hero.add_child(&bones);
    let mut held = AnimationPlayer::new_alloc();
    held.set_name("Player");
    held.add_animation_library("", &library);
    hero.add_child(&held);
    Some(hero)
}

/// What the node of the arm layer filters, and whether it keeps time.
fn filtered(hero: &Gd<Node>) -> Option<Gd<AnimationNodeSync>> {
    let tree = hero.get_node_as::<AnimationTree>("AnimationTree");
    let root = tree.get_tree_root()?.try_cast::<AnimationNodeBlendTree>().ok()?;
    root.get_node("blend6")?.try_cast::<AnimationNodeSync>().ok()
}

impl BlendInspector {
    fn watch(&self, hero: &Gd<Node>) {
        let at = |name: &str| hero.get_node_as::<Node2D>(name).get_position();
        let moved = hero.get("moved").to::<Vector3>();
        let turned = hero.get("turned").to::<Quaternion>();
        let (head, root) = (at("Head"), hero.get_node_as::<Node3D>("Root").get_position());
        let values = [
            at("Body").x,
            at("Arm").x,
            head.x,
            head.y,
            moved.x,
            turned.y,
            root.x,
        ];
        let mut parts = Vec::from(["AT".to_string(), self.frame.to_string()]);
        parts.extend(values.iter().map(f32::to_string));
        godot::global::print(&[parts.join(" ").to_variant()]);
    }
}

fn spoil(hero: &Gd<Node>) {
    let mut tree = hero.get_node_as::<AnimationTree>("AnimationTree");
    for held in tree.get_property_list().iter_shared() {
        let Some(name) = held.get("name") else {
            continue;
        };
        let name = name.to::<GString>().to_string();
        if !name.ends_with("/blend_position") {
            continue;
        }
        if tree.get(name.as_str()).get_type() == VariantType::VECTOR2 {
            tree.set(name.as_str(), &Vector2::new(f32::NAN, f32::NAN).to_variant());
        } else {
            tree.set(name.as_str(), &f64::NAN.to_variant());
        }
    }
}

#[godot_api]
impl INode for BlendInspector {
    fn process(&mut self, _delta: f64) {
        self.frame += 1;
        if self.frame == 1 {
            let Some(hero) = made() else {
                godot::global::print(&["MISSING the class".to_variant()]);
                return;
            };
            self.base_mut().add_child(&hero);
            let tree = hero.has_node("AnimationTree").to_string();
            godot::global::print(&[["TREE ", &tree].concat().to_variant()]);
            if let Some(arm) = filtered(&hero) {
                let held = |bone: &str| arm.is_path_filtered(bone).to_string();
                let parts = [
                    "FILTER".to_string(),
                    held("Bones:Upper"),
                    held("Bones:Hand"),
                    held("Bones:Other"),
                    arm.is_using_sync().to_string(),
                ];
                godot::global::print(&[parts.join(" ").to_variant()]);
            }
            self.hero = Some(hero);
            return;
        }
        let Some(mut hero) = self.hero.clone() else {
            return;
        };
        self.watch(&hero);
        // A place of the tree without a number, as a bad value of the engine would leave
        // it: a smoothed space must come back from it.
        if self.frame == 145 {
            spoil(&hero);
        }
        let mut set =|name: &str, held: f64| hero.set(name, &held.to_variant());
        match self.frame {
            20 => set("speed", 10.0),
            40 => set("speed", 5.0),
            60 => set("aim", 1.0),
            80 => set("aim", 0.5),
            100 => set("lean", 1.0),
            120 => {
                set("lean", 0.0);
                set("side", 1.0);
            }
            140 => {
                set("side", 0.0);
                set("lean", 0.5);
            }
            160 => self.base().get_tree().quit(),
            _ => {}
        }
    }
}
"#;

/// Body, arm, head across and up, movement, turn and where the root is, at `frame`.
fn at(said: &str, frame: i64) -> Made<[f64; 7]> {
    let start = ["AT ", &frame.to_string(), " "].concat();
    let line = said.lines().find_map(|line| line.strip_prefix(&start));
    let line = line.ok_or_else(|| ["not watched\n", said].concat())?;
    let values: Vec<f64> = line
        .split_whitespace()
        .map(str::parse)
        .collect::<Result<_, _>>()?;
    Ok(values.try_into().map_err(|_| "not seven values")?)
}

#[test]
fn the_engine_blends_layers_and_hands_over_the_root_motion() -> Outcome {
    let engine = catalog::catalog()?;
    let mut fixture = Fixture::new(0x3da2)?;
    hero(&mut fixture)?;
    let input = Input::capture(&fixture.authoring, |_| None)?;
    let made = with_inspector(compile(&input.against(Some(&engine)))?, INSPECTOR)?;
    let made = project(&made, "game-project-animation-blend", "BlendInspector")?;
    let said = ran(&made)?;
    assert!(said.contains("TREE true"), "{said}");
    // The branch is the bone with its child, and not the one beside it.
    assert!(said.contains("FILTER true true false true"), "{said}");
    // A step or two after `lean` changes, a smoothed head is part of the way.
    let [_, _, across, ..] = at(&said, 102)?;
    assert!(across > 0.1 && across < 1.9, "{said}");
    assert_eq!(said.matches("ERROR").count(), 0, "{said}");

    let near = |seen: f64, wanted: f64| (seen - wanted).abs() < 0.01;
    let check = |frame: i64, wanted: [f64; 6]| -> Outcome {
        let [body, arm, across, up, moved, turned, root] = at(&said, frame)?;
        let seen = [body, arm, across, up, moved];
        let close = seen
            .iter()
            .zip(wanted)
            .all(|(seen, wanted)| near(*seen, wanted));
        // Half the sine of the angle of the step, about the vertical.
        let [.., turn] = wanted;
        let turns = near(turned, turn);
        // The root is taken out of the clips: nothing moves the node.
        assert!(close && turns && near(root, 0.0), "frame {frame}: {said}");
        Ok(())
    };
    // Running all the way, a step of a sixtieth goes 0.1 and turns 1.5 degrees.
    let full = (0.75_f64.to_radians()).sin();
    let half = (0.375_f64.to_radians()).sin();
    check(15, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0])?;
    check(35, [20.0, 0.0, 0.0, 0.0, 0.1, full])?;
    // Half way along the line, half the clips.
    check(55, [10.0, 0.0, 0.0, 0.0, 0.05, half])?;
    // The layer replaces the arm, and the body it also keys is not touched.
    check(75, [10.0, 8.0, 0.0, 0.0, 0.05, half])?;
    check(95, [10.0, 4.0, 0.0, 0.0, 0.05, half])?;
    // Added at half weight over what is below, from a plane of two numbers.
    check(115, [10.0, 4.0, 2.0, 0.0, 0.05, half])?;
    check(135, [10.0, 4.0, 0.0, 2.0, 0.05, half])?;
    check(155, [10.0, 4.0, 1.0, 0.0, 0.05, half])?;
    Ok(())
}
