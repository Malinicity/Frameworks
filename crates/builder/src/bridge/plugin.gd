@tool
extends EditorPlugin
# Does what the Frameworks editor asks of this editor. It reads one file of
# the cache of the project, and answers in another.

const FOLDER := "res://.godot/frameworks/"
const ASKED := FOLDER + "request.txt"
const ANSWERED := FOLDER + "answer.txt"
const EVERY := 0.25

const MOST := 200

var left := EVERY
var dialog: ConfirmationDialog
var tools := preload("tools.gd").new()
var menu: PopupMenu
var preview: ConfirmationDialog
var lines: ItemList
var held := {}

func _enter_tree() -> void:
	tools.tell = _say
	dialog = ConfirmationDialog.new()
	dialog.title = "Frameworks"
	dialog.dialog_text = "Frameworks built a new library for this project.\nThis editor keeps the old one until it restarts."
	dialog.ok_button_text = "Save and restart"
	dialog.cancel_button_text = "Later"
	dialog.confirmed.connect(func(): EditorInterface.restart_editor(true))
	EditorInterface.get_base_control().add_child(dialog)
	menu = PopupMenu.new()
	menu.about_to_popup.connect(_fill)
	menu.id_pressed.connect(_run)
	add_tool_submenu_item("Frameworks", menu)
	preview = ConfirmationDialog.new()
	preview.ok_button_text = "Apply"
	preview.confirmed.connect(_apply)
	lines = ItemList.new()
	lines.custom_minimum_size = Vector2(640, 320)
	preview.add_child(lines)
	EditorInterface.get_base_control().add_child(preview)

func _exit_tree() -> void:
	remove_tool_menu_item("Frameworks")
	dialog.queue_free()
	preview.queue_free()

# The tools there are now. Nothing of them runs until one is chosen.
func _fill() -> void:
	menu.clear()
	for tool in tools.offered():
		menu.add_item(tool[1].capitalize())
	if menu.item_count == 0:
		menu.add_item("No tools")
		menu.set_item_disabled(0, true)

func _run(at: int) -> void:
	var tool: PackedStringArray = tools.offered()[at]
	held = tools.plan(tool[0], tool[1])
	if not held.why.is_empty():
		_say(held.why)
		return
	var shown: PackedStringArray = tools.shown(held)
	if shown.is_empty():
		_say("Nothing to change")
		return
	lines.clear()
	for line in shown.slice(0, MOST):
		lines.add_item(line)
	if shown.size() > MOST:
		lines.add_item("… and %d more" % (shown.size() - MOST))
	preview.title = held.title
	preview.popup_centered()

func _apply() -> void:
	var why: String = tools.apply(held)
	if not why.is_empty():
		_say(why)

func _say(text: String) -> void:
	var note := AcceptDialog.new()
	note.title = "Frameworks"
	note.dialog_text = text
	note.visibility_changed.connect(func(): if not note.visible: note.queue_free())
	EditorInterface.get_base_control().add_child(note)
	note.popup_centered()

func _process(delta: float) -> void:
	left -= delta
	if left > 0.0:
		return
	left = EVERY
	if not FileAccess.file_exists(ASKED):
		return
	var asked := FileAccess.get_file_as_string(ASKED).split("\n")
	DirAccess.remove_absolute(ASKED)
	if asked.size() < 2:
		return
	var answer := _done(asked[1], asked.slice(2))
	var file := FileAccess.open(ANSWERED, FileAccess.WRITE)
	if file:
		file.store_string(asked[0] + "\n" + answer)

# What is empty went well; anything else says why not.
func _done(verb: String, given: PackedStringArray) -> String:
	match verb:
		"open":
			return _open(given[0], given[1]) if given.size() > 1 else "Nothing to open"
		"built":
			if DisplayServer.get_name() != "headless":
				dialog.popup_centered()
			return ""
	return "This plugin is older than the Frameworks editor: connect it again"

func _open(path: String, kind: String) -> String:
	if not ResourceLoader.exists(path, "PackedScene"):
		return "The project has no scene " + path
	EditorInterface.open_scene_from_path(path)
	var root := EditorInterface.get_edited_scene_root()
	if root == null or root.scene_file_path != path:
		return "Godot did not open " + path
	if kind.is_empty():
		return ""
	var found := _first(root, kind)
	if found == null:
		return ""
	EditorInterface.get_selection().clear()
	EditorInterface.get_selection().add_node(found)
	EditorInterface.edit_node(found)
	return ""

func _first(node: Node, kind: String) -> Node:
	if node.is_class(kind):
		return node
	for child in node.get_children():
		var found := _first(child, kind)
		if found:
			return found
	return null
