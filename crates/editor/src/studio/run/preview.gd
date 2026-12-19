extends SceneTree
# Shows what a class makes of itself, in a scene of its own: the scenes and
# the resources of the project are not touched.
func told(node, depth):
	for child in node.get_children(true):
		print("  ".repeat(depth), child.name, " (", child.get_class(), ")")
		told(child, depth + 1)
func _initialize():
	var name = OS.get_cmdline_user_args()[0]
	if not ClassDB.can_instantiate(name):
		push_error(name + " has no instances to preview")
		return quit(1)
	var held = ClassDB.instantiate(name)
	if not (held is Node and held.has_method("Construction")):
		push_error(name + " has no Construction")
		return quit(1)
	held.call("Construction")
	print("Construction of ", name, " made ", held.get_child_count(true), " nodes")
	told(held, 1)
	root.title = "Preview · " + name
	var scene = Node.new()
	scene.process_mode = Node.PROCESS_MODE_DISABLED
	root.add_child(scene)
	if held is Node3D:
		var camera = Camera3D.new()
		scene.add_child(camera)
		camera.look_at_from_position(Vector3(4, 3, 6), Vector3.ZERO)
		var sun = DirectionalLight3D.new()
		sun.rotation_degrees = Vector3(-50, -30, 0)
		scene.add_child(sun)
	elif held is Node2D:
		scene.add_child(Camera2D.new())
	for child in held.get_children(true):
		child.owner = null
		held.remove_child(child)
		scene.add_child(child)
	held.free()
