extends MainLoop
# Writes, to the file it is given, the signatures of the classes this project
# adds to the engine: those of its scripts and those of its extensions. It is
# a loop of its own and not a scene tree, so no autoload of the project starts.

# Functions of the documents of this project are told by what they all have.
const SKIPPED := [".godot", "frameworks_generated"]

var known := {}
var plain := {}
var names := {}


func _process(_delta: float) -> bool:
	return true


func _initialize() -> void:
	var said := OS.get_cmdline_user_args()
	if said.size() < 2:
		return
	for name in FileAccess.get_file_as_string(said[1]).split("\n", false):
		known[name] = true
	for type in range(TYPE_BOOL, TYPE_MAX):
		plain[type_string(type)] = true
	var loaded := {}
	var broken: Array = []
	for path in scripts("res://"):
		var script := ResourceLoader.load(path) as Script
		if script == null or not script.can_instantiate() and script.get_instance_base_type() == &"":
			broken.append(path)
		else:
			loaded[path] = script
			names[called(script, path)] = true
	var classes: Array = []
	for name in ClassDB.get_class_list():
		if not known.has(String(name)) and not ClassDB.class_has_method(name, &"fault_site", true):
			classes.append(String(name))
			names[String(name)] = true
	var found: Array = []
	for path in loaded:
		found.append(of_script(loaded[path], path))
	for name in classes:
		found.append(of_class(name))
	var file := FileAccess.open(said[0], FileAccess.WRITE)
	if file != null:
		var all := {"frameworks": 2, "classes": found, "broken": broken}
		file.store_string(JSON.stringify(all))
		file.close()


func scripts(folder: String) -> PackedStringArray:
	var found := PackedStringArray()
	if FileAccess.file_exists(folder.path_join(".gdignore")):
		return found
	for name in DirAccess.get_files_at(folder):
		if name.get_extension() in ["gd", "cs"]:
			found.append(folder.path_join(name))
	for name in DirAccess.get_directories_at(folder):
		if not name in SKIPPED:
			found.append_array(scripts(folder.path_join(name)))
	return found


func called(script: Script, path: String) -> String:
	var name := String(script.get_global_name())
	return path.trim_prefix("res://") if name.is_empty() else name


func of_script(script: Script, path: String) -> Dictionary:
	var above := []
	var held := {}
	var base := script.get_base_script()
	while base != null:
		above.append(called(base, base.resource_path))
		base = base.get_base_script()
	base = script.get_base_script()
	if base != null:
		for of in base.get_script_method_list():
			held[of.name] = true
		for of in base.get_script_signal_list():
			held["signal " + of.name] = true
		for of in base.get_script_property_list():
			held["property " + of.name] = true
	var methods := []
	for of in script.get_script_method_list():
		if not held.has(of.name) and not String(of.name).begins_with("@"):
			methods.append(method(of))
	var properties := []
	for of in script.get_script_property_list():
		var usage: int = of.usage
		if usage & PROPERTY_USAGE_SCRIPT_VARIABLE and not held.has("property " + of.name):
			properties.append({"name": of.name, "type": typed(of)})
	var signals := []
	for of in script.get_script_signal_list():
		if not held.has("signal " + of.name):
			signals.append({"name": of.name, "arguments": ports(of)})
	var constants := []
	var map := script.get_script_constant_map()
	for name in map:
		if map[name] is int:
			constants.append({"name": String(name), "value": map[name]})
	var uid := ResourceLoader.get_resource_uid(path)
	return {
		"name": called(script, path), "path": path,
		"uid": "" if uid == -1 else ResourceUID.id_to_text(uid),
		"above": above, "inherits": String(script.get_instance_base_type()),
		"methods": methods, "properties": properties, "signals": signals,
		"constants": constants,
	}


func of_class(name: String) -> Dictionary:
	var above := []
	var base := String(ClassDB.get_parent_class(name))
	while base != "" and not known.has(base):
		above.append(base)
		base = String(ClassDB.get_parent_class(base))
	var methods := ClassDB.class_get_method_list(name, true)
	var properties := []
	for of in ClassDB.class_get_property_list(name, true):
		if not of.usage & (PROPERTY_USAGE_GROUP | PROPERTY_USAGE_SUBGROUP | PROPERTY_USAGE_CATEGORY):
			properties.append({"name": of.name, "type": typed(of)})
	var signals := []
	for of in ClassDB.class_get_signal_list(name, true):
		signals.append({"name": of.name, "arguments": ports(of)})
	var constants := []
	for constant in ClassDB.class_get_integer_constant_list(name, true):
		var value := ClassDB.class_get_integer_constant(name, constant)
		constants.append({"name": String(constant), "value": value})
	return {
		"name": name, "path": "", "uid": "", "above": above, "inherits": base,
		"methods": methods.map(method), "properties": properties,
		"signals": signals, "constants": constants,
	}


func method(of: Dictionary) -> Dictionary:
	var said := {"name": of.name, "arguments": ports(of)}
	var gives := typed(of.return, "")
	if gives != "":
		said["return_value"] = {"type": gives}
	said["is_virtual"] = bool(of.flags & METHOD_FLAG_VIRTUAL) and String(of.name).begins_with("_")
	said["is_static"] = bool(of.flags & METHOD_FLAG_STATIC)
	said["is_vararg"] = bool(of.flags & METHOD_FLAG_VARARG)
	return said


func ports(of: Dictionary) -> Array:
	var found := []
	var defaults: Array = of.get("default_args", [])
	var first: int = of.args.size() - defaults.size()
	for at in of.args.size():
		var port := {"name": of.args[at].name, "type": typed(of.args[at])}
		if at >= first:
			port["default_value"] = var_to_str(defaults[at - first])
		found.append(port)
	return found


# The type of a value as the engine writes it in the dump of its interface.
# One without a type is of any, unless it is the result of what gives none.
func typed(of: Dictionary, none := "Variant") -> String:
	var name := String(of.class_name)
	match of.type:
		TYPE_NIL:
			return "Variant" if of.usage & PROPERTY_USAGE_NIL_IS_VARIANT else none
		TYPE_INT:
			if of.usage & PROPERTY_USAGE_CLASS_IS_ENUM and known.has("enum::" + name):
				return "enum::" + name
		TYPE_OBJECT:
			if name.is_empty() and of.hint == PROPERTY_HINT_RESOURCE_TYPE:
				name = String(of.hint_string)
			return name if known.has(name) or names.has(name) else "Object"
		TYPE_ARRAY:
			if of.hint == PROPERTY_HINT_ARRAY_TYPE and is_type(of.hint_string):
				return "typedarray::" + String(of.hint_string)
		TYPE_DICTIONARY:
			var parts := String(of.hint_string).split(";")
			var whole := parts.size() == 2 and is_type(parts[0]) and is_type(parts[1])
			if of.hint == PROPERTY_HINT_DICTIONARY_TYPE and whole:
				return "typeddictionary::" + String(of.hint_string)
	return type_string(of.type)


func is_type(name: String) -> bool:
	return plain.has(name) or known.has(name) or names.has(name)
