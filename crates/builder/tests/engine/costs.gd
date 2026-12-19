extends SceneTree

# Half of the nodes process in one step and the other half in the next, between
# two marks, so that both sides share the state of the machine.
const NODES = 500
const ROUNDS = 4000
const WARM = 50

class Mark extends Node:
	var at = 0
	var made = 0
	func _physics_process(_delta):
		at = Time.get_ticks_usec()
		made = HandCount.made()

var first = Mark.new()
var last = Mark.new()
var kinds = []
var sides = []
var kind = 0
var step = 0
var times = [[], []]
var blocks = [0, 0]

func told(name, unit, side, spent, made):
	spent.sort()
	print("COST\t", name, "\t", unit, "\t", side, "\t", spent.size(), "\t",
		spent[spent.size() / 2], "\t", spent[spent.size() * 95 / 100], "\t", made)

func _initialize():
	Engine.physics_ticks_per_second = 400
	for action in ["left", "right", "up", "down"]:
		InputMap.add_action(action)
	Input.action_press("right")
	print("COST\tcase\tunit\tside\tsamples\tp50\tp95\tallocations")
	var pair = [Worker.new(), HandWorker.new()]
	var turns = {"mix": 400000, "walk": 20000, "label": 20000}
	for of in turns:
		var spent = [[], []]
		var made = [0, 0]
		var gave = [0, 0]
		for round in 120:
			for turn in 2:
				var side = turn if round % 2 == 0 else 1 - turn
				pair[side].position = Vector2.ZERO
				var before = HandCount.made()
				var start = Time.get_ticks_usec()
				gave[side] = pair[side].call(of, turns[of])
				var took = Time.get_ticks_usec() - start
				if round >= 20:
					spent[side].append(took)
					made[side] += HandCount.made() - before
			if gave[0] != gave[1]:
				print("fault: not the same ", gave)
		for side in 2:
			told(str(of, " ", turns[of], " turns"), "us", ["generated", "hand"][side], spent[side], made[side] / 100.0)
	for worker in pair:
		worker.free()
	first.process_physics_priority = -100
	last.process_physics_priority = 100
	root.add_child(first)
	root.add_child(last)
	kinds = [["hero tick", Hero, HandHero], ["projectile tick", Bullet, HandBullet]]
	begin()
	physics_frame.connect(_step)

func begin():
	step = 0
	times = [[], []]
	blocks = [0, 0]
	sides = [[], []]
	for side in 2:
		for at in NODES:
			var made = kinds[kind][1 + side].new()
			made.position = Vector2(0, at * 10)
			made.set_physics_process(side == 0)
			root.add_child(made)
			sides[side].append(made)

func _step():
	step += 1
	var side = (step - 1) % 2
	if step > WARM:
		# What ran is what the step before this one let run.
		times[1 - side].append(last.at - first.at)
		blocks[1 - side] += last.made - first.made
	for of in 2:
		for node in sides[of]:
			node.set_physics_process(of == side)
	if step < WARM + ROUNDS:
		return
	for of in 2:
		told(kinds[kind][0] + " of 500", "us", ["generated", "hand"][of], times[of],
			float(blocks[of]) / times[of].size() / NODES)
		for node in sides[of]:
			node.free()
	kind += 1
	if kind < kinds.size():
		begin()
		return
	physics_frame.disconnect(_step)
	left.call_deferred()

# What stays after the same scene is made, used and freed again and again.
func left():
	for block in 5:
		for again in 200:
			var heroes = []
			for at in 20:
				var hero = Hero.new()
				root.add_child(hero)
				heroes.append(hero)
				heroes.append(Worker.new())
				heroes[-1].mix(100)
			for node in heroes:
				node.free()
		await physics_frame
		print("COST\tscene made and freed ", (block + 1) * 200, " times\tblocks held\tgenerated\t1\t",
			HandCount.held(), "\t", Performance.get_monitor(Performance.OBJECT_COUNT), "\t",
			Performance.get_monitor(Performance.MEMORY_STATIC))
	print("END")
	quit()
