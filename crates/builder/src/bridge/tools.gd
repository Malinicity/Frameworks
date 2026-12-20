@tool
extends RefCounted
# Runs the tools that graphs of the Frameworks editor make for this one. A tool
# changes nothing by itself: it says what it would change. That is shown, and
# then done as one action that this editor can undo.

const LIST := "res://frameworks_tools/tools.txt"
const BESIDE: PackedStringArray = ["", ".import", ".uid"]
const RECOVERY := "Recovery required"
const Used := preload("used.gd")

var loaded := ""
# How the plugin tells its author what could not be done.
var tell := Callable()
# Told each row that moved, for a test to get in between.
var moved := Callable()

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
	# The script of each object a property of which is set, as it was looked at.
	held.scripts = {}
	for change: Array in held.changes:
		if change[0] == "set" and is_instance_valid(change[1]):
			held.scripts[change[1].get_instance_id()] = change[1].get_script()
	held.why = _refused(held)
	if held.why.is_empty():
		# Every file that moves is settled now and shown, and no other moves.
		var expansion := _expand(held.changes.filter(_is_move))
		held.why = expansion.why
		held.moves = expansion.get("rows", [])
	return held

# One line for each change, and one for each file that moves.
func shown(held: Dictionary) -> PackedStringArray:
	var lines := PackedStringArray()
	for change: Array in held.changes:
		if change[0] == "set":
			lines.append("%s · %s: %s → %s" % [_called(change[1]), change[2], change[3], change[4]])
	for row: Array in held.get("moves", []):
		lines.append(row[0] + " → " + row[1])
	return lines

func _is_move(change: Array) -> bool:
	return change[0] == "move"

func _called(object: Object) -> String:
	if object is Node:
		var root := EditorInterface.get_edited_scene_root()
		return String(object.name if object == root else root.get_path_to(object))
	if object is Resource and not object.resource_path.is_empty():
		return object.resource_path
	return object.get_class()

func _same(one: Variant, other: Variant) -> bool:
	return typeof(one) == typeof(other) and one == other

# What the plan was made from and no longer is.
func _refused(held: Dictionary) -> String:
	if held.chosen != null:
		var now: Array = EditorInterface.get_selection().get_selected_nodes().map(
			func(node: Node): return node.get_instance_id()
		)
		if now != held.chosen:
			return "The selection is not the one the tool looked at. Run it again"
	var sets: Array = held.changes.filter(func(change): return change[0] == "set")
	return _expected(sets, 3, held.get("scripts", {}))

# Whether every property still holds what the change says at `at`, and can be
# set back.
func _expected(sets: Array, at: int, scripts: Dictionary) -> String:
	var root := EditorInterface.get_edited_scene_root()
	for change: Array in sets:
		var object: Variant = change[1]
		if not is_instance_valid(object):
			return "Something the tool changes is gone. Run it again"
		if object is Node and (root == null or not (object == root or root.is_ancestor_of(object))):
			return "The tool changes a node that is not in the open scene"
		if object is Resource and not object.resource_path.is_empty() \
				and not object.resource_path.begins_with("res://"):
			return "The tool changes a resource that is not of this project"
		# Before anything is read: a script that takes over properties would run.
		var taken := _taken_over(object, scripts)
		if not taken.is_empty():
			return taken
		if not _writable(object, change[2]):
			return _called(object) + " has no " + change[2] + " that can be set"
		if not _same(object.get(change[2]), change[at]):
			return _called(object) + " changed since the tool looked at it. Run it again"
	return ""

func _taken_over(object: Object, scripts: Dictionary) -> String:
	var id := object.get_instance_id()
	if scripts.has(id) and object.get_script() != scripts[id]:
		return _called(object) + " has another script than the tool looked at. Run it again"
	if object.has_method("_get") or object.has_method("_set"):
		return _called(object) + " has a script that takes over its properties"
	return ""

func _writable(object: Object, named: String) -> bool:
	for property in object.get_property_list():
		if property.name == named:
			return not property.usage & PROPERTY_USAGE_READ_ONLY
	return false

func _unmoved(from: String, to: String) -> String:
	for path in [from, to]:
		if not path.begins_with("res://") or path.simplify_path() != path:
			return "Not a file of the project: " + path
	if not FileAccess.file_exists(from):
		return "The project has no file " + from
	if _key(from) == _key(to) or from.to_lower() == to.to_lower():
		return "Only the case differs, or nothing: " + from + " → " + to
	if _exists(to):
		return "There is already " + to
	if not DirAccess.dir_exists_absolute(to.get_base_dir()):
		return "The project has no folder " + to.get_base_dir()
	if not _ordinary(from) or not _ordinary(to, true):
		return "Not a file Frameworks can move: " + from + " → " + to
	if from in EditorInterface.get_open_scenes():
		return "Close the scene first: " + from
	for property in ProjectSettings.get_property_list():
		var value: Variant = ProjectSettings.get_setting(property.name) if ProjectSettings.has_setting(property.name) else null
		if value is String and value.trim_prefix("*") == from:
			return "The project settings name " + from + " in " + property.name
	return ""

