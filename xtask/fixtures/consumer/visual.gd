extends Node

func _ready() -> void:
	if ClassDB.class_exists("FrameworksBridge") or ClassDB.class_exists("FrameworksEditor") or ClassDB.class_exists("FrameworksSource"):
		push_error("Unexpected Frameworks dependency in generated-only consumer")
		get_tree().quit(1)
		return
	var instance := preload("res://generated.gd").new()
	if instance.value() != 42:
		push_error("Generated consumer returned the wrong value")
		get_tree().quit(1)
		return
	print("FRAMEWORKS_VISUAL_CONSUMER_PASS")
	get_tree().quit(0)
