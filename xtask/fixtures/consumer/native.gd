extends Node

func _ready() -> void:
	if ClassDB.class_exists("FrameworksEditor") or ClassDB.class_exists("FrameworksSource"):
		push_error("Editor-only classes leaked into native consumer")
		get_tree().quit(1)
		return
	var bridge := FrameworksBridge.new()
	var overridden := preload("res://override.gd").new()
	bridge.set_value(73)
	if bridge.evaluate() != 73 or overridden.evaluate() != 42 or overridden.get_value() != 41:
		push_error("Native consumer dispatch failed")
		get_tree().quit(1)
		return
	print("FRAMEWORKS_NATIVE_CONSUMER_PASS")
	get_tree().quit(0)
