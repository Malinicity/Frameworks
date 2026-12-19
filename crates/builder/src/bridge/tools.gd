@tool
extends RefCounted
# Runs the tools that graphs of the Frameworks editor make for this one. A tool
# changes nothing by itself: it says what it would change. That is shown, and
# then done as one action that this editor can undo.

const LIST := "res://frameworks_tools/tools.txt"
const BESIDE: PackedStringArray = ["", ".import", ".uid"]

var loaded := ""

# The class and the function of each tool. Nothing of them runs here.
func offered() -> Array[PackedStringArray]:
	var all: Array[PackedStringArray] = []
	for line in _lines().slice(1):
		var tool := line.split(" ")
		if tool.size() == 2:
			all.append(tool)
	return all

func _lines() -> PackedStringArray:
	if not FileAccess.file_exists(LIST):
		return PackedStringArray()
	return FileAccess.get_file_as_string(LIST).split("\n", false)

# What is empty went well; anything else says why not.
func _load() -> String:
	var lines := _lines()
	if lines.is_empty():
		return "This project has no tools"
	var path := lines[0]
	if path == loaded:
		return ""
	if not loaded.is_empty():
		if GDExtensionManager.unload_extension(loaded) != GDExtensionManager.LOAD_STATUS_OK:
			return "The tools changed: restart Godot to use the new ones"
		loaded = ""
	if GDExtensionManager.load_extension(path) != GDExtensionManager.LOAD_STATUS_OK:
		return "Godot could not load " + path
	loaded = path
	return ""

# What the tool would change now, or why it does not say.
func plan(kind: String, named: String) -> Dictionary:
	var why := _load()
	if not why.is_empty():
		return {"why": why}
	ClassDB.class_call_static(kind, "take_plan")
	ClassDB.class_call_static(kind, named)
	var fault: String = ClassDB.class_call_static(kind, "fault_kind")
	var said: Array = ClassDB.class_call_static(kind, "take_plan")
	if not fault.is_empty():
		return {"why": "The tool stopped (" + fault + "). Nothing changed; Output says where"}
	var held := {"why": "", "title": named.capitalize(), "chosen": said[0], "changes": said[1]}
	held.why = _refused(held)
	return held

# One line for each change.
func shown(held: Dictionary) -> PackedStringArray:
	var lines := PackedStringArray()
	for change: Array in held.changes:
		if change[0] == "move":
			lines.append(change[1] + " → " + change[2])
		else:
			lines.append("%s · %s: %s → %s" % [_called(change[1]), change[2], change[3], change[4]])
	return lines

func _called(object: Object) -> String:
	if object is Node:
		return String(EditorInterface.get_edited_scene_root().get_path_to(object))
	if object is Resource and not object.resource_path.is_empty():
		return object.resource_path
	return object.get_class()

func _same(one: Variant, other: Variant) -> bool:
	return typeof(one) == typeof(other) and one == other

func _refused(held: Dictionary) -> String:
	if held.chosen != null:
		var now: Array = EditorInterface.get_selection().get_selected_nodes().map(
			func(node: Node): return node.get_instance_id()
		)
		if now != held.chosen:
			return "The selection is not the one the tool looked at. Run it again"
	var root := EditorInterface.get_edited_scene_root()
	var taken := {}
	for change: Array in held.changes:
		if change[0] == "move":
			var why := _unmoved(change[1], change[2])
			if taken.has(change[2]):
				why = "Two files would be called " + change[2]
			taken[change[2]] = true
			if not why.is_empty():
				return why
			continue
		var object: Variant = change[1]
		if not is_instance_valid(object):
			return "Something the tool changes is gone. Run it again"
		if object is Node and (root == null or not (object == root or root.is_ancestor_of(object))):
			return "The tool changes a node that is not in the open scene"
		if not _same(object.get(change[2]), change[3]):
			return _called(object) + " changed since the tool looked at it. Run it again"
	return ""

func _unmoved(from: String, to: String) -> String:
	for path in [from, to]:
		if not path.begins_with("res://") or path.simplify_path() != path:
			return "Not a file of the project: " + path
	if not FileAccess.file_exists(from):
		return "The project has no file " + from
	if FileAccess.file_exists(to) or DirAccess.dir_exists_absolute(to):
		return "There is already " + to
	if not DirAccess.dir_exists_absolute(to.get_base_dir()):
		return "The project has no folder " + to.get_base_dir()
	if from in EditorInterface.get_open_scenes():
		return "Close the scene first: " + from
	for property in ProjectSettings.get_property_list():
		var value: Variant = ProjectSettings.get_setting(property.name) if ProjectSettings.has_setting(property.name) else null
		if value is String and value.trim_prefix("*") == from:
			return "The project settings name " + from + " in " + property.name
	return ""

# Do it all as one action, if everything is still as it was.
func apply(held: Dictionary) -> String:
	var why := _refused(held)
	if not why.is_empty() or held.changes.is_empty():
		return why
	var place: Object = null
	for change: Array in held.changes:
		if change[0] == "set" and change[1] is Node:
			place = change[1]
			break
	var actions := EditorInterface.get_editor_undo_redo()
	actions.create_action(held.title, UndoRedo.MERGE_DISABLE, place)
	for change: Array in held.changes:
		if change[0] == "move":
			actions.add_do_method(self, "move", change[1], change[2])
			actions.add_undo_method(self, "move", change[2], change[1])
		else:
			actions.add_do_property(change[1], change[2], change[4])
			actions.add_undo_property(change[1], change[2], change[3])
	actions.commit_action()
	for change: Array in held.changes:
		if change[0] == "move" and not FileAccess.file_exists(change[2]):
			return "Godot could not move " + change[1]
	return ""

func move(from: String, to: String) -> void:
	var known := ResourceLoader.get_resource_uid(from)
	var open := ResourceLoader.get_cached_ref(from)
	for end in BESIDE:
		if FileAccess.file_exists(from + end):
			var error := DirAccess.rename_absolute(from + end, to + end)
			if error != OK:
				push_error("Frameworks could not move " + from + end + ": " + error_string(error))
				return
	if known != ResourceUID.INVALID_ID and ResourceUID.has_id(known):
		ResourceUID.set_id(known, to)
	if open:
		open.take_over_path(to)
	EditorInterface.get_resource_filesystem().scan()
