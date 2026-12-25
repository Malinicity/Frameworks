# GAS_Core API

`gas_core` is the Rust port of GAS_Engine. It has no engine dependency: one `World` holds every
entity, and a game talks to it through plain Rust values. `gas_godot` is the adapter that carries
it into Godot; a game links both into its own native library (see `examples/action_sample`).
Everything is written in Rust: abilities, effects, attributes, tags, cues and tasks are declared in
code, never in a resource file or a script.

## Declare

| What | Where | Notes |
| --- | --- | --- |
| Tags | `tags::{TagDeclarations, TagTable}` | Dotted names (`State.Stunned`); a tag is a `TagId`, its parents are its family. |
| Attributes | `attributes::{SetDefinition, AttributeRules, ModifierOp}` | An `AttributeId` is a number the game gives; a set holds base values and the rules that clamp them. |
| Effects | `effects::{EffectDefinition, DurationPolicy, Modifier, Component}` | Instant, duration, infinite or turn-based; periods, stacking, granted tags, executions, cues. |
| Abilities | `world::{AbilityDefinition, Ability, AbilityCx}` | `Ability` is a trait with `activate`, `resume`, `ended`, input hooks. `Flow::Waiting` keeps it active. |
| Library | `library::Library` | Names the declarations (`attribute`, `set`, `effect`, `ability`, `relationships`); a name gives the definition the identity the network and saved state speak. `Library::validate` reports every mistake at once. |
| World | `world::{World, WorldConfig, Limits}` | Capacity is fixed by `Limits`; the hot paths allocate nothing. |

## Run

- `World::spawn(&EntitySetup)` makes an entity; `apply`, `remove_effect`, `add_tag`, `grant`,
  `try_activate`, `commit_ability`, `end_ability`, `advance(delta)` and `advance_turns` drive it.
  Frames never spend turns: the turn manager of the game calls `advance_turns`, or
  `AbilitySystemComponent::advance_turn(turns = 1)` on each component from a graph.
- The rule tables write turns and source attributes. `Effect.Policy` is 0 instant, 1 duration,
  2 infinite or 3 turn-based; a turn-based effect takes `Turns` (1 or more) and a `Period` above 0
  makes it tick once per turn. A `Change` with a `SourceAttribute` is worth
  `Coefficient × source attribute + Amount`, the attribute read when the effect is made.
  `Ability.CooldownTurns` cools an ability down in turns instead of the seconds of `Cooldown`.
  Tables made without these columns read as before.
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
- `commit_ability`, `check_cost` and `preview_cost` answer with an `Rc` written in room the world
  keeps: `Limits::receipts` (64) of each, made when an ability is granted, so a warmed answer does
  not allocate. An answer, its charge or the spec a listener heard stays as it was while anyone
  holds it, and counts against the capacity until it is dropped. With all of them held the answer is
  `CommitStatus::CapacityExceeded` or `CostStatus::CapacityExceeded`: nothing is paid, no cooldown
  starts and the run can commit once one is let go. A game that keeps a history copies the values it
  needs, or declares more receipts.
- Warmed activation, check, commit with its receipt kept, refusals, cooldown commits and custom
  costs allocate nothing (`artifacts/retest/gas-perf/allocations.txt`). A `CustomCost` of the game's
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

The record is version 2. A version 1 record still restores, with no cues, runs or commands, and leaves the delivery order as it is set.

`Derived` is how a system says what it puts again itself; `inventory_core::equipment::Equipment::derived` fills it with what worn items give. So a game saves the entity with it and the bag beside it, and loads in that order: the entity, then `Equipment::restore_bag`, then its state trees.

A restore resolves and checks the whole record and builds what it needs before it touches anything, so a refusal (`RestoreError`) leaves the entity as it was. Then it resets the entity and installs: effects are not applied again (no execution, chain, event, or on-application cue; their lasting cues play), no saved ability is woken by the returning tags, and abilities are granted last. Runs are put on them before any ability starts by itself, so one that activates when granted, while a tag is owned or while passive starts as it would when granted only if the record holds no run of it. A restore that puts runs back cancels no passive run for its conditions, such as a required tag that worn items give, until the entity's first `advance` or `advance_turns` after it; from then on they are judged as usual. So restore the bag and the state trees before the entity's next step (in Godot, in the same handler as `load_state`). If the bag is never restored, or comes later, that step cancels the run (`CancelReason::CancelledByTag`). Until that step a restored run also stands for what its `OwnedTagAdded` and `OwnedTagPresent` triggers start, so a tag the load brings back starts no second one; a tag removed in between, or one that returns after the step, is new. `World::life(entity)` moves at every reset; a receipt taken before it takes nothing back after it.

