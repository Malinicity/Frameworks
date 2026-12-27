# GAS_Core Port Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: `superpowers:executing-plans` (inline, single agent). `CLAUDE.md` forbids subagents, parallel sessions and extra worktrees, so subagent-driven execution is not available. Steps use checkboxes.

**Status:** revised on 2026-12-20 after a comparison with Unreal Engine 5.9. Decisions 1 to 9 and the exclusion of the integration bridges are approved. Tasks 1, 2 and 4 to 8 are done; the evidence of the boundary is in [GAS_Port_Map.md](GAS_Port_Map.md).

**Later status:** the remaining tasks up to 23 have since been carried out (the port map has no `pending` row). What closing left unverified or did differently is noted under Tasks 22 and 23; run records are in [Editor_Retest.md](Editor_Retest.md).

**Platform note:** this plan was written and carried out on Windows, before this Linux version. Its toolchain, paths and commands are history, not instructions.

**Goal:** port GAS_Engine `89d829527a036e6b4610966087f993c6e98172b6` one to one to Rust as GAS_Core, with the same behavior and only the tests needed to hold it.

**Architecture:** `gas_core` is pure Rust built in layers with no cycles around one `World` that owns every entity. `gas_godot` adapts it to Godot: an `rlib` linked into the one native library a game ships, with no entry point or `.gdextension` of its own. The original stays frozen and runs only as a comparison reference driven from Rust.

**Tech stack:** Rust 1.100.1, edition 2024, gdext `=0.5.6`, Godot 4.8, Windows x86_64 MSVC. No new third-party dependency.

**Spec:** [Frameworks_Canon.md](Frameworks_Canon.md) 5.11, chapters 2.3, 3, 5, 6, 20, 21 (GAS port) and 22. Source: `C:\Users\Edward\Documents\Projectos\GAS_Engine` at the revision above, its `llms.md` and `artifacts/parity/TRACEABILITY_F6.md`.

**Reference used to find gaps:** `UnrealEngine/UnrealEngine`, branch `5.9`, `Engine/Plugins/Runtime/GameplayAbilities`. The canon makes neither Unreal nor any new design authoritative for this port: a behavior of Unreal enters only as an owner-approved improvement after equivalence, modeled, never copied.

## 1. Owner decisions

### Approved (2026-12-20)

1. **Test policy.** The port carries the guarantees of the original tests, not the test files (canon 5.11).
2. **How an ability waits: explicit resume.** `activate()` returns `Flow::Returned` or `Flow::Waiting`; `resume()` receives what finished. No `async fn`.
3. **Differences from the original.** Capacities are declared up front and exceeding one is a typed refusal that changes nothing; a connection between the original and GAS_Core is refused at handshake.
4. **Identity of definitions written in code.** The original names a definition on the wire by the hash of its `res://` path; a definition written in Rust has no path, so it declares a stable name, hashed with the same function. Registration refuses an empty name, a duplicate and a hash collision.
5. **Per-execution ability instances.** The original creates a new instance per activation, which allocates. Instances are pooled at grant and `renew()` restores a fresh value in place after each execution (`*self = Self::default()`), with no allocation. A scene ability keeps its child nodes, so it resets them in `renew()`.
6. **Predicted values against server state.** Ported as the original, which overwrites base and current with the server value and retires the receipts, so a second unconfirmed prediction snaps back until the server answers it. Unreal does this better: it keeps predicted changes as removable deltas and recomputes them over each server value. That model is adopted after parity (see below).
7. **Remaining duration on clients.** Ported as the original, which replicates `time_remaining`, so a client runs late by the one-way latency. Unreal replicates the server start time and rebases the client clock; adopted after parity, together with decision 6.
8. **Unreal features the original lacks** are left out of this port: tag requirements per modifier, curve tables and data-table attribute initialization, tag response table (effects driven by tag counts), movement-mode wait task and asynchronous cue loading. Each needs a consumer first.
9. **Signals in hot paths.** Every signal emission through gdext allocates once in Rust, listeners or not. The adapter emits only a signal that `has_connections` reports as connected, and canon chapter 3 records the allocation of a connected emission as the one exception to HOT-PATH-ZERO-ALLOC. `gas_core` notices and listeners stay allocation free.

### Approved for after parity

One change of its own, after Task 23, for decisions 6 and 7: predicted changes become removable deltas over the server value, and the server start time replaces `time_remaining`. It needs a new schema version, because a state must say which predictions it includes.

### Excluded from the port (2026-12-20)

- **Dialogic, GLoot and QuestSystem bridges.** The whole `integrations/` folder (10 source files) and its four test files are not ported; dialogue, inventory and quests will be native Frameworks implementations in later work. Nothing else in the original references these classes. `GameplayAbilityNamedSource`, the grant source that is not a node, stays in the core.
- **Adapting OpenRPG** belongs to the certification of canon chapter 22. In OpenRPG only `test/dialogic_bridge_probe.gd` uses a bridge class; keeping its Dialogic checks in that certification needs the native implementation first.

## 2. Findings

### 2.1 Source

| Area | Finding |
|---|---|
| Size | 444 `.gd` files, 26k non-blank code lines. 1,973 test functions in 171 files, 33k code lines. |
| Structure | `domain/`, `application/`, `application/ports/`, `adapters/godot/`; maps well to Rust. |
| Cycles | `abilities`, `adapters`, `components`, `effects`, `application` and `networking` depend on each other. |
| Global state | Ingress ledger, frame budgets, tag redirects, attribute catalog, cue manager. |
| Public surface | 105 public methods and 33 signals on the component; 31 authored properties on an ability; 22 on an effect. |
| Tags | `add` accepts any non-empty name at run time; the registry does not gate it. |
| Waiting | Abilities `await` tasks and also arbitrary signals. |
| Instancing | Abilities are granted from a `PackedScene` or a script and added as child nodes of the component. |
| Numerics | `float` is `f64`, `int` is `i64`; 35 uses of `is_equal_approx`/`is_zero_approx`; `Curve.sample` computes in `f32`; wire ids and name tables use `String.hash`. |
| Deferred work | `call_deferred` removes a grant-failed effect and settles prediction expiry. |
| Integrations | Dialogic, GLoot and QuestSystem bridges, self-contained under `integrations/`; excluded from the port. |

No defect of the original was identified. One found later is reproduced, recorded and reported, not silently fixed.

### 2.2 Unreal 5.9 against the original

