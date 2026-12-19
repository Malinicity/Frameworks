# Holds the actions as a player would and says where the two characters are.
extends Node3D

func _ready():
	var slow = $Slow
	var fast = $Fast
	var from = [slow.position, fast.position]
	Input.action_press("right")
	for i in 60: await get_tree().physics_frame
	var straight = [slow.position - from[0], fast.position - from[1]]
	print("RIGHT slow ", straight[0].snapped(Vector3.ONE), " fast ", straight[1].snapped(Vector3.ONE))
	from = [slow.position, fast.position]
	Input.action_press("down")
	for i in 30: await get_tree().physics_frame
	print("DIAGONAL slow ", (slow.position - from[0]).snapped(Vector3.ONE), " length ", snapped((slow.position - from[0]).length(), 1.0))
	Input.action_release("down")
	for i in 240: await get_tree().physics_frame
	print("WALL slow x ", snapped(slow.position.x, 1.0), " fast x ", snapped(fast.position.x, 1.0))
	Input.action_press("down")
	var at = slow.position
	for i in 30: await get_tree().physics_frame
	print("SLIDE slow ", (slow.position - at).snapped(Vector3.ONE))
