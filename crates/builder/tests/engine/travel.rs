//! The tree a node is in: from it a game changes its scene and closes.

use crate::desk::Desk;
use crate::expect;
use crate::support::Outcome;
use visual::authoring::Usage;
use visual::graph::{Kind, Literal, Pin, Service};

const NEXT: &str = "[gd_scene format=3]\n\n[node name=\"Next\" type=\"Node\"]\n";

const PLAY: &str = r#"extends SceneTree
var door
var steps = 0
func _initialize():
	door = Door.new()
	door.enter()
	print("OUTSIDE ", current_scene)
	root.add_child(door)
	scene_changed.connect(_entered)
func _entered():
	print("INSIDE ", current_scene.name)
	door.leave()
func _process(_delta):
	steps += 1
	if steps == 1:
		door.enter()
	if steps == 600:
		print("STUCK")
		quit()
	return false
func _finalize():
	print("CLOSED ", steps < 600)
"#;

#[test]
fn a_game_changes_its_scene_and_closes() -> Outcome {
    let mut desk = Desk::new(0x7e)?;
    let class = desk.class("Door", "Node")?;
    for (name, job) in [("enter", "change_scene_to_file"), ("leave", "quit")] {
        let body = desk.fixture.method(class, name, vec![], vec![])?;
        let tree = desk.uses(body.graph, ("Node", "get_tree"), Usage::Call)?;
        let call = desk.uses(body.graph, ("SceneTree", job), Usage::Call)?;
        let tree = desk.pin(body.graph, tree, true, 0)?;
        desk.wire(body.graph, tree, (call, Pin::Target))?;
        if name == "enter" {
            let path = Literal::Text("res://next.tscn".into());
            desk.fixed(body.graph, path, call, 0)?;
        }
        desk.chain(body.graph, &[body.entry, call])?;
    }
    let files = [("next.tscn", NEXT)];
    let printed = desk.play("game-project-travel", PLAY, &files)?;
    expect(
        &printed,
        &["OUTSIDE <Object#null>", "INSIDE Next", "CLOSED true"],
    );
    assert!(!printed.contains("panicked"), "{printed}");
    Ok(())
}

const QUIET: &str = r#"extends SceneTree
func _initialize():
	var gun = Gun.new()
	root.add_child(gun)
	gun.fire()
	print("AFTER ", gun.get_child_count())
	quit()
"#;

#[test]
fn a_failure_nobody_handles_is_said() -> Outcome {
    let mut desk = Desk::new(0x7f)?;
    let class = desk.class("Gun", "Node")?;
    let body = desk.fixture.method(class, "fire", vec![], vec![])?;
    let shot = Kind::Service(Service::Spawn, Some(class));
    let shot = desk.put(body.graph, shot)?;
    desk.chain(body.graph, &[body.entry, shot])?;
    let printed = desk.play("game-project-quiet", QUIET, &[])?;
    let said = "WARNING: Spawn Scene · Gun: Failed, and nothing is connected to it (site ";
    expect(&printed, &[said, "AFTER 0"]);
    Ok(())
}