## Network

`net::Session` replicates entities with an authority: `attach`, `poll`, `receive`, `flush`. A
`net::Transport` carries the packets; `net::Envelope` is the handshake and framing that proves a peer
before its packets are heard. The core never reads a clock or a random number itself: the caller
passes time and nonces.

## Godot adapter (`gas_godot`)

| Item | Purpose |
| --- | --- |
| `install(world, library)` / `shutdown()` | The one world of the process. A game library calls it in the scene stage of its extension entry. |
| `with_world(\|world\| ..)` | Work on the world from any handler; a nested call gets `WorldUnavailable::Busy`, never a second world. |
| `AbilitySystemComponent` | Node. Exports `attribute_sets`; its signals mirror the notices. Granting is done on the world. |
| `save_state()` / `load_state(record)` | The record of "Save and load" as a `PackedByteArray`, from a graph or from code. An `ItemBag` on the same node is left out of it (`AbilitySystemComponent::brought_by`), so save `ItemBag.save_bytes()` beside it and load the state first. |
| `bind_cue`, `bind_handler`, `CueNotify`, `CueEffectSet` | Cue presentation: scenes, sounds, camera shake and haptic requests, pooling. |
| targeting, tasks, animation | `TargetingService`-style requests and reticles; `MoveTo`, `SpawnActor`, `PlayAnimation` and the other engine waits. |
| `open_net`, `bind_net`, `with_net`, `recent_net_traffic` | A `SceneMultiplayer` carries one `Session`; `bind_net` makes a component a net entity. |
| `GasOverlay`, `run_debug_command` | A label that shows one page of one entity; console lines `gas.list`, `gas.activate`, `gas.attributes`, `gas.effects`, `gas.abilities`, `gas.tags`, `gas.ignore_costs`, `gas.ignore_cooldowns`. |

A complete game: `examples/action_sample` (rules in `rules.rs`, the scenario in `lib.rs`).

### Freeing a node while code of the game runs

A listener, an ability or the hook of a cue may free the node it works for, or its body, as their Unreal counterparts may call `DestroyComponent` or `Destroy`. Code of the game runs while the world is at work, which covers abilities, cues and whoever listens to them, and while an adapter emits a signal or calls a hook. Until it ends:

- An `AbilitySystemComponent`, `ItemBag`, `QuestJournal`, `DialogueRunner` or `StateTreeRunner` that is freed leaves its parent at once and its object goes at the end of the frame, saying `is_queued_for_deletion` until then. It holds for any of them, so a dialogue that is giving an item outlasts a listener of the bag that frees their body. A component's entity leaves the world at once, or as soon as the work at hand ends.
- A scene ability is not lost with its component: its node is taken from under it and goes at the end of the frame, as Unreal marks an ability instance as garbage.
- A `CueNotify` that goes with its target does the same, with the child that has its hooks. It is told nothing more.

With no code running, `free` destroys all of them at once, as anywhere in Godot.

Where this differs from Unreal:

- The engine binding refuses `free()` of a node while a function of it runs, which covers its own signals and, for a component, its advance of time each frame. Nothing is destroyed; `queue_free` works everywhere.
- A body freed during a function of a component is freed, and the entity leaves with the object at the end of the frame. The binding reports that it could not tell the component of the move.
- Only these nodes are protected. A targeting reticle freed by its own listener, or a node of the game's own freed under its own code, is destroyed at once.

A node of the game gets the same with `gas_godot::freeing::guard` in `ready`, and `telling` around what it emits or calls outside the world's work. The cases are held by `crates/gas_godot/tests/engine.rs` and `crates/states_godot/tests/engine.rs`.

