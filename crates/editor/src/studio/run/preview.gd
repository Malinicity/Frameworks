extends SceneTree
# Shows what a class makes of itself, in a project of its own. What is shown is
# a copy made of engine types only: nothing generated or scripted enters the tree.

# A fault of the generated code is reported as an error, and the call returns as
# if nothing had happened: this is how it is told apart.
class Faults extends Logger:
	var seen := false

	func _log_error(_function, _file, _line, code, rationale, _editor, _type, _traces) -> void:
		if (code + rationale).contains("Frameworks fault "):
			seen = true


# Native visual types with inert lifecycle; a different type is not silently
# replaced with an empty node. Only root may be a generated class.
const DISPLAY := {
	"Node": [],
	"Node2D": ["transform", "visible", "modulate", "self_modulate", "z_index"],
	"Node3D": ["transform", "visible"],
	"Sprite2D": ["transform", "visible", "modulate", "self_modulate",
		"z_index", "texture", "centered", "offset", "flip_h", "flip_v",
		"hframes", "vframes", "frame", "region_enabled", "region_rect"],
	"MeshInstance3D": ["transform", "visible", "mesh", "material_override",
		"material_overlay", "cast_shadow"],
	"Control": ["position", "size", "rotation", "scale", "pivot_offset", "visible",
		"modulate", "self_modulate", "z_index"],
	"Label": ["position", "size", "rotation", "scale", "pivot_offset", "visible",
		"modulate", "self_modulate", "z_index", "text", "horizontal_alignment",
		"vertical_alignment", "autowrap_mode"],
	"ColorRect": ["position", "size", "rotation", "scale", "pivot_offset",
		"visible", "modulate", "self_modulate", "z_index", "color"],
}

# Collision nodes draw nothing in a game: each is shown as the plain node that
# places what it holds.
const BLIND := {
	"CollisionObject2D": "Node2D",
	"CollisionShape2D": "Node2D",
	"CollisionPolygon2D": "Node2D",
	"CollisionObject3D": "Node3D",
	"CollisionShape3D": "Node3D",
	"CollisionPolygon3D": "Node3D",
}

func display_type(node: Node, is_root: bool) -> String:
	var kind := String(node.get_class())
	if is_root:
		while not kind.is_empty() and ClassDB.class_get_api_type(kind) != ClassDB.API_CORE:
			kind = String(ClassDB.get_parent_class(kind))
	for blind in BLIND:
		if ClassDB.is_parent_class(kind, blind):
			return BLIND[blind]
	return kind

func display_only(node: Node, is_root: bool, depth: int) -> Node:
	if depth > 128 or node.get_script() != null:
		push_error("Preview cannot display scripted or excessively nested node " + String(node.name))
		return null
	var kind := display_type(node, is_root)
	if not DISPLAY.has(kind):
		push_error("Preview cannot safely display " + kind + " (" + String(node.name) + ")")
		return null
	var copy := ClassDB.instantiate(kind) as Node
	if copy == null:
		return null
	# One that was never in a tree may have no name.
	if not node.name.is_empty():
		copy.name = node.name
	copy.process_mode = Node.PROCESS_MODE_DISABLED
	for property in DISPLAY[kind]:
		var value: Variant = node.get(property)
		if value is Resource and (value.get_script() != null or
				ClassDB.class_get_api_type(value.get_class()) != ClassDB.API_CORE):
			push_error("Preview cannot display a scripted resource: " + String(property))
			copy.free()
			return null
		copy.set(property, value)
	if node is MeshInstance3D:
		for index in node.get_surface_override_material_count():
			var material: Material = node.get_surface_override_material(index)
			if material != null and (material.get_script() != null or
					ClassDB.class_get_api_type(material.get_class()) != ClassDB.API_CORE):
				push_error("Preview cannot display a scripted material")
				copy.free()
				return null
			copy.set_surface_override_material(index, material)
	for child in node.get_children(true):
		print("  ".repeat(depth + 1), child.name, " (", child.get_class(), ")")
		var shown := display_only(child, false, depth + 1)
		if shown == null:
			copy.free()
			return null
		copy.add_child(shown)
	return copy

func _initialize() -> void:
	var args := OS.get_cmdline_user_args()
	if args.size() != 1:
		push_error("Preview needs exactly one class")
		quit(1)
		return
	var named := StringName(args[0])
	if not ClassDB.can_instantiate(named):
		push_error(args[0] + " has no instances to preview")
		quit(1)
		return
	var held: Object = ClassDB.instantiate(named)
	if not (held is Node and held.has_method("Construction")):
		if is_instance_valid(held) and not held is RefCounted:
			held.free()
		push_error(args[0] + " has no Construction")
		quit(1)
		return
	var node := held as Node
	node.process_mode = Node.PROCESS_MODE_DISABLED
	var faults := Faults.new()
	OS.add_logger(faults)
	node.call("Construction")
	OS.remove_logger(faults)
	if not is_instance_valid(node):
		push_error("Construction removed its instance")
		quit(1)
		return
	if faults.seen:
		node.free()
		push_error("Construction did not finish: it faulted")
		quit(1)
		return
	print("Construction of ", args[0], " made ", node.get_child_count(true), " nodes")
	var display := display_only(node, true, 0)
	node.free()
	if display == null:
		quit(1)
		return
	root.title = "Preview · " + args[0]
	var scene := Node.new()
	scene.process_mode = Node.PROCESS_MODE_DISABLED
	root.add_child(scene)
	scene.add_child(display)
	if display is Node3D:
		var camera := Camera3D.new()
		scene.add_child(camera)
		camera.look_at_from_position(Vector3(4, 3, 6), Vector3.ZERO)
		camera.current = true
		var sun := DirectionalLight3D.new()
		sun.rotation_degrees = Vector3(-50, -30, 0)
		scene.add_child(sun)
	elif display is Node2D:
		var camera := Camera2D.new()
		scene.add_child(camera)
		camera.enabled = true