| Subject | Unreal | Original | In this port |
|---|---|---|---|
| Server state over predictions | Predicted deltas recomputed over the server value | Server value overwrites; receipts retired | As original (decision 6) |
| Client duration clock | Rebased from server start time | `time_remaining` | As original (decision 7) |
| What is predicted | Activation, modifiers, tags, cues, montage; not removal, periodic or executions | Cost, cooldown, attribute delta, tag, cue, animation, as explicit operations with receipts | As original |
| Rejecting a chain of predictions | Its own notes declare chained rollback unsupported | Parent-linked keys, up to 1,024 | Keep: better |
| Cyclic attribute dependencies | Skips after 10 recursive updates | 64 passes, then an abort signal | Keep: better |
| Change while iterating | Scope locks with pending add and remove lists | Generation and epoch checks, `pending_remove` | Keep: same guarantee, no allocation |
| Modifier qualification | Source and target tags per modifier | Requirements per effect | Decision 8 |
| Ability triggers | Event, tag added, tag present | Same three | Equal |
| Replication modes | Full, mixed, minimal | Same three, with visibility | Equal |
| Non-instanced abilities | Deprecated in 5.5 for confusing corner cases | Supported | Keep for equivalence |
| Data-driven tuning | Curve tables, attribute init tables | `Curve` per magnitude | Decision 8 |
| Test suite | Seven test files | 171 files | Supports a small suite |

### 2.3 Gaps of the previous plan, fixed here

| Gap | Where it is fixed |
|---|---|
| Tags were a closed set; the original accepts any name at run time | 4.2, Task 4 |
| No way to wait on an arbitrary external event | 4.4, Task 12 |
| Input hooks incomplete, a `can_activate` override that the original does not have, scene-authored abilities missing | Tasks 10 and 16 |
| Command budget stated as 64 shared; it is 64 per queue and 256 shared. Scheduler, reevaluation, chain and retry budgets missing | 4.3 |
| Numeric semantics undefined, against canon 6.6 | 4.1, Task 4 |
| Deferred calls had no equivalent | 4.5, Task 7 |
| Effects emit cues, events and grants before the tasks that defined them | Tasks 4, 7, 8 |
| The public surface was about a tenth mapped | Section 8 |
| Definition identity on the wire ignored | Decision 4, Task 15 |

### 2.4 Risks

- **Library composition** is verified by Task 1. Its resource spike no longer matters: nothing is authored as a Godot resource.
- **Scene abilities** instantiate engine nodes, outside what `gas_core` can keep allocation free.
- **Signal order** is behavior: an adapter that emits later than the original breaks equivalence even with equal values.
- **Code-first consumers** rewrite every ability and hook in Rust; the migration guide is the only bridge.

## 3. Global constraints

- Code, docs and tests in English; neutral domain names; no phase or roadmap names anywhere.
- Policies: HEX-ARCH, DATA-FLOW, TYPE-SAFETY, IMMUTABILITY, OWNERSHIP, LOC-450, NO-CYCLES, NO-UNSAFE-CORE, NO-PANIC-CORE, NO-ENGINE-DOMAIN, NO-RUNTIME-VM, NO-SILENT-FAILURE, NO-REGRESSION, HOT-PATH-ZERO-ALLOC.
- Workspace lints unchanged; no suppression; no `unwrap`, `expect`, panics or formatting macros, tests included; `get()` instead of indexing in product code.
- `gas_core` has `#![forbid(unsafe_code)]`, no Godot type, no dependency outside `std`.
- No GDScript in product, game or harness. No comparison harness: a behavior that has to be compared is run in Godot with the original and checked there (canon 6.4).
- No `.tres`, `.json` or `.js` files, in the product or as tooling (owner, 2026-12-20). Effects, abilities, tags and cues are declared in Rust code.
- Algorithm freeze (6.1.1): read the whole source unit, its callers and its tests; keep operation order, defaults and refusals.
- Original repository untouched; no commit, push or history rewrite by the agent; nothing is fixed in the sandbox.
- New dependency, version or backend change requires the owner.

## 4. Behavior to reproduce exactly

### 4.1 Numbers and order

- `f64` for gameplay values, `i64` for counts and turns, no fast-math, no reordering of accumulation.
- `is_zero_approx` and `is_equal_approx` with the engine's epsilon and tolerance rule; `posmod` and `floori` semantics; `String.hash` for wire ids and name fingerprints. Each is checked against values recorded from the engine, not assumed.
- Curves compute in `f32`.
- Insertion order where the original relies on `Dictionary` order; sorts by name compare code points.

### 4.2 Names

Tag and cue names are interned on first sight, redirects applied; interning allocates only for a name never seen. Declared tags are interned when the world is built.

### 4.3 Budgets and limits copied from the original

| Constant | Value |
|---|---|
| Command queue capacity; run per queue per frame; shared per frame | 1,024; 64; 256 |
| Periodic catch-up per effect per frame; per entity; shared per frame, rotating | 64; 256; 1,024 |
| Passive, requirement and live-magnitude reevaluation passes | 64 each |
| Requirement expression depth; effect chain depth | 64; 32 |
| Causal trace entries | 256 |
| Pending intent retry, timeout, terminal timeout, retries per step | 500 ms; 10 s; 60 s; 32 |
| State resync retry; polled per step | 500 ms; 32 |

Declared per-entity capacities (decision 3), configurable, proposed defaults: effects 256, abilities 128, tasks 64, instances per ability 4.

### 4.4 Waiting

A wait ends by a built-in task, a custom task, a group, or an external completion: `World::complete(task, succeeded)` replaces `await some_signal`.

### 4.5 Time and deferred work

`advance` keeps the order commands, scheduler, ability runtime, with an epoch check between steps. Work the original defers with `call_deferred` goes to a queue the adapter drains at the end of the frame with `World::run_deferred`. The clock and the random source are injected.

## 5. Review focus

1. A signal or listener handler that calls back into the same entity (apply, end, grant, dispose): completes or is refused with a typed error, in the original's order. Tests in Tasks 7, 9, 10, 16.
2. Disposing an entity while an ability waits or commands are queued: tasks cancel once, no late completion mutates. Tests in Tasks 9, 12, 13.
3. A capacity or budget reached in the middle of an operation: refusal or carry-over before any partial state. Tests in Tasks 7, 8, 11.
4. `delta` zero, huge, negative or NaN, and periods shorter than the frame: same ticks owed and same order. Checked against the original in Task 7.
5. Truncated, oversized or forged packets: rejected before any mutation. Tests in Tasks 15, 20.

## 6. Structure

```text
crates/gas_core/src/
  lib.rs  world.rs  deferred.rs  observe.rs
  values/      numeric, hash, random, clock
  identity/    entity, handles, definition
  tags/        table, redirects, restrictions, counts, query
  attributes/  definition, store, contributions, aggregate, evaluation, capture, rollback, profile
  magnitudes/  magnitude, scalable, attribute_based, set_by_caller, custom, curve
  signals/     event data, cue request, notice          (data only, used by every layer above)
  effects/     definition, modifier, spec, context, evaluator, execution, application, active,
               registry, lifetime, periodic, scheduler, stacking, inhibition, chain, purge, query
  effects/components/  one file per original component
  abilities/   ability, definition, grant, activation, policy, lifecycle, tags, trigger, input, set, source
  cost/        cost, custom, transaction, commit, cooldown
  tasks/       task, waits, state, group
  commands/    queue, budget, trace
  target/      data, hit, filter, result
  cues/        params, wire, hierarchy, flags
  entity/      entity, listener, reading, lifecycle, actor
  net/         bits, codec, payload, state, batch, authority, registry, replication,
               activation, prediction, session, translate
crates/gas_core/tests/gas/main.rs   one integration binary, one module per area
crates/gas_core/tests/allocations.rs   counting allocator (pattern of builder/tests/engine/costs_hand.rs)
crates/gas_godot/src/
  lib.rs  world.rs  node.rs  signals.rs  actor.rs  values.rs  debug.rs
  definitions/  abilities/  targeting/  tasks/  cues/  transport/  debug/
examples/action_sample/   standalone workspace: Rust crate and Godot project
docs/GAS_Port_Map.md   source file, destination, source tests to Rust tests, state, differences
```

