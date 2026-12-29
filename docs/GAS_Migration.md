# Migrating from GAS_Engine

GAS_Core is a direct port: the algorithms, the order of events and the guarantees are those of
GAS_Engine. What changed is the language and where the engine ends.
This guide says how to move a game.

## What a game writes now

Nothing in GDScript and nothing in a resource file. A game keeps one native library that links
`gas_core` and `gas_godot`, builds its `World` and `Library` in Rust and calls `gas_godot::install`.

| In GAS_Engine | In GAS_Core |
| --- | --- |
| `.tres` of a `GameplayEffect` | An `EffectDefinition` value, registered with `Library::effect(name, ..)`. |
| `GameplayAbility` script, `_activate_ability` | A type that implements `Ability`; `activate` returns `Flow::Returned` or `Flow::Waiting`. |
| Attribute set script and its `.tres` | `SetDefinition` with `AttributeDeclaration`s and an `AttributeRules` implementation. |
| Tag list in project settings | `TagDeclarations` handed to `TagTable::build`. |
| Cue handler script | A `CueNotify` node in a scene, a `CueHandler`, or `bind_cue(tag, scene)`. |
| `AbilitySystemComponent` methods | Methods of `World`, called through `with_world`; the node keeps its signals and `attribute_sets`. |
| `GasDebugCommands` | `run_debug_command` and `GasOverlay`. |

## `await` becomes a wait

A GDScript ability suspends on `await`. A Rust ability cannot suspend, so the suspension is data:

- `await get_tree().create_timer(s).timeout` → `cx.wait(Wait::Delay(s))`.
- `await some_signal` → `cx.wait(Wait::External)`, and the code that heard the signal calls
  `World::complete(task, true)`.
- waiting for a condition → `Wait::Until { condition, give_up_after }`.
- repeating → `Wait::Repeat { interval, times }`.
- a wait of your own → implement `Task` (`start`, `advance`, `cancel`) and `cx.run(task)`.

The ability returns `Flow::Waiting`; when the wait ends the world calls `Ability::resume`, and
`Flow::Returned` ends the activation. Cancelling the activation cancels every task it holds.

## Differences

- Components and node methods are `World` methods; there is one world per process, so nothing is
  parked between frames (`World::park` of the original is the host swap).
- An effect with `ExecuteImmediatelyOnUninhibit` also ticks on first application, as the original did.
- A press on a `NonInstanced` ability with no run going tries to activate it, as in Unreal and as
  GAS_Engine's guide says; GAS_Engine's code did not. While it runs, a press only reaches the run.
- A replicated current value stands until a local write.
- `share_attributes`, the editor plugins, the debugger channel and every GDScript tool are not
  ported: the Frameworks editor reads the same readings.
- Cue templates are merged into `CueNotify`; cue scene roots are validated when bound.
- Improvements: `SortByDistance` keeps the whole first hit; the validator checks every query.
- Not kept by the core: the last activation result of an ability and the time stamp of an attribute change.

## Moving a project

1. Write the declarations once in Rust (`examples/action_sample/src/rules.rs` is the pattern).
2. Replace each ability script by a type that implements `Ability`.
3. Replace `await` by waits as above.
4. Keep scenes: `AbilitySystemComponent`, `CueNotify` and `GasOverlay` are registered classes.
5. Run `Library::validate` and the debug commands to compare the readings with those of the original.

Frameworks' inspection of a project reports the original's leftovers: script files and references to
them, enabled editor plugins, and binary `.res`/`.scn` files it cannot verify (save those as
`.tscn`/`.tres`). An export refuses the Frameworks development library, and a handwritten game must
export the library its `.gdextension` declares.
