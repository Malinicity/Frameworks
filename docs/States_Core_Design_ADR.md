# States_Core · Design and implementation decisions

**ADR proposed 21 December 2026 · Rust only · Started by the owner's order, implemented 22 December, closed 23 December 2026 with `release_refused` and native probe allocations `NOT_RUN`**

| Authority | Basis |
|---|---|
| Product | Owner-supplied Frameworks canon 5.13, especially §§1.1–1.3, 3, 5.3, 6.7–6.8, 12.3, 13.2, 20–23. The owner's Rust-only instruction supersedes the remaining scripting permissions. |
| Code | [Frameworks at 80df89d](https://github.com/Malinicity/Frameworks/tree/80df89d41fc76a752b954693e225c612e16414c6). That commit contains canon 5.12. The attached 5.13 is the design input. The state crates were proposed additions there; they exist now as `crates/states_core` and `crates/states_godot`. |
| Baseline | Rust 1.100.1, edition 2024, Godot 4.8, gdext 0.5.6, document schema 10 at the design. State trees write schema 12 or 13. |
| Reference | [Unreal Engine 5.9.0 revision identified in canon §2.1](https://github.com/UnrealEngine/UnrealEngine/tree/3eff67728f3af055923319b71972e86b39cc77bd). StateTree informs hierarchical priorities and shared ancestors. EnvironmentQuery informs staged filtering and scoring. These are modeling references. No new claim of UE execution, source audit or exact parity is made here. |

**Decision.** Compile authored control flow directly into the game's Rust library. Keep the state instance small, let each existing core own its data, and make queries an optional task. A player, boss, menu and chest use the same state mechanism. Only the actor cases require an entity. Ship trees independently of the query work. Neither component may introduce a VM, a second gameplay world, a scheduler that advances GAS, a generic action bus or another content registry.

The design below follows the supplied canon. Appendix A contains editorial proposals for the canon and identifies which ones need approval. New symbols and limits were design choices when proposed, not existing APIs or benchmark results; the **Status** notes say what was built differently and what was not. The repository copy named by §6.8 is this document, `docs/States_Core_Design_ADR.md`. `states_core` and `states_godot` hold deliveries 1 to 5 of §8; §6.4 records what the queries settled, and `docs/Editor_Retest.md` records what is verified and what stays open. Do not maintain two designs.

## 1. What changed and why.

| Defect in the original plan | Resolution |
|---|---|
| Exiting the old path before admitting the new one can strand an actor with neither scope. | Stage only the changed suffix. Validate and reserve before publishing any mutation. Give the transition one commit point. |
| `Grants::undo(&self, …)` and cloneable receipts allow repeated release. A rollback after notifications cannot unsend them. | Make receipts single-use, owner-bound and reusable after successful release. Use GAS staging before callbacks. |
| A save temporarily strips the live actor. Re-entering tasks on load can repeat costs and rewards. | Capture a read-only record at a safe boundary. Restore scope once and resume explicit continuations. |
| A local ability handle or slot number can resolve to another actor or generation. | Separate immutable definition keys from live handles. Verify owner and installation at use. |
| Per-machine recalibration changes query completion ticks. Physics is an external input. | Freeze the work schedule for a build. Replay the same ordered inputs and probe answers in the existing tests. |
| A finished handle was stale before its result could be read. `TopK` was assumed to reserve positions. | Retain terminal results until consumed or canceled. The game owns reservations. |
| An unconditional zero-allocation claim relied on a Rust counter for engine calls. | Measure Rust and native allocations separately. A missing engine measurement leaves the path unverified. |

## 2. Boundaries and authoritative data

Keep the two crates specified by §6.8. One isolates engine-free behavior. The other isolates Godot. Both link into the existing game library. Build no extra game DLL and add no standalone query crate. Use `#![forbid(unsafe_code)]` in both crates. Reuse the game's existing GDExtension entry point.

| Owner | Owns | Forbidden duplicate |
|---|---|---|
| Visual document | Authored states, bindings, task definitions, order and query stages | Editable generated Rust or a second editable model in Iced |
| Generated Rust | Executable decisions, transitions, selection, typed references and compatibility hashes | Runtime parent, edge, instruction or test descriptor tables |
| `states_core::Instance` | Active state, timers, task progress, local slots, event inbox, seed progression and live scope receipts | Stored health, evaluated tag counts, inventory totals, quest or dialogue status |
| GAS and RPG cores | World, entity identity, counts, effects, grants, costs, inventory, mission progress and dialogue session | A state-owned copy or a second call to publish an action already performed |
| Query service | Fixed request slots, work cursor, scratch points and unread answers | Movement, navigation mesh, occupancy, authoritative agent positions |
| `states_godot` | Lifecycle, input conversion, engine calls, connection cleanup and presentation | Selection rules, authoritative blackboard, duplicate world tick or separate installation slot |

Use the following feature structure in `crates/states_core/Cargo.toml`. Gate imports and fields at their actual dependency boundary. A bare tree, its numbers and events, queries with a mock and snapshots compile without GAS or Godot.

```toml
[features]
default = []
gas = ["dep:gas_core"]
inventory = ["gas", "dep:inventory_core"]
quest = ["inventory", "dep:quest_core"]
dialogue = ["quest", "dep:dialogue_core"]

[dependencies]
snapshot = { path = "../snapshot" }
gas_core = { path = "../gas_core", optional = true }
inventory_core = { path = "../inventory_core", optional = true, features = ["gas"] }
quest_core = { path = "../quest_core", optional = true, features = ["inventory"] }
dialogue_core = { path = "../dialogue_core", optional = true, features = ["quest"] }
```

Use the existing workspace package fields and lints. Decided in delivery 2: the scope receipt is the `ScopeHold` of `gas_core`, the owner of the counts and handles it covers, so scope support needs only `gas`; `Grants` stays what equipment and rewards bring, and `inventory`, `quest` and `dialogue` arrive with the tasks that use them. It cannot silently ignore a requested scope. Diagnose an unavailable capability at compile time. Decided in delivery 3: `inventory` and `quest` features were not needed; a tree names actions with `dialogue_core::Action` (part of the `gas` feature) and the host answers them through the runner that already performs them for dialogues. `Do` and `Talk` tasks and item or quest conditions therefore need the game tables a dialogue needs; a tree without them runs on the world alone. Keep `Entity` and gameplay `Tag` slots behind `gas`. Core-local events use a typed `EventId`, with a compiled binding to GAS tags when needed.

**Status.** The block above is the proposed manifest. The built one declares a single feature, `gas = ["dep:gas_core", "dep:dialogue_core"]`.

**One installation.** The generated game binds the selected compiled tree to the native runner at construction or before start. Pass a static implementation reference and typed IDs through Rust. A scene-created runner uses the generated game binding before its first tick. Unbound runners refuse to start. Resolve RPG data only if requested through the existing owners. Do not add a states field that requires constructing an RPG host for a standalone tree. Do not duplicate the `rpg_godot` content slot, `install` or `forget`. Neither existing adapter depends on `states_godot`. Reject replacement during a loan. Disconnect, stop and invalidate outgoing runners before unloading their library. Rebind from the new installation. A callback must validate the generation before touching any old code or data.

**Status.** The generated library installs its trees and queries with `states_godot::install` and removes them with `forget`. A runner finds its tree by the `tree_name` set on the node.

**One gameplay boundary.** Resolve names once at admission. GAS tasks use the installation's tag table, stable content IDs and the owner's exact active grant handle. Conditions may test tags, query matches, attributes, ratios, activation eligibility, item counts and quest status through read-only views. A successful eligibility check never authorizes bypassing the activation gate. Read the current value when evaluating a condition. An unmapped key, absent component, invalid denominator, missing target or stale grant yields a typed error. Never substitute zero, the first ability with that name, or the initiating actor. Dispatch activation through `World::try_activate`. Dispatch cues, events, quest inputs and dialogue requests through their existing owning APIs. A dialogue request goes to the owner's existing session. The tree stores only the binding or continuation it needs.

**Status.** Activation eligibility is the read-only `ready` variable. A tag condition asks for all, any or none of a list; "query matches" was read as that match, and a spatial query answers through its task succeeding or failing. There is no nested tag expression.

## 3. Compiled trees

### 3.1 Representation and limits

Generate a state enum, typed slot access, evaluator functions and straight-line entry, transition and exit code for each tree. Emit a Rust `match` over the active leaf. The compiler resolves priorities and the common prefix for every reachable source and selected destination. Share generated functions for identical suffixes when useful. An enum dispatch or direct function call is sufficient. Do not allocate trait objects per agent, walk a parent list at runtime or interpret rule records.

Use the same compiled path for handwriting Rust and visual authoring. A generated match on the selected `TreeId` provides the static implementation reference at binding time. The instance owns lifecycle and budget checks, so invoking a generated method cannot bypass admission, cleanup or limits. Keep generated entry points internal to the normal caller contract.

| Initial limit | Value | What counts |
|---|---|---|
| `MAX_DEPTH` | 8 | Simultaneously active levels, including an expanded linked path |
| `MAX_TASKS` | 16 | Total active task slots across that path |
| `MAX_EVENTS` | 16 | Accepted events awaiting examination, including callback posts |
| `MAX_SLOTS` | 32 | Typed slots, including evaluator outputs and any linked locals |
| `MAX_CHAIN` | 8 | Committed transitions in one tick across the whole instance |
| `MAX_POINTS` | 256 | Generated candidates before filtering, per request |

These initial limits retain the draft's working sizes. Verify boundary and one-over cases. Derive maximum scope storage from the compiled path and GAS limits. Set simultaneous query capacity once from the consumer's admitted workload. Reject zero capacity for an enabled service, arithmetic overflow and memory exceeding its configured allowance before creating it. Do not reserve a point pool in every tree. Bound total authored states, expanded paths and emitted work with existing compiler limits. Depth alone does not bound output size.

**Linked trees.** Compile acyclic calls as a statically resolved subtree with call-site-specific identity. Map parameters and results explicitly. Child completion returns one result to the calling task on the next evaluation. A parent interruption exits the child first. Reject recursion, unresolved links, excessive expansion and active-path capacity overflow. No run-time linked instance pool or extra recursion budget. Count the expanded content in the caller's hash.

**Slots.** Use bool, signed integer, finite `f64`, two- or three-component vector and the feature-gated identities. Distinguish local persistent values, transient task state and evaluator outputs. Derived slots are valid only for the current observation and cannot be authored or restored as independent values. Use the existing visual numeric representation at the document boundary. Convert to engine precision only in the adapter with finite and range checks.

**Status.** A tree declares up to 32 variables: flag, whole number, number, place, actor, and the read-only `attribute`, `ratio`, `items` and `ready`. An actor is named by the game and never saved. Linked trees are expanded at compile time; a linked variable is bound by reference or starts over on each entry.

### 3.2 Selection, time and events

1. `start` validates bindings and capacities, selects the root and a complete initial leaf and uses the transition commit of §4. Failure leaves the instance stopped. A second start on a running instance is refused. A successful `stop` is idempotent.
2. Reject negative, NaN or infinite delta before changing anything. Zero delta still processes events. Add delta once to levels active at tick entry, with finite saturation at `f64::MAX`. Count elapsed time once per level. A newly entered task receives zero elapsed time on its first pass. Re-entered levels start at zero. Never apply the same delta again to a new leaf or linked subtree.
3. Evaluate read-only conditions in declared dependency order. Reject evaluator dependency cycles and multiple writers. Select children in authored order by default. For highest utility, require finite scores and break ties by authored order. For weighted selection, admit nonnegative integer weights with a checked positive total. Draw once from a tentative seed and commit the seed only with the selection. A child without an eligible path is skipped. With no viable destination, try the next eligible transition. An operational refusal of a selected transition ends this evaluation.
4. Examine at most the oldest event already queued at tick entry. Priority is `Critical`, then `High`, then `Normal`. Within each, try the leaf before ancestors and preserve authored order per level. A critical root death rule therefore precedes an ordinary leaf action. Triggers are `OnTick`, `OnDelay` at or after the threshold, `OnEvent` with a matching ID, and `OnCompleted` or `OnFailed` from the previous task pass.
5. Consume the event once when committed by its matching transition. Keep it queued on operational refusal or if a different trigger wins. If no transition wins and an event was examined, report `Unhandled(event)` and remove it. A callback post is visible next tick at the earliest. Stop returns outstanding events to the caller or reports explicit cancellation for each one. A full queue returns `EventFull` to its caller, which retains responsibility for that event. Suppress only the same instance's scope-origin echo. Preserve independent events arriving in the same callback.
6. Resolve additional immediate choices only on an explicitly authored immediate edge, including follow-transition selection. Re-evaluate relevant reads after each committed transition. For an immediate edge use only its current guard and entry selection, never a previous task outcome or a consumed event. Never reoffer this tick's event or charge elapsed time again. Reject unconditional immediate cycles at compile time, including cycles through links. Before a ninth eligible transition return `ChainLimit` with the last committed path intact. Exactly eight followed by quiescence is valid.
7. Tick the final active path once, root to leaf, tasks in authored order. Newly admitted tasks start on this pass. A task returns `Running`, `Succeeded` or `Failed(reason)`. Once terminal it does not execute again. A level fails on the first failed required task and completes when all required tasks succeed. A taskless leaf stays active unless explicitly completed. No terminal status can repeat a completed side effect. A root success without an outgoing handler completes through normal cleanup. A group completes when the selected child and all its required tasks succeed. Failure of either fails the group. On failure skip the remaining dependent work, propagate failure and try the authored failure edge on the next evaluation. With no handler, terminate through normal cleanup and report the cause.

**Status.** The State Tree panel and the document name the triggers of point 4 `tick`, `after`, `event`, `succeeded` and `failed`; `now` is the immediate edge of point 6.

**Reselection.** A target on the active path with `reselect = false` is ineligible and cannot starve another rule. With `reselect = true`, exit through the target inclusively, then select and enter it again. A sibling transition preserves shared ancestors, timers, running tasks and receipts. A rejected transition preserves the old path and its progress at the decision boundary. Time already admitted, previously committed transitions and completed external actions remain committed. Return this distinction to the caller. Do not retry an entire tick.

**Example.** From `Alive/Combat/Attack` to `Alive/Combat/Recover`, exit only `Attack`. A root death transition to `Dead` exits `Attack`, `Combat` and `Alive` in order. A refusal entering `Recover` leaves the original attack and its counted tags intact. The next tick cannot pay for the attack again.

## 4. Atomic scope changes

The first implementation dependency is a narrowly scoped correction to the existing grant path. At 80df89d, [equipment/grants.rs](https://github.com/Malinicity/Frameworks/blob/80df89d41fc76a752b954693e225c612e16414c6/crates/inventory_core/src/equipment/grants.rs) had a cloneable `Grants`, `undo` borrowed the receipt and release failures were ignored. Source read on 21 December 2026 shows that `Grants` is no longer `Clone`, `undo` consumes it and returns what could not be released in `UndoError`, and its `EntityId` owner carries the issuing world. `bring` still allocates new vectors. In [world/publish.rs](https://github.com/Malinicity/Frameworks/blob/80df89d41fc76a752b954693e225c612e16414c6/crates/gas_core/src/world/publish.rs), public tag operations already publish notices. Simply combining those public calls cannot make a path switch atomic.

### 4.1 Eligible scope

- One `gas_core` `ScopeHold` receipt per active level that owns a scope. Keep it in the instance. A shared ancestor retains its exact receipt. A definition stored at installation contains owned data. Construct the borrowing `Bundle<'_>` view only while using those data.
- Permit counted tags and independently removable, infinite, nonperiodic effects whose only persistent outcome is tag ownership. Verify the complete definition. Exclude stacking or merging, timed or instant effects, external purge, conditional inhibition, granted abilities, modifiers, costs, callbacks with side effects, gameplay events, chains and cues on application or removal. Reject unsupported definitions at compile time and again when binding handwritten content. Preserve the active effect and its handle for an accepted effect. Silently converting it into a loose tag changes observable semantics.
- Arbitrary activation, paying a cost, opening a dialogue, emitting a cue and starting a query are tasks after commitment. They are never speculative entry or exit callbacks. A successful action followed by a failed notification stays successful. Expose the delivery failure separately.
- Preserve GAS ownership of counts. When an operation can clear or replace a counted hold independently, require a provable ownership check at release. Require owner-bound release of scoped contributions. Loose removals cannot consume protected contributions. A nonzero count alone cannot prove ownership after clear and re-add. Use removal invalidation in GAS. If the current mechanism cannot distinguish a destructive reset from a normal decrement, advance a per-tag reset generation in the existing tag owner on destructive replacement. Bind the receipt to that generation at admission. Do not invalidate a hold just because another source normally increments or releases the same tag. Never decrement another source's contribution. Do not maintain a shadow count table in States.

### 4.2 Commit protocol

| Step | Exact responsibility | Failure boundary |
|---|---|---|
| Select | Generated Rust computes the entering and leaving suffixes, tentative selection and required local capacity. No actor mutation or callbacks. | Retain the old selection, seed, pending work and receipts. |
| Prepare | Validate live owner, world generation and all exiting receipts. Check final exact tag and family counts, effect handles, limits, scratch room and notice space for the entire suffix. Account for released capacity. | A typed refusal has no visible mutation. A full actor may exchange equal-sized scopes. |
| Stage | In GAS, use the existing internal grant, tag and effect paths to prepare the bounded changes without dispatch. Preserve original positions and handles until success is certain. | Discard tentative work on failure. No callbacks, revisions, tag transitions or query cancellation escape. |
| Commit | Complete all fallible work first. Retire outgoing tasks and query ownership leaf first. Transfer receipts and enter the new suffix parent first. Install new timers and the tentative seed. No user callback can observe a half-changed path. | Beyond this point report a committed outcome. Do not undo by replaying gameplay. |
| Publish | Release mutable borrows. Publish committed notifications in the established GAS order, followed by the tree change. Revalidate generation and owner after reentrant work. | A listener may queue future work. A stale listener cannot modify the replacement. |

In `crates/inventory_core/src/equipment/grants.rs` keep live receipts non-cloneable and bound to owner and issuing world, reserve storage at admission, and clear retained storage only after successful release or confirmed destruction of the same owner. Adapt equipment, reward and dialogue call sites together. A move transfers ownership. A repeated release cannot mutate the world. Never solve a borrow error by cloning a receipt.

In `crates/gas_core/src/world/{publish,commit,removal,room}.rs` constrain the change to this supported operation. Reuse the private receipt and deferred notification mechanisms. `World::room` is a capacity hint. `publish_nothing` discards notifications, but cannot reverse mutations. Validate entity generation before accessing a slot. A late failure must restore counts, revisions, effects and handles exactly or be made impossible by a verified preflight. Test that a shared tag does not transiently disappear when ownership changes. Do not clone `World`, add a transaction service, or bypass the normal effect rules.

**Stop and teardown.** Exit leaf first on normal transition, parent interruption, failure, linked return, stop, owner removal and installation shutdown. Cancel only work owned by the outgoing task. Free each scope once. If a live release refuses, keep the outstanding receipt and return a cleanup error. Do not reuse its slot. If the owner was already destroyed, validate its generation and discard the stale receipt without acting on a replacement entity. An unresolved ownership or atomicity case blocks acceptance of scoped transitions.

**Status.** Built in `crates/gas_core/src/world/scope.rs` as `ScopeHold`, `stage_scope` and `publish_scope`, with protected holds in `TagCounts` and the entity epoch telling a reset; there is no per-tag reset generation. An authored state holds tags only; holding effects is open to a handwritten tree. The `Grants` reservation of §4.2 was not built: the scope receipt is `ScopeHold` (§2), and `Grants::bring` still allocates. A kept ancestor's scope is not applied again after its entity is reset under a running tree. `release_refused` has no engine test and is `NOT_RUN`, accepted by the owner as a defensive branch not reachable from Godot.

## 5. Snapshots without mutating live state

Use `snapshot::Writer` and `snapshot::Reader` from `crates/snapshot/src/lib.rs`. Keep the existing `FWSN` envelope. Use kind `u32::from_le_bytes(*b"STS1")`, version `1`, a checked upper size derived from admitted limits and exact end-of-input. This is a cold operation.

**Save boundary.** Capture after a completed tick, outside callbacks, publication and a scope transaction. Never call `release_scope` to save. A failed write leaves the live actor unchanged. The actor owner saves its persistent data separately, excluding the transient contributions to be reconstructed from the active path. A game with a world serializer must exclude those exact contributions in its read-only projection. Network replication snapshots are not presumed to provide this contract. If ownership cannot be separated, return `ScopeProjectionUnavailable`. Never strip and reapply live grants as a workaround.

| Write in a fixed order | Validate on read |
|---|---|
| Stable tree ID, semantic hash, active leaf and linked call-site identities | Correct kind, version, tree, hash and a legal expanded path. Use generated matching to recover its ancestors. |
| Active level count, elapsed seconds as `f64` bits and progress of each active task by stable ID | Exact depth, finite nonnegative time, expected task layout, consistent statuses and legal continuation data |
| Persistent local slots with typed identity and value, integer mixer state, request sequence and pending events in FIFO order | Unique known IDs, legal values, checked bounds and remaining bytes. Resolve stable bindings through the destination installation. |

Exclude receipts, Godot object IDs, transient entity or ability handles, evaluator outputs, query buffers and pointers. Persist tag and event keys by their compiled semantic identities. An entity reference needs an existing stable save identity resolved by the game. Refuse an unresolvable required reference. Never persist an instance slot as an identity.

**Task resumption.** A completed spend, grant, event or other one-shot action remains completed. Resume a wait with its remaining progress. Rebind an active dialogue only after its owner restores the matching session. Never open another session as a side effect of loading. For an unfinished or unread spatial query return `BusyQuery` from save and retry after a result is consumed or the game explicitly cancels it. No implicit cancellation, reroll or serialization of the physics world. A task with no valid continuation must report `NotResumable` before writing anything. A full-context checkpoint requires the service to be idle. Reset its scheduling cursor at each idle boundary so a restored idle service and an uninterrupted one start identically.

**Restore.** Decode and validate into temporary local data first. Restore the persistent owners and required bindings before attaching the tree. Reconstruct the requested path directly, skipping random selection, task entry and gameplay actions. Use §4 once to replace the existing suffix or attach the saved scope to a clean actor. A retained matching prefix keeps its receipts and receives the saved progress. Recompute derived reads before the next decision. On refusal retain the currently live instance. A full game load must prepare the replacement actor privately and publish only after all participating components accept. A tree restore cannot roll back a world the caller already replaced.

Use the existing compiler's length-delimited `Fnv` identity convention for compatibility. Hash the stable semantic encoding of IDs, ordering that affects behavior, triggers, guards, tasks, typed slot defaults, bindings, referenced scope definitions, reachable linked trees, referenced queries, execution order, mixer version and budget profile. Include changes that reinterpret keys. Exclude canvas position, display-only labels, transient handles and unrelated content. Checksum detects damage. It cannot prove semantic compatibility. Return `Changed(tree_id)` on mismatch. A clean start is an explicit game decision, never an automatic fallback.

**Status.** Built in `states_core/src/instance/persist.rs` (`STS1`, version 1); `states_godot/src/save.rs` seals the record with the seed, accepted requests, mixer and query budget. `BusyQuery`, `NotResumable` and `ScopeProjectionUnavailable` do not exist by those names: `record_refusal` answers `busy`, `incompatible` or `refused`, and a tree restored without its dialogue fails that task. A linked tree is saved as part of the expanded tree, without separate call-site identities.

## 6. Spatial queries

### 6.1 One bounded service

Allocate one service per participating simulation context, outside the tick. A game without queries creates none. The host advances it once per simulation step, regardless of runner count. Use one preallocated slot array with a rotating cursor. Avoid a queue plus another index of the same requests. Each handle contains the service identity, slot and generation. Bind it to the requesting owner, task and installation. Advance generations with checked arithmetic and retire an exhausted slot before it can alias another request.

| State | Operation and result |
|---|---|
| Free | `request` validates finite inputs, dimension, work profile and owner. Reserve one slot or return `Full` without changing seed or request order. |
| Running | `poll` reports pending. A probe result is applied only if the handle, owner, request revision and stage still match. |
| Ready | Keep `Best`, ranked candidates, `Empty` or a typed failure until `take`. Inspecting readiness does not release the result. |
| Consumed or canceled | Release once. Reuse invalidates the prior handle. A stale poll, take or cancel returns `Stale` and never alters a newer request. |

Cancellation prevents further work after the current indivisible engine call. Discard a late result. A synchronous call already underway cannot be uncalled. Release unread results when a task exits or its owner disappears. A full service is distinguishable from a valid search that found no candidates. Before consuming a ranked answer, check the destination capacity. A refused copy leaves the result available.

**Status.** The service holds 32 slots, a set capacity rather than a measured one. `states_godot` creates it for the first request and for nothing else, so stopping or restoring a tree in a game without queries creates none (`stopping_a_runner_makes_no_service` in `states_godot/src/queries.rs`).

**Task interface.** `RunQuery` requests once after state entry. While pending, return `Running`. On success, copy a single point or a bounded ranked slice into the task's admitted result storage and export the chosen typed output. Require an explicit rank for a single-point binding from `TopK`. On `Empty` or refusal, return the corresponding failure for the authored fallback. Cancel on exit. A transient ranked result cannot be saved as a single stable point.

### 6.2 Generated work and scoring

Use a reserved contiguous buffer of plain points first. Each point contains finite coordinates, yaw, score, generation index and a live flag. One length and one capacity suffice. Plane uses two coordinates. Space uses three. Define units and axes in the query binding. Reject mismatched dimensions, invalid ranges and invalid geometry. A structure of arrays or packed liveness bitmap is justified only by a measured improvement against this baseline.

Generate one Rust stage enum and resumable `match` per query with stage, point cursor and any partial aggregate. The generated code calls typed functions. It never iterates a description of tests. One authored generator chooses ring, annulus, grid, cone or points around matching entities. Require bounded candidate counts. Visit entities in stable identity order and assign generation indices before filtering. Never take the first arbitrary subset of engine enumeration results. Reject excessive candidates without truncation.

- Freeze the request's origin, orientation, target and seed at admission. Mark changing environmental observations with the simulation step at which the probe answered. An agent should validate a selected destination before movement if the environment can change.
- Preserve dependencies when ordering work. Projection changes a position, so distance, height and line of sight intended for the projected point must follow it. Treat a position change, explicit ordering constraint or observation dependency as a barrier. Within an independent block, compile cheap rejection tests before expensive ones and scoring. Split a combined test only if its observed value is reused. Never issue a second engine call to score the same observation.
- For a normalized scalar `u` use `clamp((value - low) / (high - low), 0, 1)` with finite bounds and `high > low`. Linear, inverse-linear, square and constant yield `u`, `1-u`, `u*u` and `1` respectively. Use the weighted mean of enabled scores, fixed accumulation order, finite nonnegative weights and positive total when scoring is requested. For filters alone, every survivor ties. Reject nonfinite intermediates. Filter failure eliminates the point. Engine unavailability is a typed failure.
- Order by descending score then ascending generation index. `Best` returns the first. `TopK(k)` requires `1 ≤ k ≤ MAX_POINTS` and returns at most the remaining count. `RandomFromTopPercent(p)` requires integer `1..=100` and selects among the first `ceil(n*p/100)` survivors with the seeded mixer. Zero survivors yields `Empty`. A list of candidates gives no agent exclusive ownership of a position.

### 6.3 Deterministic work and engine boundary

Use a versioned integer work profile shared by build, simulation and replay. Include the queue capacity, work budget and cost table in its identity. A fixture can start with costs of 1 for a point operation, 8 for an overlap, 32 for a ray and 64 for a navigation call, with 128 units per step. These are test inputs only. Publish production values only after measurement. Charge generation, inspection, filtering, scoring, physics, navigation, ranking and final selection. Give every indivisible operation a positive cost. Reject a profile whose largest indivisible operation exceeds the tick budget. Begin at the rotating cursor, visit live requests in stable slot order and advance at most one charged operation per visit. Resume at the first unaffordable operation next tick with a fresh budget. Bound empty-slot scanning to one full pass without progress. Do not accumulate unused credit or change costs from frame time.

Use one versioned SplitMix64 mixer with explicit wrapping addition and multiplication. The first two outputs from state zero must be `0xe220a8397b1dcdaf` and `0x6e789e6aa1b965f4`. Derive a request-local seed by folding the admitted instance seed, tree ID, task ID and accepted request ordinal in that order, applying one mix after each XOR. Include the generation index for per-point jitter. Map a draw to a positive bound via the high 64 bits of its widened unsigned product with the bound. This uses constant work and has a small discretization bias for non-power-of-two bounds. Keep tentative draws separate from committed state. Independent request scheduling must not consume another agent's random sequence. Choose the same discrete tie rule in both authoring modes. Precompute fixed geometry constants where possible. For replay, supply the same ordered observations, finite deltas, seed, profile, initial state and physics/navigation results. Compare candidate identity, outcome, work consumed, completion tick and resulting state. Never claim independent live physics is bit-identical across platforms from a work counter alone.

**Status.** The query's random pick uses the widened product; the weighted child draw of a tree uses the remainder of the mixed seed by the total weight. No generator jitters its points.

Define a narrow `Probe` port with `visible`, `overlaps`, `project` and `path_cost`. Distinguish a blocked ray, no route, unready map, stale world and engine failure. Make mask, self-exclusion, obstacle policy and target explicit. A wall without an ability component can still occlude. A missing direct-space state must never be treated as clear sight. A projected point and a reachable path are separate facts.

In `crates/gas_godot/src/targeting/service.rs` the public helpers return `TargetData`, create parameter objects and collect candidates. Reuse the low-level physics work and filtering rules. Add a narrow typed result path there only where an empty target set loses a required distinction or measurement exposes an allocation. Implement navigation in `states_godot` using the corresponding 2D/3D server. Check the actual custom bindings at build time. Prepare request values, release borrows, probe on the engine's valid physics thread, then revalidate and apply. Never hold `with_world`, an instance borrow or a service borrow across an engine callback.

**Measurement.** Use deterministic mock probes for pure Rust tests. Measure real 2D/3D calls independently with engine allocation evidence and a Rust allocation counter. Warm resources, exercise hits, misses, refusals and cancellation, retain raw samples and p50/p95. A Rust global allocator cannot establish the engine's native allocation count. Pooling the input object says nothing about result allocation. Unmeasured or allocating warmed probe paths remain open under §3. The connected-signal exception does not cover probes. Calibration informs the next published profile. It never changes the current profile on a faster or slower machine.

**Status.** `states_godot/src/probe.rs` implements the probes itself and does not call the `gas_godot` targeting service. p95 was measured and the profile published (§6.4). Rust allocations were zero in every measured case; the engine's native allocations were not measured and stay `NOT_RUN`, accepted by the owner.

### 6.4 What deliveries 4 and 5 settled

- **Scoring and order.** The generated query runs the tests of each block between two projections by cost (arithmetic, overlap, ray, path), a filter before a score of the same cost. The query panel shows that order, and the query hash covers it.
- **Projection.** A 3D point projects onto the navigation map within 10 cm to the side and 10.24 m up or down, the values of Unreal `FEnvTraceData` at the canon pin; a flat world uses a 10 unit side margin. Room is asked for just above the ground. A path counts only when it ends at the goal.
- **Results.** A task succeeds when the answer holds at least one place. The runner keeps the ranked places and `query_points(name)` reads them; a task can also leave the first place in a tree variable. An unread or canceled request is released when its state is left.
- **Clock and order.** A tree that runs a query is driven by the physics clock. The first runner to advance in a physics frame spends the budget once; each runner then collects its own answers before its tick, in scene order. A request made during a tick is first worked on in the next frame.
- **Determinism.** A service with no request held starts its next round at the first slot, so an idle pause leaves no trace in what follows.
- **Saving.** `save_state` refuses while a query is at work, asked by a task or by hand, while it acts, and while an event or a task answer waits to be taken. `record_refusal` tells busy, incompatible and refused apart. A record is taken only by the same tree, mixer and query budget.
- **Seeds and clock.** Draws start from `seed`; 0 takes it from where the node stands in the scene, and a restored record keeps its own. A runner advances once a frame of its clock.
- **Work profile.** 32 requests, 1000 units a step, one unit a microsecond of measured p95: point 1, overlap 3, ray 3, projection 16, target lookup 12, path 167. Measured by `what_the_probe_calls_cost`; raw samples in `artifacts/retest/states/probes/`. The fixture costs of §6.3 stay test inputs.
- **Debug view.** `StateTreeRunner.show_queries` labels every candidate where it was judged, with its score or the test that dropped it, and marks the kept ones. It exists in a debug build only and replaces the disposable preview scene of §7.1.

## 7. Authoring, compilation and Godot

### 7.1 Document and editor

- In `crates/visual/src/semantic/content.rs` extend `Held` with `StateTree` and `Query`. Put their data beside `content/{dialogue,timeline}.rs`. Use `Content.id` for the document-local symbol. Scope each internal ID to its owning definition. Persist next-ID counters for states, transitions, tasks, slots and stages. IDs survive reorder and rename. Duplicate remaps internal references. Deletion leaves a diagnostic on a broken reference. Reject counter exhaustion, duplicate IDs and inconsistent parents.
- In `crates/visual/src/document/dialect.rs` add support for schema 11 **if still free**. Select it ahead of schema 10 only for documents requiring the new syntax. Preserve the oldest-compatible-schema policy for existing documents. Extend `document/{encode,decode}/contents.rs` together. Older documents acquire no synthetic state data. A new record under an old header is invalid. Check round trips, stable bytes, future-version refusal, backup and recovery. Stable IDs alone do not implement three-way merge. Test independent edits, conflicting order and delete-versus-reference with the existing merge behavior.
- Use `crates/visual/src/authoring/contents.rs` and existing refactor, reference and history paths. One user operation produces one undo step. Preserve selection and focus on validation failure or undo. In `crates/editor/src/studio/contents/` reuse `rows.rs`, `sheet.rs`, `strip.rs` and the interactions of `talk.rs`. Show an indented tree, keyboard and pointer reordering, typed target picker, inspector, visible priority and changed scope. Show one query generator and ordered test rows with cost, dependency barriers, filter/score mode, curve and weight. Expose the effective order. No alternate free-form editor.
- Preview the actual compiled query in a disposable Rust/GDExtension scene. Display survivor score, rejection reason, selection and active path from bounded debug data. Do not rerun a simplified scoring formula in Iced. Disabled diagnostics have no per-tick work. Attach diagnostics to document, definition, local ID and field. Preserve editable invalid drafts while blocking an incompatible current build.

**Status.** Built as `Held::StateTree` and `Held::Query`, edited in the State Tree and Query tabs. Schema 11 went to the dialogue trade: trees write schema 12, or 13 for what its first form cannot hold. States, tasks, rules and variables take identities from one counter per tree, and query tests from one per query. `StateTreeRunner.show_queries` replaced the preview scene (§6.4).

### 7.2 Compiler and packaging

The following are real integration points in the audited code. Fix a shared mechanism once if the earlier audit patch has already landed.

1. [compiler/src/lib.rs](https://github.com/Malinicity/Frameworks/blob/80df89d41fc76a752b954693e225c612e16414c6/crates/compiler/src/lib.rs#L96) took the first document at 80df89d. [host.rs](https://github.com/Malinicity/Frameworks/blob/80df89d41fc76a752b954693e225c612e16414c6/crates/compiler/src/host.rs#L288) required item, bag and quest data. [link.rs](https://github.com/Malinicity/Frameworks/blob/80df89d41fc76a752b954693e225c612e16414c6/crates/compiler/src/link.rs) detected declarations in emitted text and built two tag tables. Source read on 21 December 2026 shows that the compiler now reads every input document, finds content through typed tables in `written.rs`, admits one content provider and builds one tag table. Core content still needs item, bag and quest data. Do not reintroduce the old behavior. Resolve reachable definitions through the existing compilation input and qualified document identities. Reject duplicate owners and ambiguous bindings. Produce typed presence information from `written.rs` before emission. Do not scan generated strings for function names.
2. In the compiler add cohesive tree and query emitters beside `dialogue.rs`. Validate hierarchy, entry reachability, condition and task types, target visibility, link expansion, resource bounds, scope definitions, numeric ranges, dimension, probe availability and work progress. Distinguish structural impossibility from a condition that might be false in play. Generate direct branch code and a source map for state, transition, task and query-stage IDs. Map the emitted source to real debugger locations.
3. In `link.rs` emit a direct typed binding for a runner selected by the authored game. A state-only game must compile without calling the RPG host constructor or creating placeholder tables. A combined game receives the existing world’s bindings and single tag table. Bind each grant against its owning actor when admitted, never through a shared table of active handles. In a state-only installation bind directly without requiring a world. Keep one scene-stage initializer and one teardown. Verify the native runner is actually registered and the generated binding is reachable in an exported build. The no-core build retains its existing path.
4. Add the two workspace members to `Cargo.toml`. Update `crates/compiler/build.rs::CORES` in dependency order, `crates/compiler/src/cores.rs::DEPENDENCIES`, `Generated::cores` identity and the generated game's actual manifest. The no-feature core stays independently buildable. Preserve the existing plain and core-enabled packaging routes. In `crates/builder/src/store.rs` and `store/layout.rs` check that the selected lock and emitted files agree. Regenerate `crates/builder/src/environment/approved_cores.lock` from the exact flattened game manifest with pinned dependencies, then rebuild offline and locked. Do not weaken the approved-file checks or edit lock entries by hand. A new lock variant is warranted only by an actual distinct resolved dependency set.
5. Test a tree in the second input document, reverse input order, and change an unrelated document. Selection and the tree hash must remain stable. Change a linked task or query and require invalidation. Build, load, export and launch from a clean directory with only the game library and its declared native dependencies. No editor, test helpers, scripting files, authoring toolchain, alternate execution path or network access is required at play time.

**Status.** The emitters are `compiler/src/states.rs` and `states/`; `link.rs` writes the installation call; both crates are in the workspace, `CORES`, `cores.rs` and the approved lock. State breakpoints map to the authored state. `docs/Editor_Retest.md` records no launch of an exported game that runs a state tree, and no check of point 5's second input document or reversed input order.

### 7.3 Adapter and visual capability coverage

Use `crates/states_godot/src/{lib,runner,probe}.rs` as the initial split. Keep optional debug rendering beside its actual consumer. In `crates/states_core/src` start with `lib.rs`, `tree.rs`, `instance.rs`, `scope.rs` and `persist.rs`. Add query code only when implementing queries. Split by responsibility within 450 physical production lines per file. The directory list is guidance, not a requirement for empty files.

`StateTreeRunner` is a Rust `Node`. On admission select exactly one clock per runner. Default to the physics clock for actors using spatial queries. A flow tree can use the idle clock and explicit pause behavior. Use `gas_godot::{with_world, find_for_node, actor}` where appropriate. Internal modules are private. The existing `AbilitySystemComponent::process` already advances the world for its own actor. Never call `World::advance` again from States. Use the last completed authoritative observation at the selected boundary and document input order. Reject duplicate advancement for the same simulation step. Use exactly one automatic callback or one explicit driver. Gameplay writes belong to the authoritative actor. Remote views consume existing replication and do not repeat costs.

For query users, the existing game update drives the physics boundary. Disable automatic advancement on those runners. Deliver completed answers, advance trees in stable owner and authored runner order, then spend the shared query budget once. New answers are visible at the next boundary. A request submitted during a tree tick cannot complete back into that tick. The game owns this ordering through its existing update call. The service never starts a timer, thread or second main loop. Disconnection, scene exit, destruction and reload converge on the same cleanup path. Emit only connected signals after releasing mutable guards.

**Status.** A runner whose tree runs a query, or whose `process_callback` is `Physics`, is driven by the physics clock, otherwise by the process clock; with `auto_tick` off the game calls `tick_tree`. Query users keep automatic advancement: the first runner to advance in a physics frame spends the shared budget (§6.4), not an ordering made by the game's own update. From outside the tree the operations are `request_query`, `query_answer`, `query_points` and `cancel_query`; there is no separate take.

| Public capability | Required visual operation and observable result |
|---|---|
| Bind, start, stop and inspect | Typed tree and optional owner, active leaf/path, status, elapsed time and refusal |
| Post and observe | Typed event input, accepted/full/unhandled outcome, state change, task failure and completion events |
| Local data | Typed reads and permitted writes, read-only derived values, invalid binding diagnostics |
| Scope and gameplay | Authored entry declarations, activation with explicit target, gameplay event, cue, quest and dialogue tasks with owner-specific results |
| Save and restore | Checked byte record, busy/incompatible/refused result and current path after success |
| Queries | Request, inspect readiness, take, cancel, ranked results and failure reason, plus the composed `RunQuery` task |

Bind each supported operation to the existing typed node/catalog machinery. Keep separate pins for success, refusal and pending work. Prevent a graph from ticking an automatically driven runner, overwriting an observed value or manually releasing a scope. Internal buffers and maintenance functions are private. Verify each public operation through graph authoring and through Rust on the same implementation. No raw-code escape node counts as coverage.

## 8. Delivery and acceptance

Use the existing workspace tests, local verification and consumer scenes. Run the first native probe measurements in order 4 before committing to the query UI. This is a feasibility check, not an early pass for order 5. No new test framework, CI workflow, benchmark product, parallel implementation or phase-coded artifact. A row becomes verified only with observed results.

| Order | Deliver together | Minimum evidence before closing |
|---|---|---|
| 1 | Engine-free tree and deterministic selection | Bare crate tests. Count zero warmed allocations on idle and busy ticks. Critical ancestor beats normal leaf. Equal priority favors the leaf. Reentry preserves or resets exactly the selected levels. Invalid delta, event saturation, eight versus nine changes, link recursion and failed task cleanup are exercised. |
| 2 | Scope, gameplay boundary and persistence | Real Rust world with two owners, equal tags, shared ancestors, full capacity, failed final entry, stale owner, repeated release, reentrant callback and teardown. Count zero warmed allocations for entry, replacement, refusal and release. No transient notification on refusal. Save while scoped without live changes. Restore on a fresh actor and replace an existing path without duplicate grants or a repeated cost. |
| 3 | Authoring, emission, binding and native tree | Open old documents, author the four scenarios below, undo/reorder, round-trip, build offline, prove an actual mapped breakpoint, inspect the running scene and launch an exported game. Verify both handwritten and AOT consumers. |
| 4 | Pure query and compiled task | Deterministic mock, zero warmed allocations per step, both dimensions, all generators and curves, barrier-preserving order, fairness with a costly next operation, stale handles, unread results, empty result, cancellation, rejected size, exact tie order and repeated replay. |
| 5 | Native probes and query UI | Multiple agents in real 2D and 3D scenes. Include non-actor walls, unreachable targets, invalid navigation maps, deletion during a request, distinct clock rates, replay of recorded inputs and real allocation measurements. Verify overlay, export, disconnect and recovery. |

**Four consumer scenarios**

- Player follows `Idle → Move → Attack → Stunned → Dead`. A counted stun blocks the existing GAS ability, survives save/restore and is released once. An attack interrupted after payment is never charged again.
- Flow opens and closes an inventory or dialogue, then pauses and resumes without a phantom entity or a second copy of the dialogue session.
- A boss crosses a health threshold, requests a reposition and is interrupted before the answer. The replacement state never receives the old result. Multiple agents can request the same point without an implied reservation.
- A chest checks the owner's key, opens once and survives a reload without repeating the reward. A standalone lever works without item, bag or quest tables.

For corrupted snapshots mutate both raw bytes and semantically invalid fields with a recomputed checksum. Cover wrong tree, future version, unreachable path, invalid continuation, NaN, duplicate slot, over-capacity event count and trailing bytes. Every rejection preserves the destination.

**Status (23 December 2026).** Orders 1 to 5 are built. The last recorded export gate, on `a3577a5`, passed 2335 tests with 0 failed and 20 ignored; its GUI stage is `NOT_RUN`. Trials by hand covered trees for a dialogue, attributes with abilities, items with a quest and a lever, and a query asked from a graph that answered. They do not record the four scenarios above point by point: no save and restore by hand, and no boss interrupted before its answer. `release_refused` and native probe allocations stay `NOT_RUN`.

**Verification commands** — run in the configured Linux environment after implementation. These are proposed checks. None was executed for this ADR.

```text
cargo test -p states_core --no-default-features
cargo test -p states_core --features gas
cargo test -p states_core --features inventory
cargo test -p states_core --features quest
cargo test -p states_core --all-features
cargo test -p inventory_core --features gas
cargo test -p states_godot
cargo test -p visual -p compiler -p builder
cargo fmt --all -- --check
cargo lint
cargo xtask export --templates target/templates
```

Use individual targets during development. Avoid repeating the same full suite if the final export command already runs it. Treat these commands as valid for this work only after the existing native verification route is Rust-only. Prohibit scripting in probes, preview, test drivers, fixtures and exports. Record SHA, toolchain, features, consumer, inputs, sample counts, allocation evidence, outcomes and pending checks in the existing retest. The export command does not certify the GUI or the human review required by §10.

**Status.** `states_core` has no `inventory` or `quest` feature, so those two lines do not apply. The checks that were run are in `docs/Editor_Retest.md`, among them `cargo test -p states_core --all-features`, `cargo test -p states_godot --test engine` and `cargo xtask export`.

## Appendix A · Canon 5.13 review and proposed wording

**Review boundary.** These recommendations concern decisions affecting the product, the integration and its acceptance. They do not edit the supplied canon or certify unrelated UI, network, port or platform behavior. Keep the owner’s explicit language decision in force. Any other change to a mandate requires an owner decision. Keep implementation details in this ADR and acceptance authority in the canon.

**Status.** This appendix reviews canon 5.13 as it stood on 21 December. The canon is now 5.19: the line numbers and wording cited below describe 5.13, not the current text.

### A.1 Keep

- **§§1.2–1.3, 3 and 5.** Keep pure Rust domains, typed boundaries, one writer, one native library, no runtime interpreter, no hidden allocation and the existing source-size rule. The two state crates have different dependencies and independently testable responsibilities. Merging them would couple the domain to Godot or force engine conditionals throughout the model. A third crate for queries has no current justification.
- **§§6.7–6.8 and 13.2.** Keep the existing receipt, compile-time path changes and fixed transition order. Keep typed failure, snapshot compatibility, the small probe port and the distinction between tree and query. These prevent observable errors. They do not require a general transaction framework, a new content slot, dynamic reflection or a separate language.
- **§§10, 14, 20 and 22.** Keep human evaluation, real exported consumers, parity evidence and performance checks. One representative scene can demonstrate several guarantees. Record which ones it actually demonstrates. A successful build alone proves none of the runtime results.

### A.2 Correct the language contract now

The outstanding conflict is broader than §6.8. In the supplied 5.13, §1.1 still promises cross-language calls, §4.1 still permits scripting fixtures, §13.3 requires two-way scripting interop, and chapter 21 still asks for scripted callers. Those instructions contradict the owner's later Rust-only decision. Retain historical references to the external source without turning them into shipped capabilities.

**Suggested single rule for §1.1**

> Frameworks and its games use Rust exclusively for executable logic. Visual content compiles ahead of time to Rust. Godot integration uses native GDExtension. This rule covers the editor, adapters, tooling, generators, probes, previews, fixtures, tests, examples and exported consumers. Native scenes, resources and configuration remain data. The frozen external GAS_Engine product is a separate reference and is never a Frameworks dependency.

In the supplied revision start with lines 45–46 and 50 of §1.1, then remove the exception on line 185. The test-style exemption on line 192 never changes the language. Reconcile lines 307, 333, 721, 990, 1057, 1224, 1345, 1396 and 1398 as well. In §§5.3, 9, 12, 13, 15, 19 and 21 replace active scripting targets, navigation, catalog inputs, callers and callbacks with native Rust equivalents. Keep source provenance, user-file preservation and the type conversion contract. In §§6.4–6.5 preserve the original's guarantees. If external comparison has no recorded result, leave the guarantee open. Do not build or import a script harness inside Frameworks.

### A.3 Simplify or clarify before implementation

| Canon location | Problem | Recommended replacement or action |
|---|---|---|
| §6.8, time and chance, §12.3.1 and §23 | Work budgets alone cannot force independent physics, floating-point geometry or scheduling to match. Running the same case twice can repeat the same error. | “For identical ordered inputs, seed, content, work profile and external observations, replay must reproduce decisions, selected candidates and completion ticks. Treat physics and navigation as external observations.” Add a different render cadence and a changed-observation negative control to the same Rust test. |
| §6.8, grants and atomicity | “Entering a state” leaves the fate of the old path and irreversible tasks ambiguous. | “Commit the changed suffix and its scoped grants together. A refused transition preserves the previous path, grants and pending tasks without observable partial changes. Execute irreversible tasks only after commitment.” |
| §6.8, persistence | Recreating a scope can duplicate grants already saved by the world or repeat paid actions. | “Saving is read-only. Persist continuations and underlying owner data once. Restore scope exactly once without replaying completed actions. Refuse an unsafe save boundary explicitly.” |
| §§3, 6.8 and 20 | The exceptional allocation inside a connected gdext signal is easy to misapply to queries. | “Measure core, adapter and native dependencies. The connected-signal exception is limited to that emission. Missing native evidence leaves the affected path open.” Test the four real probes before building the full query UI. |
| §§6.7–6.8 and 21 | The dependency order can be mistaken for mandatory game content. | “Bindings require only the capabilities the program uses. A state tree without gameplay dependencies runs without a gameplay actor, inventory, quests or dialogue data.” Keep the feature chain unless a measured build or distribution problem warrants changing it. |
| §§1.3, 15 and 21 | A handwritten node per public Rust helper would duplicate maintenance and expose implementation details. | “Every supported public gameplay capability has a discoverable typed visual operation with equivalent inputs, outcomes and refusal behavior. Derive ordinary nodes from existing descriptors. Keep implementation helpers private.” Preserve one accessible node for every distinct required capability until any relaxation is approved. |
| §§1.3, 4, 14 and 20–24 | Repeating acceptance evidence in separate inventories creates competing status reports. | Keep the existing parity catalog for visual behavior, GAS port map for source guarantees and retest for runs. Link to evidence by stable case and revision. Do not create a states tracker, new gate command or separate certification dashboard. |
| §§6.8, 21.1, 22 and 24 | The explicit States requirement is easy to miss under the general GAS integration row. | Add one cross-reference to §6.8 in the existing integration row. Reuse the consumer scenarios for the final gate. Keep sequencing in chapter 21 only. |

### A.4 Scope and sequence

The integration chapter currently gives States the same exit gate as GAS and the other RPG cores. Keep that gate while 5.13 governs. For the next revision, separate **evidence** for the general editor, the GAS port, RPG integration, trees and queries in the existing roadmap table. An unresolved navigation allocation should leave queries and the combined acceptance open without invalidating earlier evidence for grants, inventory or trees. This requires no new phase, crate, tracker or command.

Keep the roadmap as the only source of sequencing. Replace timing language in §§6.7–6.8 with a reference to the integration entry in chapter 21. Retain the distinction between tests of pure behavior and a working editor, engine and export. Correct the reference to the ADR by using one repository path for the final file. Keep the illustrative crate diagram in §5.1 explicitly logical. Cargo manifests remain the authority for physical workspace membership.

### A.5 Decisions to leave out of the canon

Buffer layout, private module count, lookup containers, precise workload weights, initial capacities, file splitting and actual probe optimization belong to implementation and measurements. Use a single reserved point buffer and a rotating slot cursor first. Keep tree editing as an outline and query editing as ordered rows, with typed nodes to invoke their public operations. Reconsider those choices only if a concrete task fails. A general behavior-tree system, pathfinding engine, procedural generation framework, reservation manager or extra scheduler would add ownership problems outside this product decision.

**Recommendation.** Start with the receipt and restore failure cases, then deliver one complete native tree through editor and export. Prove that real visibility and navigation calls satisfy the allocation contract before expanding the query editor. If the engine prevents compliance, keep the affected probe open and present the measurement for a decision. Never replace a mandatory guarantee with a benchmark average.

