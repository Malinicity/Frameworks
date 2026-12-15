extends SceneTree

func _initialize() -> void:
	if ClassDB.class_exists("FrameworksEditor") or ClassDB.class_exists("FrameworksSource"):
		push_error("Editor classes registered in runtime-only library")
		quit(1)
		return
	var bridge := FrameworksBridge.new()
	bridge.set_value(73)
	if bridge.evaluate() != 73:
		push_error("Runtime-only native call failed")
		quit(1)
		return
	print("FRAMEWORKS_RUNTIME_PASS")
	quit(0)
