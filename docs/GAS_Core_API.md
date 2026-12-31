# GAS_Core API

`gas_core` is the Rust port of GAS_Engine. It has no engine dependency: one `World` holds every
entity, and a game talks to it through plain Rust values. `gas_godot` is the adapter that carries
it into Godot; a game links both into its own native library (see `examples/action_sample`).
Everything is Rust: abilities, effects, attributes, tags, cues and tasks are declared in code, or in
the tables and ability graphs of the editor, which are compiled to Rust. Nothing is read from a
resource file or a script.

## Declare

| What | Where | Notes |
| --- | --- | --- |
| Tags | `tags::{TagDeclarations, TagTable}` | Dotted names (`State.Stunned`); a tag is a `TagId`, its parents are its family. |
| Attributes | `attributes::{SetDefinition, AttributeRules, ModifierOp}` | An `AttributeId` is a number the game gives; a set holds base values and the rules that clamp them. |
| Effects | `effects::{EffectDefinition, DurationPolicy, Modifier, Component}` | Instant, duration, infinite or turn-based; periods, stacking, granted tags, executions, cues. |
| Abilities | `world::{AbilityDefinition, Ability, AbilityCx}` | `Ability` is a trait with `activate`, `resume`, `ended`, input hooks. `Flow::Waiting` keeps it active. One that keeps nothing says `is_stateless`: all grants of its definition share one instance. |
| Library | `library::Library` | Names the declarations (`attribute`, `set`, `effect`, `ability`, `relationships`); a name gives the definition the identity the network and saved state speak. `Library::validate` reports every mistake at once. |
| World | `world::{World, WorldConfig, Limits}` | Capacity is fixed by `Limits`; the hot paths allocate nothing. |

## Run

- `World::spawn(&EntitySetup)` makes an entity; `apply`, `remove_effect`, `add_tag`, `grant`,
  `try_activate`, `commit_ability`, `end_ability`, `advance(delta)` and `advance_turns` drive it.
  Frames never spend turns: the turn manager of the game calls `advance_turns`, or
  `AbilitySystemComponent::advance_turn(turns = 1)` on each component from a graph.
- `press` (an input slot) and `press_action` (a named action) reach the grants bound to them. A grant
  with no run going tries to activate (a `PerActor` one does it in the default `input_pressed`), and a
  running one hears the press. A `PerExecution` grant also starts one more run on every press.
- The rule tables write turns and source attributes. `Effect.Policy` is 0 instant, 1 duration,
  2 infinite or 3 turn-based; a turn-based effect takes `Turns` (1 or more) and a `Period` above 0
  makes it tick once per turn. A `Change` with a `SourceAttribute` is worth
  `Coefficient × source attribute + Amount`, the attribute read when the effect is made.
  `Ability.CooldownTurns` cools an ability down in turns instead of the seconds of `Cooldown`.
  Tables made without these columns read as before.
- `Ability.CostByLevel` and `CooldownByLevel` list one number for each level of the grant from 1,
  in place of `CostAmount` and `Cooldown`. They are written as `Scalable::by_level`, a row of
  values kept in double precision that holds its first and last entry outside its levels; the cost
  is priced at the grant's level and the cooldown's `duration_magnitude` is read at the level it is
  applied with, so `cooldown(handle).duration` is the entry of that level. Turns are not listed by
  level. A level is given at the grant: `GrantOptions::level`, or the level of an effect that
  grants the ability.