Original class names are kept for Godot classes. Installing the original addon and GAS_Core in the same project is not supported.

## 7. Tasks

### Task cycle (Tasks 4 to 21)

- [ ] Read the listed source units, their callers and their tests in full.
- [ ] Where the source does not settle a behavior, run the original in Godot and check it there.
- [ ] Write the listed tests; run them and see them fail.
- [ ] Port the units and the methods that section 8 assigns to the task.
- [ ] Run `cargo test --locked -p gas_core --test gas <module>::` until it passes. Tests that need the engine live in `gas_godot` under modules named `with_engine`, which `cargo xtask visual` already skips.
- [ ] Fill the rows of `docs/GAS_Port_Map.md`, including every source test file of the task.
- [ ] `cargo fmt --all -- --check` and `cargo lint`. Report; the owner commits.

Test names are the minimum set. A table-driven test carries several cases.

---

### Task 1: Feasibility spikes (canon 5.5)

**Files:** scratch crates under `artifacts/local/`, results in `docs/GAS_Port_Map.md` section "Boundary evidence". Spike code is discarded.

- [x] **Library composition:** a game `cdylib` depending on an adapter `rlib` with its own `#[gdextension]`, built with `GDRUST_MAIN_EXTENSION`. Pass: classes of both exist in headless Godot; debug and release export load.
- [x] **Rust extension on a resource:** `#[godot_dyn]` trait on a user `Resource` held by another, saved to `.tres`, reloaded, called as `DynGd`.
- [x] **Rust ability as a scene:** a `Node` class with a `#[godot_dyn]` ability trait inside a `PackedScene`, instantiated, added as a child and called through the trait.
- [x] **Reentrancy:** a signal emitted inside a world operation whose handler calls a second one, with the parked world of Task 16. Pass: both apply in order, no borrow error, no allocation the second time.
- [x] **Oracle from Rust:** load the original component from Rust, apply one effect, connect one signal with `Callable::from_fn`, run one fixture ability and complete its `await` from Rust.
- [x] A failed spike stops the plan and goes to the owner with the evidence.

Done on 2026-12-20: the five assumptions hold.

### Task 2: Crates, gates and port map

**Files:** create `crates/gas_core/{Cargo.toml,src/lib.rs,tests/gas/main.rs}`, `docs/GAS_Port_Map.md`; modify `Cargo.toml`, `xtask/src/main.rs` (`check()` source limits for the new crates).

- [x] Add the crate with `#![forbid(unsafe_code)]` and workspace lints.
- [x] Fill the port map with every source file, public method, signal and test file, state `pending`.
- [x] Verify: `cargo lint` passes; a 451-line probe file makes `cargo xtask check` fail, then delete it.

Task 3, a comparison harness, was removed by the owner on 2026-12-20; the other numbers are kept.

### Task 4: Values, identity, names and shared data

**Source:** `domain/identity`, `domain/tags`, `gameplay_tag/` (without editor), `components/tag_runtime`, `events/event_data`, `cues/cue_params` (data only), `effects/attribute_capture_definition`.

**Interfaces:**

```rust
pub fn is_zero_approx(value: f64) -> bool;
pub fn is_equal_approx(left: f64, right: f64) -> bool;
pub fn string_hash(text: &str) -> u32;
pub trait RandomSource { fn randf(&mut self) -> f32; }
pub struct EntityId;                      // slot + generation
pub struct AbilityHandle;                 // sealed: entity, id
pub struct EffectHandle;                  // sealed: entity, id
pub struct Sequence; impl Sequence { pub fn next(&mut self) -> Option<u64> }   // never recycles
pub struct DefinitionId(u32);
pub struct TagId(u32);
impl TagTable {
    pub fn build(declarations: &TagDeclarations) -> Result<Self, TagError>;
    pub fn intern(&mut self, name: &str) -> Result<TagId, TagError>;   // redirects applied
    pub fn name(&self, tag: TagId) -> Option<&str>;
    pub fn is_a(&self, tag: TagId, ancestor: TagId) -> bool;
}
pub enum Match { Exact, Hierarchical }
impl TagCounts {
    pub fn add(&mut self, table: &TagTable, tag: TagId) -> TagChange;
    pub fn remove(&mut self, table: &TagTable, tag: TagId) -> TagChange;
    pub fn has(&self, tag: TagId, rule: Match) -> bool;
}
impl TagQuery { pub fn matches(&self, counts: &TagCounts) -> bool; }
pub struct EventData;                     // tag, instigator, target, magnitude, target data
pub struct CueParams;                     // the original's fields, handles instead of nodes
```

**Tests** (`values::`, `identity::`, `tags::`, about 34): `approx_comparisons_match_engine_table`, `string_hash_matches_engine_table`, `sequence_never_rebinds`, `rejects_stale_and_foreign_handles`, `unknown_tag_name_is_accepted_and_hierarchical`, `redirect_resolves_chain`, `counted_holds_stay_until_last_release`, `hierarchical_counts_match_multiset`, `change_order_matches_original`, `queries_match_table`, `empty_query_depends_on_context`, `restriction_refuses_tag`.

Done on 2026-12-20. `TagChange` has a `Refused` case for a full container, and redirects and branch owners are part of `TagDeclarations`.

### Task 5: Attributes

**Source:** `attributes/`, `domain/attributes`, `compatibility/`, `adapters/godot/attributes`.

```rust
pub struct AttributeId(u16);
pub enum ModifierOp { Add, Multiply, Divide, Override, MultiplyAdditive, DivideAdditive, MultiplyCompound, AddFinal }
pub enum Profile { Native, ChannelFolded }
pub enum AggregatorPolicy { All, MostNegative, MostPositive }   // variants copied from attribute_set.gd
pub const CHANNELS: usize = 10;
pub fn aggregate(base: f64, contributions: &[Contribution], policy: AggregatorPolicy,
    profile: Profile, through_channel: u8) -> Result<f64, AggregateError>;
pub enum AggregateError { DivisionByZero, NonFinite }
pub trait AttributeRules {          // the overridable methods of AttributeSet, same defaults
    fn pre_attribute_base_change(&self, id: AttributeId, proposed: f64) -> f64 { proposed }
    fn pre_attribute_change(&self, id: AttributeId, proposed: f64) -> f64 { proposed }
    fn dependent_upper_bounds(&self) -> &[(AttributeId, AttributeId)] { &[] }
    fn post_attribute_change(&self, change: &AttributeChange) {}
    fn pre_effect_execute(&self, data: &ExecuteData) -> bool { true }
    fn post_effect_execute(&self, data: &ExecuteData) {}
    fn aggregator_policy(&self, id: AttributeId) -> AggregatorPolicy { AggregatorPolicy::All }
}
```

