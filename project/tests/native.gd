extends SceneTree

func _initialize() -> void:
	call_deferred("_run")

func _run() -> void:
	var original := FrameworksBridge.new()
	var overridden := preload("res://tests/override.gd").new()
	original.set_value(9)
	if original.evaluate() != 9 or overridden.evaluate() != 42:
		push_error("Native dispatch failed")
		quit(1)
		return
	if original.get_value() != 9 or overridden.get_value() != 41:
		push_error("Native instance isolation failed")
		quit(1)
		return
	if not original is RefCounted:
		push_error("Native ownership contract failed")
		quit(1)
		return
	print("FRAMEWORKS_NATIVE_PASS")
	quit(0)
