extends FrameworksBridge

func _resolve() -> int:
	set_value(41)
	return get_value() + 1
