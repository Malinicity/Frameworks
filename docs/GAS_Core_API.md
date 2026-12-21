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
| Effects | `effects::{EffectDefinition, DurationPolicy, Modifier, Component}` | Instant, duration or infinite; periods, stacking, granted tags, executions, cues. |
| Abilities | `world::{AbilityDefinition, Ability, AbilityCx}` | `Ability` is a trait with `activate`, `resume`, `ended`, input hooks. `Flow::Waiting` keeps it active. |
| Library | `library::Library` | Names the declarations (`attribute`, `set`, `effect`, `ability`, `relationships`); a name gives the definition the identity the network and saved state speak. `Library::validate` reports every mistake at once. |
| World | `world::{World, WorldConfig, Limits}` | Capacity is fixed by `Limits`; the hot paths allocate nothing. |

## Run

- `World::spawn(&EntitySetup)` makes an entity; `apply`, `remove_effect`, `add_tag`, `grant`,
  `try_activate`, `commit_ability`, `end_ability`, `advance(delta)` and `advance_turns` drive it.
- Everything that happens is a `world::Notice` heard by a `Listener` (`World::listen`): attribute and
  tag changes, effects added, refreshed or removed, activations, refusals, cues.
- A wait is a value: `AbilityCx::wait(Wait::Delay(s) | Repeat | Until | External | Sync)`, a task of
  your own (`Task`), or a group of them. `World::complete(task, ok)` ends an `External` wait.
- Cost and cooldown are priced at the activation gate and again at commit; the commit is all or
  nothing (`CommitStatus`). `World::set_debug(Debug { ignore_costs, ignore_cooldowns })` switches them
  off for a debugging session.
- Targeting (`targeting::`), cues (`cues::`), signals and events (`signals::`), magnitudes
  (`magnitudes::`), identities (`identity::`) are separate modules with their own tests.

## Observe

`World::observe(entity)` returns attributes, tags with family counts, abilities with cooldown state and
effects as one detached value; `observe::AttributeHistory` keeps the last changes of an entity.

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
| `bind_cue`, `bind_handler`, `CueNotify`, `CueEffectSet` | Cue presentation: scenes, sounds, camera shake and haptic requests, pooling. |
| targeting, tasks, animation | `TargetingService`-style requests and reticles; `MoveTo`, `SpawnActor`, `PlayAnimation` and the other engine waits. |
| `open_net`, `bind_net`, `with_net`, `recent_net_traffic` | A `SceneMultiplayer` carries one `Session`; `bind_net` makes a component a net entity. |
| `GasOverlay`, `run_debug_command` | A label that shows one page of one entity; console lines `gas.list`, `gas.activate`, `gas.attributes`, `gas.effects`, `gas.abilities`, `gas.tags`, `gas.ignore_costs`, `gas.ignore_cooldowns`. |

A complete game: `examples/action_sample` (rules in `rules.rs`, the scenario in `lib.rs`).
