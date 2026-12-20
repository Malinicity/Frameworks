extends RefCounted
# Who names a file of the project. A rename is not a refactor of resources, so
# a file another one names stays where it is.

# Files that can name another by its path or unique id.
const NAMING: PackedStringArray = [
	"cfg", "cs", "fwdoc", "gd", "gdextension", "gdshader", "gdshaderinc", "gltf", "godot",
	"json", "mtl", "obj", "res", "scn", "tres", "tscn",
]
const BINARY: PackedStringArray = ["res", "scn"]
const DEEPEST := 32
# What a file of each kind names by a path written from its own folder.
const LOADS := "(?:\\bload|preload|extends)\\s*\\(?\\s*[\"']([^\"']+)[\"']"
const INCLUDES := "#include\\s+\"([^\"]+)\""
const ENTRIES := "\\[ext_resource\\s[^\\]]*?\\bpath=\"([^\"]+)\""
# A model names its buffers and images, its materials, and their textures.
const URIS := "\"uri\"\\s*:\\s*\"([^\"]+)\""
const LIBRARIES := "(?m)^\\s*mtllib\\s+([^\\r\\n]+?)\\s*$"
const TEXTURES := "(?m)^\\s*(?:map_\\w+|bump|disp|decal|refl|norm)\\s+(?:-\\w+(?:\\s+(?:on|off|[rgbmlz]|-?[0-9.]+))*\\s+)*([^\\r\\n]+?)\\s*$"
const WRITTEN := {
	"gd": LOADS, "gdshader": INCLUDES, "gdshaderinc": INCLUDES,
	"tres": ENTRIES, "tscn": ENTRIES,
	"gltf": URIS, "obj": LIBRARIES, "mtl": TEXTURES,
}
const DOCK := ". Move it in the FileSystem dock of Godot, which updates what refers to it"

# Why the files cannot move, or nothing when no other file names them, by path
# or unique id. A path a script puts together as it runs cannot be seen.
static func holding(moved_from: PackedStringArray) -> String:
	if moved_from.is_empty():
		return ""
	var wanted := {}
	for from in moved_from:
		var id := ResourceLoader.get_resource_uid(from)
		wanted[from] = "" if id == ResourceUID.INVALID_ID else ResourceUID.id_to_text(id)
	return _within("res://", wanted, 0)

static func _within(folder: String, wanted: Dictionary, depth: int) -> String:
	var dir := DirAccess.open(folder)
	if dir == null or depth > DEEPEST:
		return "Not looked into, so nothing moves: " + folder
	if dir.file_exists(".gdignore"):
		return ""
	dir.include_hidden = true
	for named in dir.get_files():
		if named.get_extension().to_lower() in NAMING:
			var why := _naming(folder.path_join(named), wanted)
			if not why.is_empty():
				return why
	for named in dir.get_directories():
		if not named.begins_with("."):
			var why := _within(folder.path_join(named), wanted, depth + 1)
			if not why.is_empty():
				return why
	return ""

# Whether the file names one of those that move. A document of a tool names
# them to move them, and is no user of them.
static func _naming(file: String, wanted: Dictionary) -> String:
	var opened := FileAccess.open(file, FileAccess.READ)
	if opened == null:
		return "Not read, so nothing moves: " + file
	var text := ""
	if file.get_extension().to_lower() in BINARY:
		if not opened.get_buffer(4).get_string_from_ascii() in ["RSRC", "RSCC"]:
			return "Not read, so nothing moves: " + file
	else:
		text = opened.get_as_text()
	opened.close()
	if file.get_extension().to_lower() == "fwdoc" and "\ntool\n" in text.replace("\r", ""):
		return ""
	# What the engine reads of it: all that a binary one says, and a path
	# written from the folder of the file.
	var read := PackedStringArray()
	if ResourceLoader.exists(file):
		read = ResourceLoader.get_dependencies(file)
	for path in relative_paths(file, text):
		read.append(file.get_base_dir().path_join(path).simplify_path())
	for from: String in wanted:
		if from == file:
			continue
		for named: String in [from, wanted[from]]:
			if named.is_empty():
				continue
			if named in text or Array(read).any(func(held: String): return named in held):
				return file + " refers to " + from + DOCK
	return ""

# The same literal paths used to look for references to another file.
static func relative_paths(file: String, text: String) -> PackedStringArray:
	var paths := PackedStringArray()
	var written: String = WRITTEN.get(file.get_extension().to_lower(), "")
	if written.is_empty():
		return paths
	for found in RegEx.create_from_string(written).search_all(text):
		var path := found.get_string(1)
		# A URI of glTF writes what a path cannot hold as percent codes, and
		# may carry its data itself.
		if file.get_extension().to_lower() == "gltf":
			if path.begins_with("data:"):
				continue
			path = path.uri_decode()
		if not "://" in path and not path.is_absolute_path():
			paths.append(path)
	return paths

# The relative paths of a file must still mean the same thing after it moves.
static func relocation(from: String, to: String) -> String:
	if not from.get_extension().to_lower() in WRITTEN:
		return ""
	var before := from.get_base_dir()
	var after := to.get_base_dir()
	if before == after:
		return ""
	var opened := FileAccess.open(from, FileAccess.READ)
	if opened == null:
		return "Not read, so nothing moves: " + from
	var text := opened.get_as_text()
	opened.close()
	for path in relative_paths(from, text):
		if before.path_join(path).simplify_path() != after.path_join(path).simplify_path():
			return from + " has a relative reference to " + path + DOCK
	return ""
