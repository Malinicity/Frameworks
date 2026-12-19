//! What saved scenes keep when the default of a property changes.

use crate::support::{Fixture, Outcome};
use crate::{TURN, catalog, expect, launch, repository, run, store_of};
use builder::{Profile, install};
use compiler::{Input, compile};
use std::sync::atomic::AtomicBool;
use visual::authoring::Refactor;
use visual::graph::{DataType, Literal};
use visual::semantic::Exported;

const SAVE: &str = r#"extends SceneTree
func _initialize():
	var top = Node.new()
	for held in [["Kept", null], ["Same", 10], ["Chosen", 14]]:
		var one = Crate.new()
		one.name = held[0]
		if held[1] != null:
			one.hits = held[1]
		top.add_child(one)
		one.owner = top
	var scene = PackedScene.new()
	scene.pack(top)
	print("SAVED ", ResourceSaver.save(scene, "res://crates.tscn"))
	print("STORED ", FileAccess.get_file_as_string("res://crates.tscn").count("hits ="))
	top.free()
	quit()
"#;

const LOAD: &str = r#"extends SceneTree
func _initialize():
	var top = load("res://crates.tscn").instantiate()
	print("HELD ", top.get_children().map(func(one): return one.hits))
	top.free()
	quit()
"#;

#[test]
fn a_changed_default_reaches_the_instances_that_never_differed_from_it() -> Outcome {
    let engine = catalog::catalog()?;
    let mut fixture = Fixture::new(0xdef)?;
    let offer = engine.offer_class("Node").ok_or("no class")?;
    let node = fixture.declare(&Refactor::Take(Box::new(offer)))?;
    let class = fixture.class("Crate")?;
    let base = Some(node);
    fixture.commit(&Refactor::Reparent { class, base })?;
    let hits = fixture.member(class, "hits", DataType::Integer, Literal::Integer(10))?;
    let export = Some(Box::new(Exported::named("hits")));
    fixture.commit(&Refactor::SetExport { id: hits, export })?;

    let project = repository().join("target/game-project-defaults");
    let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
    launch::clear(&project)?;
    let store = store_of(Profile::Debug)?;
    let put = |fixture: &Fixture| -> Outcome {
        let input = Input::capture(&fixture.authoring, |_| None)?;
        let made = compile(&input.against(None))?;
        let built = store.build(&made, Profile::Debug, &AtomicBool::new(false))?;
        install(&built.generation, &project)?;
        Ok(())
    };
    put(&fixture)?;
    expect(&run(&project, SAVE)?, &["SAVED 0", "STORED 1"]);
    let value = Literal::Integer(20);
    fixture.commit(&Refactor::SetDefault { id: hits, value })?;
    put(&fixture)?;
    expect(&run(&project, LOAD)?, &["HELD [20, 20, 14]"]);
    Ok(())
}