- Optional `Effect` columns write stacking (`Stacking` 1 by source or 2 by target, `StackLimit`,
  `StackMagnitude` on by default, `RefreshDuration`, `ResetPeriod`, `Expiration`, `DenyOverflow`,
  `ClearOnOverflow`, `Overflow`) and `Chance`. The tables `EffectTag` (roles `Asset`, `Grant`,
  `Require`, `Forbid`, `Immunity`, `Remove`, `BlockAbilities`, `CancelAbilities`), `EffectGrant` and
  `EffectCue` write the tag components, granted abilities and cues of an effect; `Ability.Tags` gives
  an ability the tags those roles match. A `Change.Caller` tag makes a `SetByCaller` magnitude
  (`Coefficient` × the number, else `Amount`), and `Kit.StateTags` gives the state numbers of a worn
  item under such tags. `Kit.ConsumeAbility` consumes an item through an ability.
  `Change.Calculation` and `Effect.Execution` name a function of a document that computes an amount
  or writes attributes (names of its inputs and outputs in [llms.md](llms.md#imports-effect-tables-kits-saves-dialogue-numbers-and-state-machines)).
  Such a function takes up to 64 inputs and 64 outputs. A lasting effect computes its calculation
  again when an attribute it reads live changes (in the tables those of the target, also one the
  same effect moved; source reads are snapshots). The attribute the row writes is not followed, and
  `World::invalidate(handle)` asks again for what is no capture. `SourceCell_Table__Row__column`
  and `TargetCell_…` capture the attribute a text cell names.
- Optional `Effect` columns `ExecuteOnApplication` also runs a periodic effect when it is applied,
  and `PeriodCaller` (a tag) lets the caller set the period, `Period` otherwise. Both need a
  `Period` above 0.
- An execution is an `effects::ExecutionCalculation`. `rolls` says how many numbers from 0 to 1
  each run reads from `ExecutionContext::rolls`, drawn from the world's `RandomSource` (none when
  it is 0). `Component::Chance` below 1 draws from the same source. See "Random stream" for a
  run that repeats. `ExecutionContext::source_has` and `target_has` ask for a tag or a child of it: of the
  source when the spec was made, of the target now. The effects it lists in
  `ExecutionOutput::conditional` are applied when the execution is committed.
- Optional `Ability` columns: `Graph` names the ability graph class the row runs (no `Effect` or
  `Cue` then). `Triggers` (comma-separated tags) starts the ability on a gameplay event.
  `Activation` is 0 on request, 1 `OnGranted` or 2 `Passive` (a graph only); 1 and 2 take no
  `Target` and no `Triggers`. `NetExecution` is 0 `LocalOnly`, 1 `LocalPredicted`, 2
  `ServerInitiated` or 3 `ServerOnly`. A table without them declares abilities that start on request
  and run locally.
- An `Attribute` with `Clamp` on stays at or above `Min`, at or below `Max` when it is not 0, and
  at or below the current value of the attribute `MaxAttribute` names; lowering that one lowers the
  pool. They become the set's `AttributeRules`.
- Everything that happens is a `world::Notice` heard by a `Listener` (`World::listen`): attribute and
  tag changes, effects added, refreshed or removed, activations, refusals, cues.
- A wait is a value: `AbilityCx::wait(Wait::Delay(s) | Repeat | Until | External | Sync)`, a task of
  your own (`Task`), or a group of them. `World::complete(task, ok)` ends an `External` wait.
- Cost and cooldown are priced at the activation gate and again at commit; the commit is all or
  nothing (`CommitStatus`). `World::set_debug(Debug { ignore_costs, ignore_cooldowns })` switches them
  off for a debugging session.
- `World::reduce_cooldown(handle, CooldownCut::Seconds(s) | Turns(n))` shortens what is left of the
  effects that hold an ability back and leaves their duration; one left with nothing ends at once.
  `World::reset_cooldown(handle)` removes those effects. Both return the number of effects touched.
  A cooldown is its tags, so every ability that shares one is affected; loose tags and effects a
  scope holds are left alone.
- `commit_ability`, `check_cost` and `preview_cost` answer with an `Rc` written in room the world
  keeps: `Limits::receipts` (64) of each, made when an ability is granted, so a warmed answer does
  not allocate. An answer, its charge or the spec a listener heard stays as it was while anyone
  holds it, and counts against the capacity until it is dropped. With all of them held the answer is
  `CommitStatus::CapacityExceeded` or `CostStatus::CapacityExceeded`: nothing is paid, no cooldown
  starts and the run can commit once one is let go. A game that keeps a history copies the values it
  needs, or declares more receipts.
- Warmed activation, check, commit with its receipt kept, refusals, cooldown commits and custom
  costs allocate nothing (checked by `cargo test -p gas_core --test allocations`). A `CustomCost` of the game's
  own gets this by preparing in the `spare` offered to `CustomCost::prepare_in`, found by its type
  (`PreparedCost: Any`), and by answering `true` from `PreparedCost::settle`. One that boxes a new
  prepared cost each time allocates once per commit.
- `World::stage_scope` and `publish_scope` exchange what the scopes of an entity hold (a `ScopeSet`
  asked, a `ScopeHold` as the receipt): counted tags, and effects that only grant tags (`holdable`).
  The change is all or nothing (a `ScopeRefusal` touches nothing) and nothing is told until it is
  published. Only the holder takes it away: removing tags or effects, cleansing and stack changes
  skip or refuse what a scope holds. State trees use it (`states_core`, feature `gas`).
- Targeting (`targeting::`), cues (`cues::`), signals and events (`signals::`), magnitudes
  (`magnitudes::`), identities (`identity::`) are separate modules with their own tests.

## Observe

`World::observe(entity)` returns attributes, tags with family counts, abilities with cooldown state and
effects as one detached value; `observe::AttributeHistory` keeps the last changes of an entity.
`World::cooldown(handle)` is a diagnostic snapshot: its `CooldownState` returns the tags in a `Vec`,
which allocates.

## Save and load

`World::save(entity, catalog, derived)` returns one versioned, checksummed record of at most `MAX_SNAPSHOT` bytes, and `World::restore(entity, catalog, record)` puts it back in place of all the entity holds. The catalog names the attributes (`Library::catalog`), tags are named by the tag table and definitions by their published identity, so an ability or a lasting effect that is not in the library cannot be saved (`SaveError::UnknownAbility`, `UnknownEffect`).

| Kept | Left out, because someone brings it again |
| --- | --- |
| Base values (not meta values) | Current values: they follow from the bases and the effects |
| Loose tag holds | Tags granted by effects, owned by running abilities, held by scopes, or named in `Derived` |
| Effects with level, duration, period, turns, stacks, clock, inhibition, captures, callers, tags and modifiers | Effects of a scope (a state tree) and those named in `Derived` |
| Granted abilities with level, input, dynamic tags and a named source | Abilities named in `Derived` and those an effect that still holds grants |
| Cues started with `add_cue`, with all their parameters | Cues of effects (their effects play them) and one-shot cues, which are not state |
| Queued commands in order, with what is left of each delay, and the delivery order | The record of settled commands, sequence numbers and the parent of a command |
| Running abilities that write their state: context, event, cancelable and committed flags, the state and the cues the run started | Their tasks, which the behaviour arms again |

Also not kept: cooldown predictions, a source that is another entity or a runtime object (a restored effect applied by another one reads no live source), and waits started outside a run.

A run, a command or a cue is written whole or the save is refused (`SaveError::NotResumable` with the ability, `UnsavedCommand` with its sequence number, `UnsavedCue` with its handle): an engine object (`Actor::Object`) other than the body the entity acts from, another entity, a number that is not finite or an ability or effect that another system brings. A `Cancel` or `TargetData` command must name a run that is going. Handles are written as places in the record; one that had already left restores as a handle that names nothing.

A running ability is kept only if its behaviour opts in:

| `Ability` | Called | Default |
| --- | --- | --- |
| `save_run(&World) -> Option<Vec<u8>>` | at save: what the run holds, such as `World::wait_progress` of each of its waits | `None`: the save is refused |
| `load_run(&[u8]) -> bool` | on a fresh instance, before the entity is reset; `granted` follows | `false`: `RestoreError::NotResumable` |
| `restored(&mut AbilityCx)` | once every run is back | nothing |

`restored` arms the waits again with `AbilityCx::resume_wait(wait, progress)`, rebuilds closures, `Task`s and groups, and finds its cues, which have new handles, with `AbilityCx::cues` (adding them again would play them twice). A `Task` of the game's own writes its progress in the state. Neither `activate` nor `commit` is called, so nothing is paid twice, `AbilityActivated` is not told again and activation and task numbers are new. The save is also refused while a run is inside a call or still starting (so a save asked from inside the ability itself fails), when its grant is leaving (`AfterActiveEnd`, as `give_and_activate_once` sets) and when another system brings the grant (`Derived`, a scope).

The body the entity acts from (`World::effect_target`: the bound avatar, which `AbilitySystemComponent` sets to its parent node) needs no reference. A cue, context or hit that names it is written as a marker and restores as the body bound at restore; with none bound it names the entity (`Actor::Entity`), as for an entity that never had a body. So bind the body before restoring.

A restore queues the saved commands once, ahead of any queued while it runs, and none of them runs before it ends. It tells `CuePhase::Add` once for each saved cue (not where cues are suppressed, though the cue is kept). Old `CueHandle`s are dead: `World::added_cues(entity)` lists the cues started by hand with their new ones. Until the restore returns, a save of that entity (from a listener or a behaviour) is refused with `SaveError::Restoring`, and another restore of it with `RestoreError::Restoring`.

The record is version 4; versions 1 to 3 still restore. Version 1 holds no cues, runs or commands and leaves the delivery order as it is set. Versions 1 and 2 name a removed effect or ability by number (`ability #7`), and before version 4 a run of a granted ability is found by its place among the effect's grants only.

What the game no longer has is no refusal: `restore` leaves it out and returns its name (`load_state` warns). That is an attribute, with its contributions and the captured values that no longer fit for it; a tag, with the cues, events and queued commands of that tag (a run goes on without its removed event); an effect or its cooldown, with its modifiers, tags and grants; and an ability, or one a kept effect no longer grants, with its runs and their queued commands.

`Derived` is how a system says what it puts again itself; `inventory_core::equipment::Equipment::derived` fills it with what worn items give. So a game saves the entity with it and the bag beside it, and loads in that order: the entity, then `Equipment::restore_bag`, then its state trees.

A restore resolves and checks the whole record and builds what it needs before it touches anything, so a refusal (`RestoreError`) leaves the entity as it was: a damaged or newer record, one none of whose attributes are known, an attribute the game has and the entity does not, what does not fit the entity, or a run its ability will not take back. Then it resets the entity and installs: effects are not applied again (no execution, chain, event, or on-application cue; their lasting cues play), no saved ability is woken by the returning tags, and abilities are granted last. Runs are put on them before any ability starts by itself, so one that activates when granted, while a tag is owned or while passive starts as it would when granted only if the record holds no run of it. A restore that puts runs back cancels no passive run for its conditions, such as a required tag that worn items give, until the entity's first `advance` or `advance_turns` after it; from then on they are judged as usual. So restore the bag and the state trees before the entity's next step (in Godot, in the same handler as `load_state`). If the bag is never restored, or comes later, that step cancels the run (`CancelReason::CancelledByTag`). Until that step a restored run also stands for what its `OwnedTagAdded` and `OwnedTagPresent` triggers start, so a tag the load brings back starts no second one; a tag removed in between, or one that returns after the step, is new. `World::life(entity)` moves at every reset; a receipt taken before it takes nothing back after it.

## Random stream

`values::RandomStream` is a `RandomSource` whose whole position is one `u64` (SplitMix64, from
`snapshot::splitmix`; draws from 0 up to 1): `new(seed)`, `state()`, `set_state(state)`, and
`randi_range(from, to)` for a whole number with both ends, without bias. A game may hold several,
one per sequence that must not move with another, and keeps their states. `World::random_stream()` gives the one
the world rolls on, or `None` for a source that keeps no state (`RandomSource::stream`). It belongs
to the world, not to an entity, so `World::save` leaves it out: a game keeps `state()` in its own
save and sets it after the entities are restored. The same state and the same calls in the same
order draw the same numbers. In Godot, `gas_godot::engine_stream()` starts one from the engine's
chance (a compiled game installs it), and the component has `get_random_state` and
`set_random_state`.

## Network

`net::Session` replicates entities with an authority: `attach`, `poll`, `receive`, `flush`. A
`net::Transport` carries the packets; `net::Envelope` is the handshake and framing that proves a peer
before its packets are heard. The core never reads a clock or a random number itself: the caller
passes time and nonces.

## Godot adapter (`gas_godot`)

| Item | Purpose |
| --- | --- |
| Ability graphs | A class marked as an ability graph is compiled to a type that implements `world::Ability` through an adapter, with `save_run`, `load_run` and `restored`. See "Ability graphs" below. |
| `install(world, library)` / `shutdown()` | The one world of the process. A game library calls it in the scene stage of its extension entry. |
| `with_world(\|world\| ..)` | Work on the world from any handler; a nested call gets `WorldUnavailable::Busy`, never a second world. |
| `AbilitySystemComponent` | Node. Exports `attribute_sets` and `row_name` (the entity's table row); its signals mirror the notices, and `GasNotice.effect_name()` names the library effect one speaks of. Granting is done on the world. |
| `execute_gameplay_cue_with(tag, location, normal, instigator, magnitude)` | A one-shot cue told where, the way the surface faces, who caused it and how much (`CueArgs`). `location`, `normal` and `instigator` may be null. Peers need the same build. |
| `save_state()` / `load_state(record)` | The record of "Save and load" as a `PackedByteArray`, from a graph or from code. An `ItemBag` on the same node is left out of it (`AbilitySystemComponent::brought_by`), so save `ItemBag.save_bytes()` beside it and load the state first. |
| `get_random_state()` / `set_random_state(state)` | The state of the world's "Random stream", one for the whole game whichever component is asked. False, or 0, and reported when it cannot be reached. |
| `randi_range(from, to)` | A whole number from `from` to `to`, both ends, drawn from that stream; `from`, and reported, when it cannot be reached. |
| `bind_cue`, `bind_handler`, `CueNotify`, `CueEffectSet` | Cue presentation: scenes, sounds, camera shake and haptic requests, pooling. The `sounds` of a `CueEffectSet` play on the audio bus its `bus` property names; empty is `Master`. `volume_db`, `pitch_scale` and `attenuation_model` set how loud, how high and how they fade. Its `max_distance` limits how far they carry from a 3D target; 0 sets no limit. |
| targeting, tasks, animation | `TargetingService`-style requests and reticles; `MoveTo`, `SpawnActor`, `PlayAnimation` and the other engine waits. |
| `open_net`, `bind_net`, `with_net`, `recent_net_traffic` | A `SceneMultiplayer` carries one `Session`; `bind_net` makes a component a net entity. |
| `GasOverlay`, `run_debug_command` | A label that shows one page of one entity; console lines `gas.list`, `gas.activate`, `gas.attributes`, `gas.effects`, `gas.abilities`, `gas.tags`, `gas.scopes`, `gas.ignore_costs`, `gas.ignore_cooldowns`. |

A complete game: `examples/action_sample` (rules in `rules.rs`, the scenario in `lib.rs`).

### Ability graphs

A class marked as an ability graph holds the logic of one ability: events (activated, input pressed
and released, ended, granted, removed), actions (commit, end, apply effect, execute, add and remove
cue, send gameplay event), reads (level, attribute, tag, owner row name) and waits (delay, repeat, condition,
gameplay event, input, confirm or cancel, tag, attribute, effect). The row of the `Ability` table
that names it in `Graph` runs it, and pays cost and cooldown only when the graph commits. The node
that executes a cue takes `Location`, `Normal`, `Magnitude` and `Target Instigates`, and *To Target*
plays it on the target with the owner as instigator.

It runs inside the world, so it reaches no engine object, signal, engine event, timeline, widget,
state machine or remote call; it sends a gameplay event and the graph of that actor answers. The
build refuses anything else (`FC0038`). A cue added by a run is removed by the end of it. A wait for
a gameplay event may name a request tag: the wait is armed first and the owner is then sent that
event, so an answer given at once is heard, and until it is answered the world refuses to save. A
waiting run is saved with its variables and waits; a load ends the run that was there as cancelled
and continues the saved one. A run that waits with another entity as its target makes the save
refuse. Contracts: `crates/builder/tests/ability_graphs.rs` and `ability_equivalence.rs` (graph
against Rust, same observations; the server-initiated policy runs over a network from
a compiled graph in `crates/builder/tests/network_graph.rs`).

Members of `AbilitySystemComponent` that go with them: `press_input(input)` and
`release_input(input)` for grants bound with `bind_grant_input`, and
`send_gameplay_event_about(tag, magnitude, target)`, `send_gameplay_event` about another entity.

### Freeing a node while code of the game runs

A listener, an ability, the hook of a cue or any node of the game may free the node it works for, or its body, as their Unreal counterparts may call `DestroyComponent` or `Destroy`. From the first Frameworks gameplay node on, every node of an extension class takes a hidden internal child named `FreeGuard` as it enters the tree, the game's own as much as Frameworks'. The game writes nothing for it.

- A guarded node that is freed, itself or with an ancestor, leaves its parent at once. Its object goes at the end of the frame and says `is_queued_for_deletion` until then, so nothing that runs on it loses it.
- A component's entity leaves the world at once, or as soon as the work at hand ends. Scene abilities, cue nodes and targeting reticles are guarded nodes; a cue that left with its target is told nothing more.
- A node of an engine class is freed at once, as anywhere in Godot, and so are the engine-class children of a guarded node. Code that goes on after freeing must not touch them.

What differs from a plain Godot node and from Unreal:

- `NOTIFICATION_PREDELETE` can reach a guarded node twice: when it is put off and when its object goes. Cleanup done there must be safe to repeat.
- The engine binding refuses `free()` of a node while a function of it runs, which covers its own signals. Nothing is destroyed; `queue_free` works everywhere.
- A second `free()` in the same frame destroys the node at once, since no function of it can be running then. A component is put off again while its listeners run.
- A body freed during a function of a component is freed, and the entity leaves with the object at the end of the frame. The binding reports that it could not tell the component of the move.

The cases are held by `crates/gas_godot/tests/engine.rs` and `crates/states_godot/tests/engine.rs`.

### Replacing the hooks of a cue

A graph cannot extend `CueNotify`: a library class is not a base for generated code, and its virtual methods reach scripts only. Instead, each hook (`executed`, `play_cue`, `on_active`, `while_active`, `on_removed`) calls the method of the same name on a child of the node named `CueHooks` (`HOOKS_NODE`), when that child has it, in place of its default. The method takes the hook's `CueArgs`. The parent's `default_` method of each hook (`default_executed`, `default_play_cue`, `default_on_active`, `default_while_active`, `default_on_removed`) always does what the hook does with no child, before or after a wait, and never calls the method of that hook (`default_executed` calls the hook `play_cue`, which may be replaced; `default_while_active` does nothing). Calling the hook itself from inside its method also runs the default, but after a wait it is a new call and runs the method again, so ask for the `default_` method then. What `on_removed` takes away (spawned effects, processing) is not replaceable; `default_on_removed` plays the removal set only. A default asked after the cue is over still plays, and what it spawns is freed after `destroy_delay`. A default asked after the node began another playback plays into that one. A graph waits in the handler of a signal of its class, and a timed wait advances only while the child runs: a pooled cue node leaves the tree when the cue is over, so a timed wait still pending then (any begun in `on_removed`) stands still until the pool uses the node again, and goes on into that playback. A node placed by hand stays in the tree and its waits go on. A warmed hook makes no Rust allocation, with a child or without: each keeps the argument list of its call. `crates/builder/tests/cue_hooks.rs` holds both at zero; its counter does not see the allocations of the engine.

### Grants by instance

Every function that takes a grant is one call of the world on that grant. A grant of another entity, a stale one or one that is leaving is refused before anything runs (`false` or `null`; the reason goes to the engine's error list). `GasGrant` holds an `AbilityHandle` and nothing else; it is never saved.

| Class | Signature | Operation | Actor | Success | Refusal | Evidence |
| --- | --- | --- | --- | --- | --- | --- |
| `AbilitySystemComponent` | `grant_ability_ref(name) -> GasGrant?` | grant once | owner | the exact grant | `null` (unknown name, world full or suppressed) | Engine cases in `examples/action_sample/src/audit.rs`; `crates/builder/tests/routes.rs` binds, confirms and cancels from a graph, in the engine and exported |
| `AbilitySystemComponent` | `ability_grants(name) -> Array[GasGrant]` | query | owner | grants in order, none leaving | empty | as above |
| `AbilitySystemComponent` | `bind_grant_input(grant, input, exclusive) -> bool` | bind | owner | bound | not this actor's grant, input out of range | as above |
| `AbilitySystemComponent` | `try_activate_grant(grant) -> bool` | activate | owner | admitted | the core's activation error | as above |
| `AbilitySystemComponent` | `activate_grant_on(grant, event, target) -> bool` | activate with event | owner to target | admitted, one call, no second event | foreign grant, absent target, unknown tag | as above |
| `AbilitySystemComponent` | `remove_grant(grant) -> bool` | remove | owner | that grant only, cancelled at once | foreign or stale grant | as above |
| `AbilitySystemComponent` | `cancel_grant(grant) -> bool` / `cancel_ability(name) -> bool` | cancel runs, grant kept; one grant (UE `CancelAbilityHandle`) or every grant of the name (UE `CancelAbility`) | owner | what can be cancelled ended as cancelled | nothing cancellable running, foreign or stale grant, unknown ability name | `crates/gas_godot/examples/gas_probe/mapped.rs` |
| `AbilitySystemComponent` | `cancel_abilities_with_tag(tag) -> bool` | cancel by tag (UE `CancelAbilities` with tags) | owner | every run whose ability carries the tag or one under it | unknown tag, nothing cancellable | as above |
| `AbilitySystemComponent` | `apply_effect_with_values(name, level, values)` / `apply_effect_to_with_values(target, name, level, values)`, `values: Dictionary[StringName, float]` | apply with any number of caller values (UE `SetSetByCallerMagnitude`) | owner, or owner to target | applied | unknown effect or tag, value not finite; nothing applied | as above |
| `AbilitySystemComponent` | `make_effect_spec(name, level) -> GasSpec?` / `make_effect_spec_with_values(name, level, values)` | spec read of its source now, nothing applied (UE `MakeOutgoingSpec`); Rust `World::make_outgoing_spec` | source | a `GasSpec` | `null`: unknown effect or tag, value not finite, source without an attribute the effect reads | `crates/gas_godot/examples/gas_probe/released.rs`, `crates/gas_core/tests/gas/world/outgoing.rs` |
| `AbilitySystemComponent` | `apply_effect_spec(spec)` / `apply_effect_spec_to(target, spec)`; `GasSpec.set_by_caller(tag, value)` | apply a held spec, any number of times, source gone or not (UE `ApplyGameplayEffectSpecToSelf` / `ToTarget`, `SetByCaller`) | target, or source to target | applied; the source is told while it is there | immunity, requirements, capacity; unknown tag or value not finite | as above |
| `AbilitySystemComponent` / `GasGrant` | `get_ability_level(name) -> float` / `level() -> float` | read the level of a grant (UE `FGameplayAbilitySpec::Level`); Rust `World::ability(handle).level` | owner / any | the level | `0` when not held or gone; unknown name reported | as above |
| `AbilitySystemComponent` | `confirm_input()` / `cancel_input()` | decide | owner | delivered to the owner, also when called from a signal handler (`&self`); the signals say what the core decided | no entity | as above |
| `GasNotice` | `notice_kind`, `ability_name`, `grant_ref`, `activation_number`, `commit_succeeded`, `was_cancelled`, `application_succeeded` | read | none | value of the notice | `-1` or `null` when the notice has no such field | as above |

A graph replaces the hooks of a cue in `crates/builder/tests/cue_hooks.rs`.

### The network from a graph

The same session a Rust game opens with `open_net` and `bind_net`, one call each. Both ends share an entity under the same number; the authority lets a peer ask for it by sharing it again with that peer as owner.

| Member of `AbilitySystemComponent` | What it does | Refusal |
| --- | --- | --- |
| `host_network(port) -> bool`, `join_network(address, port) -> bool` | serve as the authority, or join as a replica | `false`: a network is open, the port is taken or no world is installed |
| `close_network()` | close it | none |
| `share_on_network(id, owner) -> bool` | name the entity `id`; `owner` is the peer that may ask for it, `0` for none | `false`: no entity, `id` not positive or already another entity's |
| `request_activation(grant) -> String` | `run`: activate here. `predict`: activate here, the authority decides. `wait`: only the authority runs it. `refused`: nothing asked | a grant that is not this component's is `refused` |
| `network_peer_joined(peer)` | the node that opened the wire hears each peer it can speak to | none |
| `activation_requested(grant)` | the authority agreed to a replica's request: run it here | not emitted when the entity holds no grant of the ability |
| `activation_answered(accepted)` | the replica hears the decision, on the component it asked about | a time-out is `false` |

A signal raised while the network applies what arrived, such as `tag_added` or `attribute_changed` on a replica, cannot ask the authority: `request_activation` answers `refused` there. Connect that signal deferred. A replica sees an ability the authority started through the tags and attributes it changes; no signal says that it is running.

The Rust control of one such graph is `examples/action_sample/src/ask.rs`. Evidence: `crates/builder/tests/network_graph.rs`, a compiled graph on two engines: accepted and replicated; refused for an ability only the authority starts and for an entity of another owner; served again after the replica comes back; and an ability the authority starts by itself, or runs when asked, seen by the replica without prediction. The Rust side of the same session calls is `crates/gas_core/tests/gas/net/session.rs`. State a replica predicted from a graph is not journaled: it is corrected when the authority next sends that state. The frame takes what the session noted, so a Rust game reads it with `take_net_notices`, which keeps the last 256, and not from the session.
