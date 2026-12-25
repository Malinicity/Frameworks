//! The nodes that do a frequent job of a game, in a running game: finding
//! nodes, putting scenes in it, loading, moving bodies, rays and measures.

use crate::support::{Fixture, Made, Outcome};
use crate::wrap::Wrap;
use crate::{TURN, catalog, expect, launch, repository, run, store_of};
use builder::{Profile, install};
use compiler::{Input, compile};
use std::fs;
use std::sync::atomic::AtomicBool;
use visual::authoring::Refactor;
use visual::graph::{DataType, Kind, Literal, Pin, Service, Space, SymbolId};
use visual::semantic::Exported;

const FOE: &str = "[gd_scene format=3 uid=\"uid://foe1\"]\n\n[node name=\"Foe\" type=\"Foe\"]\n\n[node name=\"Eye\" type=\"Eye\" parent=\".\"]\n";
const OTHER: &str = "[gd_scene format=3]\n\n[node name=\"Other\" type=\"Node2D\"]\n";
const CURVE: &str =
    "[gd_resource type=\"Curve\" format=3]\n\n[resource]\nresource_name = \"ease\"\n";

fn stored(of: SymbolId, uid: &str, path: &str) -> Literal {
    Literal::Stored {
        of,
        uid: uid.into(),
        path: path.into(),
    }
}