func _key(path: String) -> String:
	var absolute := ProjectSettings.globalize_path(path).simplify_path()
	return absolute.to_lower() if OS.get_name() == "Windows" else absolute

func _exists(path: String) -> bool:
	return FileAccess.file_exists(path) or DirAccess.dir_exists_absolute(path)

# Reject every linked ancestor and ambiguous or escaping name. A missing
# destination leaf is allowed, a missing ancestor is not.
func _ordinary(path: String, missing_leaf: bool = false) -> bool:
	if not path.begins_with("res://") or path.simplify_path() != path:
		return false
	var relative := path.trim_prefix("res://")
	if relative.is_empty() or "\\" in relative or ":" in relative:
		return false
	var parts := relative.split("/", false)
	var parent := "res://"
	for at in parts.size():
		var part := parts[at]
		if part in [".", ".."] or part.ends_with(".") or part.ends_with(" "):
			return false
		if part.begins_with(".") or part.to_lower() in ["frameworks_generated", "frameworks_tools"]:
			return false
		var stem := part.get_slice(".", 0).to_upper().strip_edges()
		if stem in ["CON", "PRN", "AUX", "NUL"] or (
			(stem.begins_with("COM") or stem.begins_with("LPT"))
			and stem.length() == 4 and stem.substr(3).is_valid_int()):
			return false
		var dir := DirAccess.open(parent)
		if dir == null or dir.is_link(part):
			return false
		var next := parent.path_join(part)
		if at < parts.size() - 1 and not DirAccess.dir_exists_absolute(next):
			return false
		if at == parts.size() - 1 and not (
			FileAccess.file_exists(next) or (missing_leaf and not _exists(next))):
			return false
		parent = next
	return true

# Every file a plan moves, the ones beside each included, with what it holds.
func _expand(changes: Array) -> Dictionary:
	var rows: Array = []
	var originals := {}
	var destinations := {}
	var primaries := PackedStringArray()
	for change: Array in changes:
		var from: String = change[1]
		var to: String = change[2]
		for path in [from, to]:
			if path.to_lower().ends_with(".uid") or path.to_lower().ends_with(".import"):
				return {"why": "Move the primary resource, not its sidecar: " + path}
		if originals.has(_key(from)):
			return {"why": "The plan moves " + from + " twice"}
		if destinations.has(_key(to)):
			return {"why": "Two files would be called " + to}
		var why := _unmoved(from, to)
		if not why.is_empty():
			return {"why": why}
		why = Used.relocation(from, to)
		if not why.is_empty():
			return {"why": why}
		primaries.append(from)
		for end in BESIDE:
			var a: String = from + end
			var b: String = to + end
			if not _exists(a):
				if _exists(b):
					return {"why": "There is already " + b}
				continue
			if not _ordinary(a) or not _ordinary(b, true) or _exists(b):
				return {"why": "Cannot move " + a + " to " + b}
			var digest := FileAccess.get_sha256(a)
			if digest.is_empty():
				return {"why": "Cannot read " + a}
			originals[_key(a)] = true
			destinations[_key(b)] = true
			rows.append([a, b, digest])
	for key in originals:
		if destinations.has(key):
			return {"why": "Overlapping source and destination: " + key}
	var used := Used.holding(primaries)
	if not used.is_empty():
		return {"why": used}
	return {"why": "", "rows": rows}

func _reverse(rows: Array) -> Array:
	var reversed: Array = []
	for at in range(rows.size() - 1, -1, -1):
		var row: Array = rows[at]
		reversed.append([row[1], row[0], row[2]])
	return reversed

func _row_refused(row: Array) -> String:
	if not _ordinary(row[0]) or not _ordinary(row[1], true) or _exists(row[1]):
		return "File changed or destination occupied: " + row[0] + " → " + row[1]
	if FileAccess.get_sha256(row[0]) != row[2]:
		return "File changed since the plan: " + row[0]
	return ""

# All of the rows, or none of them.
func _move_rows(rows: Array) -> String:
	for row: Array in rows:
		var why := _row_refused(row)
		if not why.is_empty():
			return why
	var done: Array = []
	for row: Array in rows:
		var why := _row_refused(row)
		if why.is_empty():
			var result := DirAccess.rename_absolute(row[0], row[1])
			if result != OK:
				why = "Cannot move " + row[0] + ": " + error_string(result)
		if why.is_empty():
			done.append(row)
			if moved.is_valid():
				moved.call(row)
			if not FileAccess.file_exists(row[1]) or FileAccess.get_sha256(row[1]) != row[2]:
				why = "Moved file cannot be verified: " + row[1]
		if why.is_empty():
			continue
		var left := PackedStringArray()
		for inverse: Array in _reverse(done):
			if not _row_refused(inverse).is_empty() or DirAccess.rename_absolute(inverse[0], inverse[1]) != OK:
				left.append(inverse[0] + " → " + inverse[1])
		if not left.is_empty():
			return why + "\n" + RECOVERY + "; files preserved at:\n" + "\n".join(left)
		return why + "\nAll completed moves were reversed."
	return ""