**Tests** (`attributes::`, about 30): `native_aggregate_matches_original_table`, `channel_folded_matches_original_table`, `override_winner_per_profile`, `selective_policy_keeps_overrides`, `division_by_zero_and_non_finite_refused`, `dependent_clamp_follows_upper_bound`, `recompose_after_exact_retirement`, `frozen_capture_ignores_later_change`, `live_capture_follows_change`, `rollback_restores_only_own_writes`. Exact float equality against the trace.

Done on 2026-12-20. Rules read the values they guard and cannot write them, so the write fence is not needed; the native profile also refuses channel operations; a plain reading is `Aggregate` with its winner.

### Task 6: Magnitudes

**Source:** `magnitudes/`, `domain/magnitudes`.

```rust
pub struct Curve { /* points with f32 offset, value, tangents */ }
impl Curve { pub fn sample(&self, offset: f64) -> f64; }
pub enum Magnitude { Scalable(Scalable), AttributeBased(AttributeBased), SetByCaller(CallerKey),
    Custom(Rc<dyn MagnitudeCalculation>) }
pub trait MagnitudeCalculation {
    fn required_captures(&self) -> &[CaptureDefinition] { &[] }
    fn calculate(&self, context: &MagnitudeContext<'_>) -> Result<f64, MagnitudeError>;
}
```

A custom calculation's external signal dependencies become `World::invalidate(handle)`.

**Tests** (`magnitudes::`, about 14): `curve_samples_match_engine_table`, `scalable_without_curve_is_flat`, `attribute_based_coefficient_order`, `missing_caller_value_is_refused`, `custom_final_curve_applies_last`, `live_magnitude_updates_and_reports_cycle`.

Done on 2026-12-20. A curve takes its points in the order the engine holds them, with linear tangents already resolved to slopes; `live_magnitude_updates_and_reports_cycle` moves to Task 7, where effects are applied.

### Task 7: World, effect application, lifetime and scheduling

**Source:** `effects/` (definition, spec, context, evaluator, executions, runtime, active, registry), `target_data/effect_context*`, `application/effects`, ports used by effects, `adapters/godot/effects`, `domain/effects`.

```rust
pub struct Limits { pub entities: u32, pub tags: u32, pub effects: u16, pub abilities: u16,
    pub tasks: u16, pub instances: u16, pub commands: u16 }
pub struct World;    // state in Option<Box<_>> so it can be parked without allocating (Task 16)
impl World {
    pub fn new(config: WorldConfig) -> Result<Self, ConfigError>;
    pub fn spawn(&mut self, setup: &EntitySetup) -> Result<EntityId, SpawnError>;
    pub fn listen(&mut self, entity: EntityId, listener: Rc<dyn Listener>) -> Result<ListenerId, Stale>;
    pub fn make_spec(&mut self, source: EntityId, definition: &Rc<EffectDefinition>,
        level: f64, context: EffectContext) -> Result<EffectSpec, EffectRefusal>;
    pub fn apply_spec(&mut self, target: EntityId, spec: &EffectSpec) -> ApplicationResult;
    pub fn remove_effect(&mut self, handle: EffectHandle, stacks: Option<u32>) -> Result<(), EffectRefusal>;
    pub fn advance(&mut self, entity: EntityId, delta: f64, frame: u64);
    pub fn advance_turns(&mut self, entity: EntityId, turns: u32);
    pub fn run_deferred(&mut self);
}
pub trait Listener { fn notify(&self, world: &mut World, notice: &Notice); }   // Notice owns its data
pub enum DurationPolicy { Instant, Duration, Infinite, TurnBased }
pub struct ApplicationResult { pub status: ApplicationStatus, pub handle: Option<EffectHandle> }
pub trait ExecutionCalculation {
    fn required_captures(&self) -> &[CaptureDefinition] { &[] }
    fn scoped_modifiers(&self) -> &[ScopedModifier] { &[] }
    fn execute(&self, context: &ExecutionContext<'_>, output: &mut ExecutionOutput);
}
```

`EffectSpec` is a value with inline storage. The runtime keeps the generation check after every callback. Effects emit cue and event notices from this task on.

**Tests** (`effects::`, about 46): `instant_changes_base`, `duration_contributes_and_restores`, `periodic_ticks_and_owed_ticks_match_original`, `catch_up_budgets_carry_debt_in_rotation`, `turn_based_expires_on_turns`, `spec_is_isolated_per_target`, `definition_is_never_mutated`, `execution_output_order_matches_trace`, `execute_hooks_can_refuse`, `refusal_statuses_match_table`, `listener_reapplying_during_notice_keeps_order`, `listener_removing_current_effect_is_safe`, `deferred_removal_runs_at_frame_end`, `zero_huge_negative_and_nan_delta_match_trace`, `expiry_and_period_boundaries_match_trace`.

Done on 2026-12-20. A listener receives the world itself, so nothing is queued and there is no `run_deferred`; queued work belongs to the command queue (Task 13). `apply_spec` takes the spec mutably, because the first application keeps its captures on it, as the original does. A definition has a name only when it is saved. The bounded refusal log is debugger tooling (Task 22).

### Task 8: Stacking, inhibition, components, chains and queries

**Source:** `effects/components/`, `effect_stacking_runtime`, `effect_active_index`, `effect_query`, `effect_purge_transaction`, `effect_conditional_effect`, `effect_ability_grant`, `application/effects`.

**Interfaces:** `trait EffectComponent` with the original hooks and defaults (`allows_duplicates`, `validate_definition`, `can_apply`, `prepare_application`, `discard_prepared`, `on_spec_created`, `on_applied`, `on_executed`, `on_removed`); `StackingType`, `StackDurationRefresh`, `StackPeriodReset`, `StackExpiration`, `PeriodInhibition` with the original variants; `World::query(entity, &EffectQuery, &mut [EffectHandle]) -> usize`; `trait AbilityPort { grant, retire, cancel_matching, block, unblock }`, implemented in Task 10.

**Tests** (`effect_rules::`, about 40): `stack_policies_match_table`, `overflow_applies_overflow_effects_once`, `expiry_policy_per_stack`, `inhibit_and_uninhibit_per_period_policy`, `immunity_blocks_and_reports`, `requirement_cycle_is_aborted`, `purge_rolls_back_when_application_fails`, `chain_depth_is_bounded`, `granted_abilities_follow_effect_lifetime`, `queries_and_index_match_linear_reference`, `full_effect_capacity_refuses_without_partial_state`.

Done on 2026-12-20. A component is data (`Component`) or a registered `EffectHooks`; effects are kept in application order and scanned, without the original membership index. Ability grants, blocking and cancelling wait for abilities (Task 10).

### Task 9: Entity composition, events and lifecycle

**Source:** `composition/`, `components/ability_system_component/{entity_contract,state_api,effect_api,cue_api}`, `events/`, `adapters/godot/events`, `abilities/ability_actor_info`.

