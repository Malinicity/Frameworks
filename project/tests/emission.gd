extends SceneTree

func _initialize() -> void:
	call_deferred("_run")

func _run() -> void:
	var source: RefCounted = ClassDB.instantiate("FrameworksSource")
	if source == null:
		push_error("Source class unavailable")
		quit(1)
		return
	for expected: int in [42, -17, -9223372036854775807 - 1]:
		var script := GDScript.new()
		script.source_code = source.call("generate", expected)
		if script.reload() != OK:
			push_error("Generated source failed to compile")
			quit(1)
			return
		var instance: RefCounted = script.new()
		if instance.call("value") != expected or source.call("expression_line", expected) != 4:
			push_error("Generated expression or mapping mismatch")
			quit(1)
			return
	print("FRAMEWORKS_EMISSION_PASS")
	quit(0)