#[test]
fn the_frequent_jobs_of_a_game_work_in_the_engine() -> Outcome {
    let engine = catalog::catalog()?;
    let mut fixture = Fixture::new(0x5e1)?;
    let taken = |fixture: &mut Fixture, name: &str| -> Made<SymbolId> {
        let offer = engine.offer_class(name).ok_or("no class")?;
        fixture.declare(&Refactor::Take(Box::new(offer)))
    };
    let body2 = taken(&mut fixture, "CharacterBody2D")?;
    let body3 = taken(&mut fixture, "CharacterBody3D")?;
    let node2 = taken(&mut fixture, "Node2D")?;
    let wall2 = taken(&mut fixture, "StaticBody2D")?;
    let wall3 = taken(&mut fixture, "StaticBody3D")?;
    let curve = taken(&mut fixture, "Curve")?;
    let class = |fixture: &mut Fixture, name: &str, base: SymbolId| -> Made<SymbolId> {
        let class = fixture.class(name)?;
        fixture.commit(&Refactor::Reparent {
            class,
            base: Some(base),
        })?;
        Ok(class)
    };
    let walker = class(&mut fixture, "Walker", body2)?;
    let flyer = class(&mut fixture, "Flyer", body3)?;
    let foe = class(&mut fixture, "Foe", node2)?;
    let power = fixture.member(foe, "power", DataType::Integer, Literal::Integer(1))?;
    let export = Some(Box::new(Exported::named("power")));
    fixture.commit(&Refactor::SetExport { id: power, export })?;

    let mut wrap = Wrap {
        fixture: &mut fixture,
        of: walker,
    };
    let scene = Pin::Slot(0);
    wrap.add("seek", Kind::Service(Service::Find, Some(foe)), &[])?;
    let load = Kind::Service(Service::Load, Some(curve));
    wrap.add(
        "hold",
        load,
        &[(scene, stored(curve, "", "res://ease.tres"))],
    )?;
    wrap.add(
        "miss",
        load,
        &[(scene, stored(curve, "", "res://other.tscn"))],
    )?;
    let spawn = Kind::Service(Service::Spawn, Some(foe));
    let given = stored(foe, "uid://foe1", "res://moved/away.tscn");
    let (body, node) = wrap.add("spawn", spawn, &[(scene, given)])?;
    let set = wrap.fixture.place_in(body.graph, Kind::Set(power))?;
    let seven = wrap.fixture.literal_in(body.graph, Literal::Integer(7))?;
    let held = &mut wrap.fixture;
    held.connect_in(body.graph, (node, Pin::Body), (set, Pin::Enter))?;
    held.connect_in(body.graph, (node, Pin::Slot(0)), (set, Pin::Target))?;
    held.connect_in(body.graph, (seven, Pin::Value), (set, Pin::Value))?;
    let empty = stored(foe, "", "");
    let bullet = wrap
        .fixture
        .member(walker, "bullet", DataType::Stored(foe), empty)?;
    let export = Some(Box::new(Exported::named("bullet")));
    wrap.fixture
        .commit(&Refactor::SetExport { id: bullet, export })?;
    let mut launches = wrap.fixture.method(walker, "launch", vec![], vec![])?;
    let held = &mut wrap.fixture;
    let graph = launches.graph;
    let node = held.place_in(graph, Kind::Service(Service::Spawn, Some(node2)))?;
    let get = held.place_in(graph, Kind::Get(bullet))?;
    let ret = held.returns(&mut launches)?;
    held.connect_in(graph, (get, Pin::Value), (node, scene))?;
    held.connect_in(graph, (launches.entry, Pin::Next), (node, Pin::Enter))?;
    held.connect_in(graph, (node, Pin::Next), (ret, Pin::Enter))?;
    wrap.add(
        "other",
        spawn,
        &[(scene, stored(foe, "", "res://other.tscn"))],
    )?;
    wrap.add(
        "slide",
        Kind::Service(Service::Slide(Space::Plane), None),
        &[],
    )?;
    let ray = |space, of| Kind::Service(Service::Ray(space), of);
    wrap.add("cast", ray(Space::Plane, None), &[])?;
    let near = |space, of| Kind::Service(Service::Overlap(space), Some(of));
    wrap.add("near", near(Space::Plane, wall2), &[])?;
    wrap.add(
        "mark",
        Kind::Service(Service::Line(Space::Plane), None),
        &[],
    )?;
    wrap.add("heed", Kind::Service(Service::Warn, None), &[])?;
    wrap.add("fail", Kind::Service(Service::Complain, None), &[])?;
    let name = Literal::Text("loop".into());
    wrap.add(
        "timed",
        Kind::Service(Service::Measure, None),
        &[(scene, name)],
    )?;
    wrap.of = flyer;
    wrap.add(
        "slide3",
        Kind::Service(Service::Slide(Space::Solid), None),
        &[],
    )?;
    wrap.add("cast3", ray(Space::Solid, Some(wall3)), &[])?;
    wrap.add("near3", near(Space::Solid, body3), &[])?;
    wrap.add(
        "mark3",
        Kind::Service(Service::Line(Space::Solid), None),
        &[],
    )?;

    let input = Input::capture(&fixture.authoring, |_| None)?;
    let made = compile(&input.against(None))?;
    let project = repository().join("target/game-project-services");
    {
        let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
        let store = store_of(Profile::Debug)?;
        let built = store.build(&made, Profile::Debug, &AtomicBool::new(false))?;
        launch::clear(&project)?;
        install(&built.generation, &project)?;
    }
    for (file, text) in [
        ("foe.tscn", FOE),
        ("other.tscn", OTHER),
        ("ease.tres", CURVE),
    ] {
        fs::write(project.join(file), text)?;
    }
    crate::fixtures::prepare(&project, ("", ""))?;
    std::process::Command::new(launch::godot()?)
        .args(["--headless", "--path"])
        .arg(&project)
        .arg("--import")
        .output()?;
    let printed = run(&project, "services")?;
    expect(
        &printed,
        &[
            "FIND true[false, <null>][false, <null>][false, <null>]",
            "LOAD true ease [false, <null>]",
            "SPAWN true 7 true 1",
            "BESIDE true",
            "LATE true <Object#null>",
            "LOST [false, <null>] [false, <null>]",
            "UNSET |1",
            "SET uid://foe1 2 4 13 *.tscn,*.scn",
            "ORPHANS 0.0",
            "WARNING: careful (site ",
            "ERROR: broken (site ",
            "Frameworks fault OutsidePhysics",
            "ENTERED 7\nENTERED 1\nENTERED 7\nENTERED 7",
            "RAY [true, (90.0, 0.0), (-1.0, 0.0)]",
            "OWN [true, (-9.99",
            "MASK [false, (0.0, 0.0), (0.0, 0.0)]",
            "MISS [false, (0.0, 0.0), (0.0, 0.0)]",
            "NEAR true[false, 0, []]",
            "RAY3 [true, (4.5, 0.0, 0.0), (-1.0, 0.0, 0.0), @StaticBody3D",
            // The static wall is touched, but it is not the class asked for.
            "NEAR3 [false, 0, []]",
            "FREE [(0.0, 60.0), false, 0] (0.0, 1.0)",
            "FREE3 [(0.0, 60.0, 0.0), false, 0] (0.0, 1.0, 0.0)",
            "BUMP 0.0 true 1",
            "GONE [false, (0.0, 0.0), (0.0, 0.0)]",
            "MONITOR true",
            "LINES 2",
            "LINES 0",
            "KID 1",
        ],
    );
    Ok(())
}
