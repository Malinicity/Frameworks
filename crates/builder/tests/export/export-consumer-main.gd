extends Node
var waiter
var elapsed = 0.0
var hurt = false
func _ready():
	print("EXPORTED ", OS.has_feature("template"), " ", OS.has_feature("debug"))
	print("ADD ", Functions.add(2, 3))
	print("SUM ", Functions.sum_to_five())
	print("SQUARE ", Functions.square(3))
	print("WIDE ", Functions.add(9223372036854775807, 1))
	print("AGAIN ", Functions.add(1, 1))
	var actor = Actor.new()
	actor.hit.connect(func(amount): print("HEARD ", amount))
	print("HURT ", actor.hurt(4.0))
	actor.free()
	waiter = Actor.new()
	add_child(waiter)
func _process(delta):
	elapsed += delta
	if not hurt and elapsed > 0.1:
		hurt = true
		waiter.hurt(2.5)
		print("BEFORE ", waiter.remembered())
		elapsed = 0.0
	if hurt and elapsed > 0.5:
		print("AFTER ", waiter.remembered())
		get_tree().quit()