**Interfaces:** `World::reset`, `World::dispose(entity) -> Result<(), Stale>`, `World::reading(entity) -> Option<EntityReading<'_>>`, `World::send_event(target, EventData)`, `World::bind_actor(entity, ActorInfo)`; one `Notice` variant per signal of `entity_contract.gd`.

Reset and dispose keep the original order: scheduler, commands, abort abilities, effects, diagnostics, abilities, tags, contributions. Tasks 10 and 13 insert their steps at those positions.

**Tests** (`entity::`, about 18): `notices_arrive_in_original_order`, `reset_is_reusable`, `dispose_is_terminal`, `dispose_during_notice_is_safe`, `event_reaches_listeners_and_triggers_once`, `rebinding_avatar_keeps_grants`, `two_entities_do_not_share_state`.

### Task 10: Abilities

**Source:** `abilities/` (without `costs/` and `tasks/`), `components/ability_runtime*`, `adapters/godot/abilities`, `domain/abilities`, `application/abilities`.

```rust
pub trait Ability {                       // &self: re-entrant like the original object
    fn activate(&self, cx: &mut AbilityCx<'_>) -> Flow;
    fn resume(&self, cx: &mut AbilityCx<'_>, wake: Wake) -> Flow { Flow::Returned }
    fn input_pressed(&self, cx: &mut AbilityCx<'_>) { cx.default_input_pressed() }
    fn active_input_pressed(&self, cx: &mut AbilityCx<'_>) {}
    fn input_released(&self, cx: &mut AbilityCx<'_>) { cx.default_input_released() }
    fn active_input_released(&self, cx: &mut AbilityCx<'_>) {}
    fn ended(&self, cx: &mut AbilityCx<'_>, cancelled: bool) {}   // the ability_ended signal
    fn renew(&mut self) {}                // per-execution instances (decision 5)
}
pub enum Flow { Returned, Waiting }       // Returned applies auto_end_on_activate_return
pub struct AbilityCx<'a> { pub world: &'a mut World, /* handle, scope */ }
impl World {
    pub fn grant(&mut self, entity: EntityId, definition: &Rc<AbilityDefinition>,
        options: GrantOptions) -> Result<AbilityHandle, GrantError>;
    pub fn try_activate(&mut self, handle: AbilityHandle, context: ActivationContext)
        -> Result<(), ActivationError>;
    pub fn end_ability(&mut self, handle: AbilityHandle, succeeded: bool);
    pub fn remove_ability(&mut self, handle: AbilityHandle, policy: RemovalPolicy) -> Result<(), Stale>;
}
pub enum ActivationError { AlreadyActive, OnCooldown, BlockedTag, MissingTag, InsufficientResources,
    InternalError, PendingRemoval, BlockedByActiveAbility, BlockedExternally, CapacityExceeded }
```

`AbilityDefinition` carries every authored property of `gameplay_ability_contract.gd`, including the activation, source and target tag queries, cancel and block queries, `retrigger_while_active`, `server_respects_remote_cancellation`, `replicate_input_directly`, shared cooldowns, event triggers, `input_id` and `input_action`, and a factory for instances. There is no activation-check override: the original has none.

**Tests** (`abilities::`, about 42): `grant_retire_and_regrant`, `activation_refusals_match_table`, `instancing_policies_match_table`, `renewed_instance_starts_fresh`, `passive_and_trigger_policies`, `input_hooks_and_defaults_match_table`, `tag_relationships_block_and_cancel`, `retrigger_restarts_active_instance`, `spec_is_reresolved_after_each_callback`, `end_order_matches_trace`, `end_is_not_revoke`, `ability_removing_itself_in_activate_is_safe`, `instance_pool_exhaustion_refuses`.

### Task 11: Costs, cooldowns and commit

**Source:** `abilities/costs/`, `ability_commit_*`, `cooldowns/`, `domain/abilities/{commit_rules,cost_math}`, `adapters/godot/{attributes/owned_charge,abilities/ability_cooldown_runtime,godot_cost_pricing}`, `application/ports/cost_pricing_port`.

**Interfaces:** `AbilityCx::commit() -> CommitResult`, `World::preview_cost(handle) -> CostPreview`, `World::cooldown(handle) -> CooldownState`; `trait CustomCost { fn check(..) -> CostCheck; fn prepare(..) -> Option<Box<dyn PreparedCost>>; fn prediction_kind(..); }`, prepared costs allocated at grant.

As built (2026-12-21): costs are prepared at commit, not at grant. `World::check_cost` and `preview_cost` return an `Rc` in room bounded by `Limits::receipts` (64), reserved when abilities are granted; full room answers `CapacityExceeded` before anything is paid. `CustomCost::prepare_in` is offered a settled prepared cost again (`PreparedCost: Any`, `settle`), so warmed custom costs allocate nothing; boxing a new one allocates once.

**Tests** (`commit::`, about 30): `insufficient_refuses_without_change`, `payment_happens_once`, `commit_statuses_match_table`, `custom_cost_failure_compensates_in_reverse`, `later_write_survives_compensation`, `no_refund_after_accepted_payment`, `cooldown_boundaries_in_seconds_and_turns`, `shared_cooldown_tags_across_sources`, `preview_has_no_effects`.

### Task 12: Ability tasks

**Source:** `abilities/tasks/` except the engine ones (move_to, root motion, animation, spawn_actor, overlap, velocity, visualize_targeting).

```rust
pub struct TaskId;
pub struct Wake { pub task: TaskId, pub succeeded: bool, pub reason: CancelReason, pub payload: TaskPayload }
pub enum CancelReason { None, AbilityEnded, AbilityAborted, AbilityRemoved, AscCleanup, CancelTag, Manual }
pub trait Task {
    fn start(&self, cx: &mut TaskCx<'_>) -> TaskStep;
    fn advance(&self, cx: &mut TaskCx<'_>, delta: f64) -> TaskStep { TaskStep::Pending }
    fn cancel(&self, cx: &mut TaskCx<'_>) {}
}
impl AbilityCx<'_> {
    pub fn wait(&mut self, wait: WaitSpec) -> Result<TaskId, TaskError>;    // built-in waits and External
    pub fn run(&mut self, task: Rc<dyn Task>) -> Result<TaskId, TaskError>; // custom and engine tasks
    pub fn group(&mut self, mode: GroupMode, members: &[TaskId]) -> Result<TaskId, TaskError>;
}
impl World { pub fn complete(&mut self, task: TaskId, succeeded: bool) -> Result<(), TaskError>; }
```

**Tests** (`tasks::`, about 29): `each_wait_wakes_once`, `external_completion_wakes_once`, `cancel_wakes_with_reason`, `all_and_any_groups`, `end_releases_only_own_tasks`, `late_event_after_cancel_is_ignored`, `dispose_while_waiting_cancels_once`, `persistent_cue_stops_with_scope`.

### Task 13: Command queue

**Source:** `abilities/ability_command_queue`, `adapters/godot/{godot_ability_command_target,godot_command_frame_budget,godot_net_command,godot_net_causal_trace}`, `application/ingress_ledger`.