func _put(object: Object, named: String, value: Variant) -> String:
	if not is_instance_valid(object):
		return "Something the tool changes is gone"
	# What was planned is not shared with what is set.
	object.set(named, value.duplicate(true) if value is Array or value is Dictionary else value)
	if not _same(object.get(named), value):
		return "Could not set " + named + " of " + _called(object)
	return ""

# Point the unique ids and the loaded resources at where the files are now.
func _identify(primaries: Array, backwards: bool) -> String:
	for held: Array in primaries:
		var path: String = held[0] if backwards else held[1]
		if held[2] != ResourceUID.INVALID_ID and ResourceUID.has_id(held[2]):
			ResourceUID.set_id(held[2], path)
			if ResourceUID.get_id_path(held[2]) != path:
				return "The unique id of " + path + " could not be set"
		if held[3] != null:
			held[3].take_over_path(path)
			if held[3].resource_path != path:
				return "The loaded resource of " + path + " could not be renamed"
	return ""

# Do what `held` plans, forwards or back. What cannot be done whole is put
# back as it was.
func _perform(held: Dictionary, backwards: bool) -> String:
	var sets: Array = held.changes.filter(func(change): return change[0] == "set")
	var moves: Array = held.changes.filter(_is_move)
	var rows: Array = held.moves
	var before := 3
	var after := 4
	if backwards:
		sets.reverse()
		moves = moves.map(func(change): return ["move", change[2], change[1]])
		moves.reverse()
		rows = _reverse(rows)
		before = 4
		after = 3
	var why := _expected(sets, before, held.get("scripts", {}))
	if not why.is_empty():
		return why
	# Looked at again, so that a file that appeared beside one is not left.
	var expansion := _expand(moves)
	if not expansion.why.is_empty():
		return expansion.why
	var now: Array = expansion.rows
	var said := rows.duplicate()
	now.sort()
	said.sort()
	if now != said:
		return "The files changed since the plan. Run it again"
	why = _move_rows(rows)
	if not why.is_empty():
		return why
	var done: Array = []
	for change: Array in sets:
		why = _put(change[1], change[2], change[after])
		# One that was set to something else is put back as well.
		done.push_front(change)
		if not why.is_empty():
			break
	if why.is_empty():
		why = _identify(held.primaries, backwards)
	if why.is_empty():
		if not moves.is_empty():
			EditorInterface.get_resource_filesystem().scan()
		return ""
	var lost := PackedStringArray()
	for change: Array in done:
		var back := _put(change[1], change[2], change[before])
		if not back.is_empty():
			lost.append(back)
	var returned := _move_rows(_reverse(rows))
	if not returned.is_empty():
		lost.append(returned)
	else:
		var renamed := _identify(held.primaries, not backwards)
		if not renamed.is_empty():
			lost.append(renamed)
	if lost.is_empty():
		return why
	return why + "\n" + RECOVERY + ":\n" + "\n".join(lost)

# Do it all as one action, if everything is still as it was.
func apply(held: Dictionary) -> String:
	var why := _refused(held)
	if not why.is_empty() or held.changes.is_empty():
		return why
	var expansion := _expand(held.changes.filter(_is_move))
	if not expansion.why.is_empty():
		return expansion.why
	if expansion.rows != held.moves:
		return "The files changed since the plan. Run it again"
	# What the history keeps is its own, so that the plan may be run again.
	var kept := held.duplicate(true)
	kept.applied = false
	kept.blocked = false
	kept.primaries = []
	var place: Object = null
	for change: Array in kept.changes:
		if change[0] == "move":
			var open := ResourceLoader.get_cached_ref(change[1])
			var known := ResourceLoader.get_resource_uid(change[1])
			kept.primaries.append([change[1], change[2], known, open])
		elif place == null and change[1] is Node:
			place = change[1]
	why = _perform(kept, false)
	if not why.is_empty():
		return why
	kept.applied = true
	var actions := EditorInterface.get_editor_undo_redo()
	actions.create_action(kept.title, UndoRedo.MERGE_DISABLE, place)
	actions.add_do_method(self, "_replay", kept, false)
	actions.add_undo_method(self, "_replay", kept, true)
	# It is done already.
	actions.commit_action(false)
	return ""

# Redo or undo. The history cannot be refused, so what does not happen is said,
# and the action keeps where it is.
func _replay(held: Dictionary, backwards: bool) -> void:
	if held.blocked:
		_tell(held.title + " waits for its files to be recovered")
		return
	if held.applied != backwards:
		return
	var why := _perform(held, backwards)
	if why.is_empty():
		held.applied = not backwards
		return
	held.blocked = why.contains(RECOVERY)
	_tell(held.title + " was not " + ("undone" if backwards else "redone") + ". " + why)

func _tell(text: String) -> void:
	push_error("Frameworks: " + text)
	if tell.is_valid():
		tell.call(text)