### Replacing the hooks of a cue

A graph cannot extend `CueNotify`: a library class is not a base for generated code, and its virtual methods reach scripts only. Instead, each hook (`executed`, `play_cue`, `on_active`, `while_active`, `on_removed`) calls the method of the same name on a child of the node named `CueHooks` (`HOOKS_NODE`), when that child has it, in place of its default. The method takes the hook's `CueArgs`. The parent's `default_` method of each hook (`default_executed`, `default_play_cue`, `default_on_active`, `default_while_active`, `default_on_removed`) always does what the hook does with no child, before or after a wait, and never calls the method of that hook (`default_executed` calls the hook `play_cue`, which may be replaced; `default_while_active` does nothing). Calling the hook itself from inside its method also runs the default, but after a wait it is a new call and runs the method again, so ask for the `default_` method then. What `on_removed` takes away (spawned effects, processing) is not replaceable; `default_on_removed` plays the removal set only. A default asked after the cue is over still plays, and what it spawns is freed after `destroy_delay`. A default asked after the node began another playback plays into that one. A graph waits in the handler of a signal of its class, and a timed wait advances only while the child runs: a pooled cue node leaves the tree when the cue is over, so a timed wait still pending then (any begun in `on_removed`) stands still until the pool uses the node again, and goes on into that playback. A node placed by hand stays in the tree and its waits go on. A warmed hook makes no Rust allocation, with a child or without: each keeps the argument list of its call. `crates/builder/tests/cue_hooks.rs` holds both at zero; its counter does not see the allocations of the engine.

### Grants by instance

Every function is one call of the world on the grant it is given. A grant of another entity, a stale one or one that is leaving is refused before anything runs (`false` or `null`; the reason goes to the engine's error list). `GasGrant` holds an `AbilityHandle` and nothing else; it is never saved.

| Class | Signature | Operation | Actor | Success | Refusal | Evidence |
| --- | --- | --- | --- | --- | --- | --- |
| `AbilitySystemComponent` | `grant_ability_ref(name) -> GasGrant?` | grant once | owner | the exact grant | `null` (unknown name, world full or suppressed) | Engine cases in `examples/action_sample/src/audit.rs`; editor graph recorded in `docs/Editor_Retest.md` under "8.12 graph in the real editor" (that graph has no input binding; `crates/builder/tests/routes.rs` binds, confirms and cancels from a graph, in the engine and exported) |
| `AbilitySystemComponent` | `ability_grants(name) -> Array[GasGrant]` | query | owner | grants in order, none leaving | empty | as above |
| `AbilitySystemComponent` | `bind_grant_input(grant, input, exclusive) -> bool` | bind | owner | bound | not this actor's grant, input out of range | as above |
| `AbilitySystemComponent` | `try_activate_grant(grant) -> bool` | activate | owner | admitted | the core's activation error | as above |
| `AbilitySystemComponent` | `activate_grant_on(grant, event, target) -> bool` | activate with event | owner to target | admitted, one call, no second event | foreign grant, absent target, unknown tag | as above |
| `AbilitySystemComponent` | `remove_grant(grant) -> bool` | remove | owner | that grant only, cancelled at once | foreign or stale grant | as above |
| `AbilitySystemComponent` | `confirm_input()` / `cancel_input()` | decide | owner | delivered to the owner, also when called from a signal handler (`&self`); the signals say what the core decided | no entity | as above |
| `GasNotice` | `notice_kind`, `grant_ref`, `activation_number`, `commit_succeeded`, `was_cancelled`, `application_succeeded` | read | none | value of the notice | `-1` or `null` when the notice has no such field | as above |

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

The Rust control of one such graph is `examples/action_sample/src/ask.rs`. Evidence: `crates/builder/tests/network_graph.rs`, a compiled graph on two engines: accepted and replicated; refused for an ability only the authority starts and for an entity of another owner; served again after the replica comes back. The Rust side of the same session calls is `crates/gas_core/tests/gas/net/session.rs`. State a replica predicted from a graph is not journaled: it is corrected when the authority next sends that state. The frame takes what the session noted, so a Rust game reads it with `take_net_notices`, which keeps the last 256, and not from the session.