**Interfaces:** `World::enqueue(entity, Command) -> Result<Receipt, QueueError>`; `enum DeliveryOrder { ReadyFirst, StrictFifo }`; capacity, budgets and trace from 4.3.

**Tests** (`commands::`, about 12): `orders_match_original`, `delayed_head_blocks_only_strict`, `work_admitted_in_callback_waits_for_next_flush`, `per_queue_and_shared_budgets_serve_all_entities`, `full_queue_refuses`, `trace_is_bounded_fifo`, `dispose_cancels_pending_in_sequence`.

### Task 14: Targeting data and cue delivery rules

**Source:** `target_data/`, `targeting/{target_filter,target_application_result,target_provider}`, `cues/{cue_wire,cue_binding,cue_flags,cue_handle,cue_playback*,cue_catalog}`, `networking/{cue_translator,target_data_translator}`, `domain/tags/tag_family`.

**Interfaces:** `TargetData` with inline hits; `World::apply_to_targets(source, &EffectSpec, &TargetData, &TargetFilter, &mut TargetReport)`; `CueCatalog::resolve(tag: TagId) -> Option<TagId>`; notices `CueExecuted`, `CueAdded`, `CueRemoved`; `trait TargetProvider` for confirmation states.

**Tests** (`targeting::`, `cues::`, about 18): `per_target_context_is_copied`, `one_apply_per_entity_across_colliders`, `report_lists_refused_and_missing`, `confirmation_modes_match_table`, `cue_resolves_to_parent_handler`, `binding_magnitude_is_normalized`, `persistent_cue_is_removed_once`, `missing_cue_changes_no_gameplay`.

Then `cargo test --locked -p gas_core --test allocations`: `warm_world_ticks_effects_tags_activations_without_allocating` covers Tasks 4 to 14.

### Task 15: Networking core

**Source:** `networking/`, `domain/networking`, `application/networking`, the component's receive API, `adapters/godot/godot_net_*` and `networking/`.

```rust
pub trait Transport { fn send(&mut self, peer: PeerId, packet: &[u8], reliability: Reliability) -> Result<(), SendError>; }
pub struct Session;   // server and client roles
impl Session {
    pub fn receive(&mut self, world: &mut World, from: PeerId, packet: &[u8]) -> Result<(), NetRefusal>;
    pub fn flush(&mut self, world: &mut World, transport: &mut dyn Transport, now_ms: u64);
}
pub struct DefinitionCatalog;
impl DefinitionCatalog {
    pub fn register(&mut self, name: &str) -> Result<DefinitionId, CatalogError>;   // decision 4
}
```

Byte format copied: schema version 4, 64 KiB per message, 1,024 text bytes, 64 batched messages, the limits of `gameplay_net_state.gd` and `gameplay_prediction_journal.gd`, 256 peers, name-table fingerprint. Reconciliation as the original (decisions 6 and 7).

**Tests** (`net::`, about 56): `bits_and_codec_match_golden_bytes`, `name_fingerprint_matches_original`, `definition_collision_is_refused`, `every_refusal_reason_is_typed`, `fuzzed_packets_mutate_nothing`, `ownership_and_authority_table`, `replay_and_stale_incarnation_rejected`, `delta_needs_acknowledged_baseline`, `loss_duplicate_reorder_converge`, `prediction_confirm_and_reject_restores`, `chained_prediction_rejection_reverses_in_order`, `late_join_and_rejoin_receive_snapshot`, `visibility_limits_recipients`, `original_handshake_is_refused`.

### Task 16: Godot node, world access, signals and scene abilities

**Files:** create `crates/gas_godot/` as an `rlib` only. It declares no `ExtensionLibrary`, `cdylib` or `.gdextension`: its classes register through the library that links it, which is the user's own crate in a code-first game and the generated `frameworks_game` in a game with graphs, so a game has one native library and one world. `crates/godot` is the editor addon and is not part of a game. GAS_Core is Rust only (canon 1.1): the node adds no `#[func]`. A signal is emitted only when `has_connections` says it is connected (decision 9).

**Source:** `components/ability_system_component/ability_system_component`, `targeting/ability_system_locator`, `adapters/godot` publication adapters, `adapters/godot/abilities/ability_instancing_runtime`.

**Interfaces:** `AbilitySystemComponent` with the original exports, methods and signals; `with_world<R>(run: impl FnOnce(&mut World) -> R) -> Result<R, WorldUnavailable>`; the world is lent to handlers while a signal is emitted by swapping it into the host against an empty stand-in (no core change, no unsafe); no `#[func]` takes `bind_mut`. A scene ability is a `Node` implementing the ability trait through `#[godot_dyn]`, instantiated from its `PackedScene` and added under the component's internal `Abilities` node; `_process` advances the entity and drains deferred work.

**Tests** (headless, about 9): `node_signals_match_original_order`, `handler_reentering_applies_effect`, `handler_freeing_target_is_safe`, `exit_tree_disposes`, `avatar_rebinding_emits_change`, `scene_ability_is_instanced_per_policy`.

### Task 17: Definitions in code and registries

**Source:** authored properties of `effects/`, `magnitudes/`, `abilities/`, `cues/`, `gameplay_tag/`, `editor/asset_validator*`, `reference/`.

**Interfaces:** `EffectDefinition`, `AbilityDefinition` and cue registrations built in Rust, identified by the name they are registered with (decision 4); tags declared in Rust; `validate(definition) -> ValidationReport` with the original findings that still apply to a typed definition. No Godot resource class, no file format and no generator.

**Tests** (about 4): `validator_findings_match_table`, `registered_names_are_unique`.

### Task 18: Engine targeting, engine tasks and animation

**Source:** `targeting/` (service, providers, presets, reticles), `animation/`, the engine tasks excluded in Task 12.

**Tests** (headless, about 12): `ray_and_overlap_hits_2d_and_3d`, `preset_pipeline_filters_and_sorts`, `provider_confirm_cancel_lifecycle`, `server_range_validation`, `animation_claim_is_exclusive`, `engine_task_cancels_with_ability`.

### Task 19: Cue presentation

**Source:** `cues/{cue_notify,cue_handler,cue_registry,cue_entry,cue_animation,cue_pool_bucket,notifies/}`, `managers/`.

**Tests** (headless, about 6): `burst_and_looping_lifecycle`, `pool_reuses_instances`, `uniqueness_flags`, `headless_missing_scene_changes_nothing`.

### Task 20: Transport

**Source:** `networking/transport/net_transport*`. **Interfaces:** `impl Transport` over `MultiplayerPeer`.

**Tests** (about 5): `two_processes_converge_over_enet`, `three_peers_see_authority_state`, `malformed_packet_from_peer_is_dropped`, `peer_drop_and_rejoin_recovers`. One run of each, short timeouts.

### Task 21: Observability

**Source:** `debug/`, `utilities/`.

`observe.rs` gives detached readings; `gas_godot` shows the overlay and the debug commands. The original's inspectors and editors edit resources, which the port does not have, so they are not applicable. The advanced debugger of canon chapter 17 is not part of this port.

**Tests** (about 6): `readings_do_not_mutate`, `debug_commands_match_table`; the overlay is checked once by hand with a screenshot.

### Task 22: Sample, consumers, export and documentation

**Source:** `examples/action_sample`, `addons/GAS_Engine/reference`, `documentation/`, `llms.md`.

**Files:** create `examples/action_sample/`, `docs/GAS_Core_API.md`, `docs/GAS_Migration.md`; modify `xtask/src/consumer.rs`.

- [x] Port the sample to Rust with its scenes, keeping behavior.
- [ ] Moved to the visual integration phase: link GAS into the generated game library: when a project uses GAS_Core, `compiler` names it in the generated crate and `builder` adds it to the approved dependencies, installs and exports it with the same `.gdextension`. It needs the visual catalog first; the code-first path is covered by the sample.
- [ ] `cargo xtask export` covers: code-first consumer without scenes, scene-based sample, debug and release export, runtime library with no editor, compiler or Iced linked.
- [ ] Sample tests (about 8): `sample_scenario_matches_original`, `readme_quick_start_compiles_and_runs`, `equipment_grant_is_retired_exactly` (the scenario of `cross_feature_vertical_scenarios` that used the GLoot bridge, granted with a named source instead).
- [ ] Migration guide: every public declaration with its disposition (equivalent, facade, not applicable, approved difference), how `await` becomes a wait, and how an authored resource of the original is written in Rust.

Status of the open items: the editor-generated library now links GAS and the cores when a document holds game content (`compiler::link`, with `builder`'s `approved_cores.lock`). `cargo xtask export` exports the sample in debug and release and runs it; it has no separate consumer without scenes. The sample checks itself by engine receipts (ending in `ok action_sample_passed`), not by the named tests. [GAS_Migration.md](GAS_Migration.md) is written; the disposition of each file and method is in the port map.

### Task 23: Parity, performance and closure

- [ ] (not done: reduced sample, see Editor_Retest) Check in Godot, against the original, every behavior the port map marks as compared: zero unapproved differences.
- [x] Benchmarks at 10, 100 and 1,000 with the original `test/perf` workloads (effects, components, tag lookups, recomposition, passive reevaluation, targeting queries, network serialization, teardown) plus grant and retire, commands, scheduler and periodic, and real ENet (pattern of `crates/builder/tests/perf`). Thresholds written first; median equal or better, no reproducible tail regression; p50, p95, p99 and allocations under `artifacts/retest/`.
- [x] One soak of 10 minutes with the two-process session; memory after teardown returns to baseline.
- [x] Port map has no `pending` row (bridge rows are `excluded`); each area reviewed against its source.
- [x] Full gates once: `cargo fmt --all -- --check`, `cargo lint`, `cargo xtask visual`, `cargo xtask export`, `cargo build --locked -p editor`.
- [x] Redeploy to the sandbox following `CLAUDE.md` section 17 and record both results in `docs/Editor_Retest.md`.

Status at closure (2026-12-20, "GAS port: closure gates"): the benchmark timings are of the port alone, not side by side with the original workloads (owner ruling: no comparison harness), and memory after the soak's teardown was not compared with a baseline. The sandbox has been frozen since.

## 8. Public surface by task

Methods of the original component, without prefixes shared by a family. The port map holds one row per method.

| Task | Methods | Signals |
|---|---|---|
| 5, 7 | `register_attribute_set`, `unregister_attribute_set`, `get_attribute`, `has_attribute`, `get_attribute_base`, `get_attribute_current`, `get_attribute_up_to_channel`, `set_attribute_base`, `apply_attribute_base_delta`, `initialize_attribute_overrides`, `read_attribute`, `uses_channel_folded_contracts` | `attribute_changed`, `live_magnitude_cycle_aborted` |
| 4, 7 | `add_tag`, `remove_tag`, `set_tag_count`, `clear_tag`, `has_tag`, `has_tag_exact`, `has_any_tags`, `has_all_tags`, `get_tag_duration_remaining`, `get_tag_turns_remaining` | `tag_added`, `tag_removed`, `tag_count_changed`, `tag_or_child_count_changed`, `tag_or_child_presence_changed` |
| 7, 8 | `apply_gameplay_effect`, `apply_effect_spec`, `apply_effect_spec_to_target`, `apply_gameplay_effect_result`, `apply_effect_spec_result`, `apply_effect_spec_to_target_result`, `remove_active_effect`, `remove_active_effect_by_handle`, `remove_active_effects`, `remove_active_effect_stacks`, `remove_effects_with_tag`, `remove_effects_from_source`, `get_active_effect`, `get_active_effects`, `find_active_effects`, `find_active_effect_handles`, `count_active_effects`, `read_active_effect`, `set_active_effect_level`, `set_active_effect_stack_count`, `set_active_effect_duration`, `update_active_effect_set_by_caller`, `get_effect_duration_remaining`, `get_effect_turns_remaining`, `advance_turn`, `get_effect_target`, `find_source_asc`, `find_effect_handle_that_granted` | `effect_applied_to_target`, `effect_received`, `effect_application_refused`, `gameplay_effect_application_finished`, `gameplay_effect_executed`, `active_effect_added`, `active_effect_removed`, `active_effect_refreshed`, `gameplay_effect_removal_finished`, `active_effect_inhibition_changed`, `effect_requirement_cycle_aborted`, `active_effect_time_changed`, `active_effect_stack_changed`, `active_effect_stack_overflowed` |
| 9 | `init_ability_actor_info`, `send_gameplay_event`, `try_send_gameplay_event`, `dispatch_effect_events`, `emit_tag_change`, `emit_attribute_changed`, `can_accept_gameplay`, `cleanup`, `dispose` | `gameplay_event_received`, `ability_actor_info_changed` |
| 10 | `give_ability`, `give_ability_with_options`, `give_ability_script`, `give_ability_and_activate_once`, `set_remove_ability_on_end`, `remove_ability`, `remove_ability_handle`, `clear_all_abilities`, `clear_abilities_with_input`, `get_ability_spec`, `get_ability_specs`, `find_ability_specs`, `find_ability_spec_by_input`, `find_ability_spec_by_script`, `read_ability`, `can_activate_ability`, `can_activate_ability_handle`, `try_activate_ability_handle`, `try_activate_abilities_by_query`, `cancel_abilities_with_tags`, `cancel_abilities_matching`, `cancel_all_abilities`, `block_abilities_with_query`, `unblock_abilities_with_query`, `is_ability_blocked`, `bind_ability_to_input`, `bind_ability_handle_to_input`, `ability_local_input_pressed`, `ability_local_input_released`, `ability_local_input_action_pressed`, `ability_local_input_action_released`, `get_held_inputs` | `ability_granted`, `ability_activated`, `ability_activation_failed`, `ability_activation_failed_with_tag`, `ability_spec_changed`, `ability_runtime_ended` |
| 11 | `can_afford_cost`, `admits_owned_charge`, `apply_owned_charge`, `get_ability_cooldown_state` | `ability_committed` |
| 12 | `register_ability_task`, `cancel_ability_tasks`, `input_confirm`, `input_cancel`, `submit_ability_target_data` | `generic_confirmed`, `generic_cancelled` |
| 14 | `execute_cue`, `activate_persistent_cue`, `deactivate_persistent_cue`, `remove_all_gameplay_cues` | `cue_executed` |
| 15 | `apply_replicated_attribute` | |

## 9. Source test disposition

Counts are source test functions. Every file appears once.

| Task | Source test files |
|---|---|
| 4 | `handle_facade` 13, `runtime_integrity_boundaries` 11, `native_boundary_contracts` 9, `tag_queries` 26, `gameplay_tag_query` 22, `tag_registry` 18, `gameplay_tag_redirects` 14, `gameplay_tag_tree` 9, `hierarchical_tag_counts` 8, `project_gameplay_tags` 7 |
| 5 | `attribute_aggregation` 17, `channel_folded_aggregate_algebra` 11, `attribute_rollback_receipts` 23, `attribute_evaluation` 15, `attribute_reference` 15, `attribute_captures` 9, `attribute_based_readings` 7, `aggregator_policy` 3, `compatibility_profile` 5 |
| 6 | `gameplay_magnitudes` 12, `modifier_magnitudes` 10, `gameplay_live_magnitudes` 10, `gameplay_scalable_float` 3 |
| 7 | `effect_pipeline` 17, `effect_lifecycle` 15, `effect_lifetime_definition` 26, `periodic_effects` 16, `effect_mutation_and_timing` 12, `effect_context` 20, `context_per_target` 12, `spec_isolation` 11, `scheduler_reentrancy` 10, `delivery_and_clock_integrity` 6, `snapshot_depth_and_source_tags` 10, `gameplay_effect_execute_hooks` 13, `typed_execution_output` 12, `refusal_statuses` 12, `effect_application_certification` 2 |
| 8 | `gameplay_effect_stacking` 26, `gameplay_effect_stacking_refusal` 2, `live_stack_scaling_and_purge` 7, `gameplay_effect_inhibition` 15, `gameplay_effect_immunities` 12, `gameplay_effect_components` 19, `gameplay_effect_chains` 14, `gameplay_effect_ability_grants` 12, `gameplay_effect_handles_and_queries` 20, `semantic_effect_membership` 8, `semantic_commit_and_chain` 4, `semantic_runtime_state` 6, `effect_index_scaling` 9, `gf_empty_cohort_regression` 2 |
| 9 | `entity_composition` 13, `asc_teardown_ownership` 7, `ability_actor_info` 6, `gameplay_events` 17, `event_activation_payload` 19, `execution_scope` 4 |
| 10 | `ability_activation_policies` 17, `ability_lifecycle` 26, `ability_spec_and_handle` 25, `ability_instancing` 13, `ability_input` 18, `ability_set` 7, `ability_tag_relationships` 6, `ability_tag_semantics` 20, `ability_query_surface` 19, `explicit_ability_lifecycle` 10, `ability_loadout_contract_walk` 1 |
| 11 | `ability_commit` 19, `ability_commit_contract` 23, `commit_preflight_contract` 7, `commit_and_activation_order` 12, `ability_cost_pricing` 20, `gameplay_ability_cost_resolver` 12, `ability_custom_costs` 16, `cost_preview` 5, `cooldown_state` 13 |
| 12 | `ability_tasks` 29, `ability_task_groups` 11, `ability_task_library` 25, `new_ability_tasks` 12, `new_ability_task_behaviour` 19, `ability_persistent_cues` 4 |
| 13 | `code_authoring_and_commands` 25, `s5_causal_trace` 3, `s3_residual_guarantees` 5, `s5_residual_models` 4, `s5_transition_models` 3 |
| 14 | `target_data` 13, `target_data_locations` 8, `ability_target_application` 13, `target_confirmation_policy` 8, `target_provider_lifecycle` 19, `cue_hierarchy` 15, `project_gameplay_cues` 11 |
| 15 | `network_ability_policies` 12, `network_activation_replication` 4, `network_authority` 17, `network_authority_requests` 14, `network_batching` 19, `network_bit_stream` 22, `network_codec` 15, `network_codec_refusals` 3, `network_entity_lifecycle` 17, `network_entity_replication` 7, `network_peer_identity` 12, `network_replication` 19, `network_s4_guarantees` 15, `network_sync_point` 6, `networking_identity` 20, `prediction_journal` 9, `prediction_rejection_outcome` 4, `prediction_window` 14, `replicated_attribute_signals` 2, `s5_wire_fuzz` 6 |
| 16 | `ability_system_locator` 9 |
| 17 | `gameplay_asset_validator` 21; not applicable without authored assets: `effect_asset_authoring` 7, `effect_authoring_one_hit_walk` 1, `effect_authoring_session_walk` 1, `s5_authoring_equivalence` 6 |
| 18 | `targeting_2d` 13, `targeting_3d` 12, `targeting_presets` 12, `targeting_reticle` 6, `targeting_lifecycle_end_to_end_walk` 10, `targeting_to_three_victims_walk` 1, `animation_ownership` 14 |
| 19 | `cue_manager_surface` 6, `cue_templates` 6, `gameplay_cues` 25, `gameplay_cue_effects` 13 |
| 20 | `network_transport` 13, `network_enet_three_peers` 1, `integration/network_two_processes` 4, `real_transport_conditions_walk` 7, `network_conditions_end_to_end_walk` 11 |
| 21 | `gas_debug_commands` 23, `gas_debug_overlay` 21, `gas_debug_overlay_in_a_themed_game` 2, `gas_runtime_debugger` 25, `gas_runtime_debugger_panel` 5; not applicable without resources to edit: `gameplay_attribute_inspector` 7, `gameplay_effect_editor` 16, `gameplay_tag_inspector_plugin` 5, `gameplay_tag_query_editor` 19 |
| 22 | `reference_abilities` 9, `action_sample_probe` 7, `readme_quick_start` 8, `worked_example` 1, `cross_feature_vertical_scenarios` 5, `cross_subsystem_invariants` 3 |
| 23 | `parity_corpus` 5, `randomized_regression` 2, `performance_and_determinism` 8, `s6_hot_path_profiles` 8, `gf_runtime_optimization` 20, `indexed_search_performance_certification` 4 (allocation test and benchmarks) |
| Not applicable | `dependency_inversion` 17, `final_hexagonal_contracts` 4, `editor_separation` 2 (the crate graph enforces them); `uncalled_public_surface` 7 (warnings are errors); `smoke` 13, `gas_engine_plugin_autoload` 13, `source_migration` 6, `authoring_friction` 2 (GDScript plugin lifecycle and measurements of the old API) |
| Excluded by the owner | `dialogic_bridge` 23, `gloot_bridge` 15, `quest_system_bridge` 19, `integration_availability` 4 |

A "not applicable" file is read before it is marked: a behavior guarantee found inside it moves to the owning task.
