# GAS_Core Port Map

Internal engineering record. It is not part of the product documentation.

Records where each unit of GAS_Engine `89d829527a036e6b4610966087f993c6e98172b6` lands and what has
been proven about the boundary. The source tables are filled by the port map task of
[GAS_Port_Plan.md](GAS_Port_Plan.md).

Task numbers are those of the plan. A row is `pending` until its task ports it, then `ported`;
bridge rows are `excluded`. A difference from the original is noted on its row.

Added beyond the original since the port (2026-12-22, for State trees,
[States_Core_Design_ADR.md](States_Core_Design_ADR.md)): scoped holds in `gas_core` (`world/scope.rs`).
A tag count or effect a scope holds is left alone by the ported removal, stack and tag operations;
only its holder, or a reset of the entity, takes it away.

Also added beyond the original: `World::reduce_cooldown` and `World::reset_cooldown`
(`gas_core`, `world/ability/cooldown.rs`), with cooldown questions and cuts by ability name on
`AbilitySystemComponent`.

Ability graphs are also beyond the original: the compiler writes a class marked as an ability graph
as an implementation of `world::Ability`, with no change to a ported algorithm, and the `Ability`
table says how a row starts and where it runs (`Triggers`, `Activation`, `NetExecution`). The
component gained `press_input`, `release_input` and `send_gameplay_event_about`. See "Ability graphs"
in [GAS_Core_API.md](GAS_Core_API.md).

Engine status of the rows: "no engine run" records the state when the owner stopped engine probes
(2026-12-20). Rows the sample game ran afterwards in Godot say so; the source test rows keep the
disposition decided then.

## Boundary evidence

Run on 2026-12-20 over revision `0f4ba66`: Godot `4.8.stable.steam.6b1d9928d`, gdext 0.5.6, Rust
1.100.1, Windows x86_64 MSVC, headless. The spike code was discarded; logs are in
`artifacts/retest/gas-boundary-0f4ba66/`.

| Assumption | Result |
|---|---|
| A game `cdylib` carries an adapter `rlib` with its own `#[gdextension]`, built with `GDRUST_MAIN_EXTENSION` | Holds. Classes of both exist in the editor binary and in Debug and Release exports. The adapter also builds alone with its entry point. |
| A `#[godot_dyn]` trait of the adapter is implemented by a game resource, held by another resource, saved and reloaded | Holds: reloaded from `.tres` without cache and called through `DynGd`. |
| A scene node implements the ability trait | Holds: packed, saved, reloaded, instantiated, added as a child and called through the trait, keeping its exported value and state. |
| A handler re-enters the world while a signal is emitted | Holds with the parked world: order `1, 2, -2, -1`, no borrow error, and a nested access without parking is refused. Parking allocates nothing. |
| The original component is driven from Rust | Holds with no GDScript of our own: effect applied (health 100 to 90, one `attribute_changed`), fixture ability run, its `await` completed by emitting its signal, one `ability_ended`. |

Constraints found:

- The adapter's `ExtensionLibrary` type must be `pub`. Private, it is never constructed when the
  adapter is a dependency, and `warnings = "deny"` stops the build.
- The first headless import of a project holding any gdext library ends Godot with a segmentation
  fault after the import is written: one library, the composed one and the current `frameworks.dll`
  alike; none without a library. It is the Godot defect reported as godotengine/godot 125063 and
  111048. Writing `.godot/extension_list.cfg` before the first import avoids it (3 of 3), as
  `xtask/src/consumer.rs` already does; `builder::import` asks twice instead. Orchestrator's
  workflows hold no import step to compare, and Unreal has no equivalent step.
- Every signal emission through gdext allocates in Rust, listeners or not: `emit_signal` once, the
  typed `emit` twice. `Object::has_connections` allocates nothing.
- A typed array of the original is filled through the variant that returns it:
  `object.call("get", name).call("append", value)`.
- Bindings need `GDRUST_GODOT_BIN`, and export templates are under the Steam
  `editor_data/export_templates/4.8.stable`.

## Source units

| Source (`addons/GAS_Engine/`) | Task | Destination | State |
|---|---|---|---|
| `abilities/ability_commit_preflight.gd` | 11 | gas_core cost | ported: `gas_core` world |
| `abilities/ability_commit_result.gd` | 11 | gas_core cost | ported: `gas_core` world |
| `abilities/ability_lifecycle_runtime.gd` | 10 | gas_core abilities | ported: `gas_core` world |
| `abilities/costs/gameplay_ability_cost.gd` | 11 | gas_core cost | ported: `gas_core` world |
| `abilities/costs/gameplay_ability_cost_resolver.gd` | 11 | gas_core cost | ported: `gas_core` world |
| `abilities/costs/gameplay_ability_cost_transaction.gd` | 11 | gas_core cost | ported: `gas_core` world |
| `abilities/costs/gameplay_ability_custom_cost.gd` | 11 | gas_core cost | ported: `gas_core` world |
| `abilities/costs/gameplay_ability_custom_cost_check.gd` | 11 | gas_core cost | ported: `gas_core` world |
| `abilities/costs/gameplay_ability_prepared_custom_cost.gd` | 11 | gas_core cost | ported: `gas_core` world |
| `abilities/costs/gameplay_resolved_cost.gd` | 11 | gas_core cost | ported: `gas_core` world |
| `abilities/costs/gameplay_resolved_cost_entry.gd` | 11 | gas_core cost | ported: `gas_core` world |
| `abilities/gameplay_ability.gd` | 10 | gas_core abilities | ported: `gas_core` world |
| `abilities/gameplay_ability_activation_context.gd` | 10 | gas_core abilities | ported: `gas_core` world |
| `abilities/gameplay_ability_actor_info.gd` | 9 | gas_core entity | ported: `gas_core` world |
| `abilities/gameplay_ability_command_queue.gd` | 13 | gas_core commands | ported: `gas_core` world |
| `abilities/gameplay_ability_commit_api.gd` | 11 | gas_core cost | ported: `gas_core` world |
| `abilities/gameplay_ability_contract.gd` | 10 | gas_core abilities | ported: `gas_core` world |
| `abilities/gameplay_ability_definition_snapshot.gd` | 10 | gas_core abilities | ported: `gas_core` world |
| `abilities/gameplay_ability_effect_source.gd` | 10 | gas_core abilities | ported: `gas_core` world |
| `abilities/gameplay_ability_event_trigger.gd` | 10 | gas_core abilities | ported: `gas_core` world |
| `abilities/gameplay_ability_execution_api.gd` | 10 | gas_core abilities | ported: `gas_core` world |
| `abilities/gameplay_ability_grant_options.gd` | 8 | gas_core effects | ported: `gas_core` world |
| `abilities/gameplay_ability_named_source.gd` | 10 | gas_core abilities | ported: the definition's factory; names by script are the adapter's (Task 17) |
| `abilities/gameplay_ability_node_source.gd` | 10 | gas_core abilities | ported: `gas_godot::locator::find_for_node` finds the component of a node |
| `abilities/gameplay_ability_set.gd` | 10 | gas_core abilities | ported: `gas_core` world; `Session::grant_set` refuses on a client |
| `abilities/gameplay_ability_set_entry.gd` | 10 | gas_core abilities | ported: `gas_core` world |
| `abilities/gameplay_ability_set_handles.gd` | 10 | gas_core abilities | ported: `gas_core` world |
| `abilities/gameplay_ability_source.gd` | 10 | gas_core abilities | ported: `gas_core` world |
| `abilities/gameplay_ability_spec.gd` | 10 | gas_core abilities | ported: `gas_core` world |
| `abilities/gameplay_ability_tag_relationship.gd` | 10 | gas_core abilities | ported: `gas_core` world |
| `abilities/gameplay_ability_tag_relationships.gd` | 10 | gas_core abilities | ported: `gas_core` world |
| `abilities/prepared_ability_grant.gd` | 8 | gas_core effects | ported: `gas_core` world |
| `abilities/tasks/ability_task_ability_state.gd` | 12 | gas_core tasks | ported: `Wait::External`; state names are the adapter's (Task 17) |
| `abilities/tasks/ability_task_animation_shape.gd` | 18 | gas_godot tasks | ported: compiles and lints; no engine run (owner stopped engine probes 2026-12-20) |
| `abilities/tasks/ability_task_factory.gd` | 12 | gas_core tasks | ported: `gas_core` world |
| `abilities/tasks/ability_task_move_to.gd` | 18 | gas_godot tasks | ported: compiles and lints; no engine run (owner stopped engine probes 2026-12-20) |
| `abilities/tasks/ability_task_network_sync_point.gd` | 12 | gas_core tasks | ported: `Wait::Sync` |
| `abilities/tasks/ability_task_play_animation_and_wait.gd` | 18 | gas_godot tasks | ported: compiles and lints; no engine run (owner stopped engine probes 2026-12-20) |
| `abilities/tasks/ability_task_repeat.gd` | 12 | gas_core tasks | ported: `gas_core` world |
| `abilities/tasks/ability_task_root_motion.gd` | 18 | gas_godot tasks | ported: compiles and lints; no engine run (owner stopped engine probes 2026-12-20) |
| `abilities/tasks/ability_task_runtime.gd` | 12 | gas_core tasks | ported: `gas_core` world |
| `abilities/tasks/ability_task_spawn_actor.gd` | 18 | gas_godot tasks | ported: compiles and lints; no engine run (owner stopped engine probes 2026-12-20) |
| `abilities/tasks/ability_task_visualize_targeting.gd` | 18 | gas_godot tasks | ported: compiles and lints; no engine run (owner stopped engine probes 2026-12-20) |
| `abilities/tasks/ability_task_wait_ability_activated.gd` | 12 | gas_core tasks | ported: `gas_core` world |
| `abilities/tasks/ability_task_wait_ability_commit.gd` | 11 | gas_core cost | ported: `Wait::Committed` |
| `abilities/tasks/ability_task_wait_ability_ended.gd` | 12 | gas_core tasks | ported: `gas_core` world |
| `abilities/tasks/ability_task_wait_attribute_change.gd` | 12 | gas_core tasks | ported: `gas_core` world |
| `abilities/tasks/ability_task_wait_attribute_ratio_threshold.gd` | 12 | gas_core tasks | ported: `gas_core` world |
| `abilities/tasks/ability_task_wait_attribute_threshold.gd` | 12 | gas_core tasks | ported: `gas_core` world |
| `abilities/tasks/ability_task_wait_confirm_cancel.gd` | 12 | gas_core tasks | ported: `gas_core` world |
| `abilities/tasks/ability_task_wait_delay.gd` | 12 | gas_core tasks | ported: `gas_core` world |
| `abilities/tasks/ability_task_wait_effect_applied_to_target.gd` | 12 | gas_core tasks | ported: `gas_core` world |
| `abilities/tasks/ability_task_wait_effect_blocked_by_immunity.gd` | 12 | gas_core tasks | ported: `gas_core` world |
| `abilities/tasks/ability_task_wait_gameplay_effect_applied.gd` | 12 | gas_core tasks | ported: `gas_core` world |
| `abilities/tasks/ability_task_wait_gameplay_effect_removed.gd` | 12 | gas_core tasks | ported: `gas_core` world |
| `abilities/tasks/ability_task_wait_gameplay_effect_stack_change.gd` | 12 | gas_core tasks | ported: `gas_core` world |
| `abilities/tasks/ability_task_wait_gameplay_event.gd` | 12 | gas_core tasks | ported: `gas_core` world |
| `abilities/tasks/ability_task_wait_input.gd` | 12 | gas_core tasks | ported: `gas_core` world |
| `abilities/tasks/ability_task_wait_overlap.gd` | 18 | gas_godot tasks | ported: compiles and lints; no engine run (owner stopped engine probes 2026-12-20) |
| `abilities/tasks/ability_task_wait_state.gd` | 12 | gas_core tasks | ported: `gas_core` world |
| `abilities/tasks/ability_task_wait_tag_added.gd` | 12 | gas_core tasks | ported: `gas_core` world |
| `abilities/tasks/ability_task_wait_tag_count_change.gd` | 12 | gas_core tasks | ported: `gas_core` world |
| `abilities/tasks/ability_task_wait_tag_query.gd` | 12 | gas_core tasks | ported: `gas_core` world |
| `abilities/tasks/ability_task_wait_tag_removed.gd` | 12 | gas_core tasks | ported: `gas_core` world |
| `abilities/tasks/ability_task_wait_target_data.gd` | 12 | gas_core tasks | ported: `Wait::TargetData` |
| `abilities/tasks/ability_task_wait_velocity_change.gd` | 18 | gas_godot tasks | ported: compiles and lints; no engine run (owner stopped engine probes 2026-12-20) |
| `abilities/tasks/gameplay_ability_task.gd` | 12 | gas_core tasks | ported: `gas_core` world |
| `abilities/tasks/gameplay_ability_task_group.gd` | 12 | gas_core tasks | ported: `gas_core` world |
| `adapters/godot/abilities/ability_activation_policy_runtime.gd` | 10 | gas_core abilities | ported: `gas_core` world |
| `adapters/godot/abilities/ability_commit_contract.gd` | 11 | gas_core cost | ported: `gas_core` world |
| `adapters/godot/abilities/ability_cooldown_runtime.gd` | 11 | gas_core cost | ported: `gas_core` world |
| `adapters/godot/abilities/ability_failure_tags.gd` | 10 | gas_core abilities | ported: `failure_tag` in `gas_godot`, renamed by project settings `gas_core/failure_tags/<number>` |
| `adapters/godot/abilities/ability_instancing_runtime.gd` | 16 | gas_godot node | ported: `scene_ability`, a factory of scene instances held as children of the component |
| `adapters/godot/abilities/ability_query_runtime.gd` | 10 | gas_core abilities | ported: `gas_core` world |
| `adapters/godot/abilities/ability_tag_semantics_runtime.gd` | 10 | gas_core abilities | ported: `gas_core` world |
| `adapters/godot/abilities/gameplay_ability_activation_result.gd` | 10 | gas_core abilities | ported: `gas_core` world |
| `adapters/godot/abilities/gameplay_ability_activation_scope.gd` | 10 | gas_core abilities | ported: `gas_core` world |
| `adapters/godot/abilities/gameplay_ability_instancing_port.gd` | 16 | gas_godot node | ported: `Ability` and `AbilityFactory` in the core; `scene_ability` in the adapter |
| `adapters/godot/abilities/gameplay_ability_rule_port.gd` | 10 | gas_core abilities | ported: `gas_core` world |
| `adapters/godot/abilities/gameplay_cost_preview_port.gd` | 10 | gas_core abilities | ported: `gas_core` world |
| `adapters/godot/ability_activation_gate.gd` | 10 | gas_core abilities | ported: `gas_core` world |
| `adapters/godot/attributes/gameplay_attribute_rollback.gd` | 5 | gas_core attributes | ported: `Receipt`; the owner signals in Task 9 |
| `adapters/godot/attributes/gameplay_attribute_write_journal.gd` | 5 | gas_core attributes | ported: `WriteJournal`; batches with ownership in Task 10 |
| `adapters/godot/attributes/gameplay_owned_charge.gd` | 11 | gas_core cost | ported: `gas_core` world |
| `adapters/godot/cues/gameplay_cue_params_runtime.gd` | 4 | gas_core signals | ported: `World::cue_params` |
| `adapters/godot/effects/gameplay_effect_active_registry.gd` | 7 | gas_core effects | partial: effects stay in application order; the stack to join, immunities and effects waiting for a tag are found through derived position lists (`world/stack_index.rs`, kept by `commit.rs` and `removal.rs`); lookups by handle read a list of handle numbers and the capacity count is a running sum of the modifiers held, under the same writers; the cleanup empties them; Rust: `world/stack_index/tests.rs` (each list against a walk through removal inside a notice, a purge put back, a negative requirement and cleanup; 1 candidate against a walk of 1,003) and `one_tag_that_moves_is_judged_nearest_name_first_and_deferred_ones_as_applied`; Godot: the original's own tests of these lists ran at the pin (2026-12-22, 21/21, `artifacts/retest/gas-perf/original-89d8295.md`); within one tag a row put back is filed last, as in the original (`world/stack_index/tests/order.rs`); differences: lists of positions in place of filed rows, no lookup of an effect by identity, and a requirement that names no tag is not filed or judged again on a tag change, where the original reads those first (its answer cannot move, and one that already asks to leave refuses the application, so no result or notice differs); no comparable original timing, port latency under `effect_index_scaling` |
| `adapters/godot/effects/gameplay_effect_chain_runtime.gd` | 8 | gas_core effects | ported: `gas_core` world |
| `adapters/godot/effects/gameplay_effect_component_context_port.gd` | 8 | gas_core effects | ported: `EffectHooks`, which is handed the world |
| `adapters/godot/effects/gameplay_effect_component_target_port.gd` | 8 | gas_core effects | ported: `EffectHooks`, which is handed the world |
| `adapters/godot/effects/gameplay_effect_evaluation_port.gd` | 7 | gas_core effects | ported: `gas_core` effects |
| `adapters/godot/effects/gameplay_effect_handle_registry.gd` | 7 | gas_core effects | ported: `EffectHandle` carries its entity; no registry |
| `adapters/godot/effects/gameplay_effect_inhibition_runtime.gd` | 7 | gas_core effects | ported: `gas_core` world |
| `adapters/godot/effects/gameplay_effect_lifetime_definition.gd` | 7 | gas_core effects | ported: `gas_core` effects |
| `adapters/godot/effects/gameplay_effect_mutations.gd` | 7 | gas_core effects | ported: `gas_core` world |
| `adapters/godot/effects/gameplay_effect_operations_port.gd` | 7 | gas_core effects | ported: `gas_core` world |
| `adapters/godot/effects/gameplay_effect_refusal_log.gd` | 7 | gas_core effects | ported: `Refused` notices; the bounded log is debugger tooling (Task 22) |
| `adapters/godot/effects/gameplay_effect_refusal_record.gd` | 7 | gas_core effects | ported: `Refused` notices; the bounded log is debugger tooling (Task 22) |
| `adapters/godot/effects/gameplay_effect_scheduler.gd` | 7 | gas_core effects | ported: `gas_core` world |
| `adapters/godot/effects/gameplay_live_magnitude_registry.gd` | 7 | gas_core effects | ported: `gas_core` world |
| `adapters/godot/effects/gameplay_native_chain_delivery.gd` | 7 | gas_core effects | ported: `gas_core` world |
| `adapters/godot/events/gameplay_event_runtime.gd` | 9 | gas_core entity | ported: `gas_core` world |
| `adapters/godot/godot_ability_activation_publication.gd` | 16 | gas_godot node | ported: `relay.rs`, signals only when connected |
| `adapters/godot/godot_ability_command_target.gd` | 13 | gas_core commands | ported: `gas_core` world |
| `adapters/godot/godot_ability_rules.gd` | 10 | gas_core abilities | ported: `gas_core` world |
| `adapters/godot/godot_attribute_publication.gd` | 16 | gas_godot node | ported: `relay.rs`, signals only when connected |
| `adapters/godot/godot_command_frame_budget.gd` | 13 | gas_core commands | ported: `gas_core` world |
| `adapters/godot/godot_cost_pricing.gd` | 11 | gas_core cost | ported: `gas_core` world |
| `adapters/godot/godot_effect_chain_delivery.gd` | 8 | gas_core effects | ported: `gas_core` world |
| `adapters/godot/godot_effect_component_contexts.gd` | 8 | gas_core effects | ported: `EffectHooks`, which is handed the world |
| `adapters/godot/godot_effect_component_target.gd` | 8 | gas_core effects | ported: `EffectHooks`, which is handed the world |
| `adapters/godot/godot_effect_evaluation.gd` | 7 | gas_core effects | ported: `gas_core` effects |
| `adapters/godot/godot_effect_lifecycle_commands.gd` | 7 | gas_core effects | ported: `gas_core` world |
| `adapters/godot/godot_effect_operations.gd` | 7 | gas_core effects | ported: `gas_core` world |
| `adapters/godot/godot_effect_publication.gd` | 7 | gas_core effects | ported: `gas_core` world |
| `adapters/godot/godot_evaluation_read.gd` | 7 | gas_core effects | ported: `gas_core` effects |
| `adapters/godot/godot_gameplay_event_delivery.gd` | 9 | gas_core entity | ported: `gas_core` world |
| `adapters/godot/godot_net_actor.gd` | 15 | gas_core net | ported: in the session |
| `adapters/godot/godot_net_causal_trace.gd` | 13 | gas_core commands | ported: `gas_godot::net::trace`, the last 256 packets with peer, size, outcome and refusal; read with `recent_net_traffic` |
| `adapters/godot/godot_net_command.gd` | 13 | gas_core commands | ported: in the session |
| `adapters/godot/godot_net_exchange.gd` | 15 | gas_core net | ported: in the session |
| `adapters/godot/godot_net_prediction_settlement.gd` | 15 | gas_core net | ported: in the session |
| `adapters/godot/godot_net_publication.gd` | 15 | gas_core net | ported: in the session |
| `adapters/godot/godot_prediction_reversal.gd` | 15 | gas_core net | ported: in the session |
| `adapters/godot/godot_replication_entity.gd` | 15 | gas_core net | ported: `Session::attach` and `apply`; node binding is `gas_godot::bind_net` |
| `adapters/godot/networking/godot_net_entity_bindings.gd` | 15 | gas_core net | ported: `Session::attach` and `apply`; node binding is `gas_godot::bind_net` |
| `animation/gameplay_animation_ownership.gd` | 18 | gas_godot animation | ported: compiles and lints; no engine run (owner stopped engine probes 2026-12-20) |
| `animation/gameplay_animation_surface.gd` | 18 | gas_godot animation | ported: compiles and lints; no engine run (owner stopped engine probes 2026-12-20) |
| `application/abilities/gameplay_ability_activation_receipt.gd` | 10 | gas_core abilities | ported: `gas_core` world |
| `application/abilities/gameplay_ability_grant_registry.gd` | 8 | gas_core effects | ported: `gas_core` world |
| `application/abilities/gameplay_ingress_ledger.gd` | 13 | gas_core commands | partial: the causing command is kept in the command record; the span ledger is debugger tooling (Task 21) |
| `application/effects/gameplay_capture_ledger.gd` | 7 | gas_core effects | ported: `gas_core` effects |
| `application/effects/gameplay_component_preparation.gd` | 8 | gas_core effects | ported: `EffectHooks`, which is handed the world |
| `application/effects/gameplay_effect_chain_use_case.gd` | 8 | gas_core effects | ported: `gas_core` world |
| `application/effects/gameplay_effect_membership.gd` | 8 | gas_core effects | ported: `gas_core` world |
| `application/effects/gameplay_effect_membership_index.gd` | 8 | gas_core effects | partial: effects stay in application order; the stack to join, immunities and effects waiting for a tag are found through derived position lists (`world/stack_index.rs`, kept by `commit.rs` and `removal.rs`); lookups by handle read a list of handle numbers and the capacity count is a running sum of the modifiers held, under the same writers; the cleanup empties them; Rust: `world/stack_index/tests.rs` (each list against a walk through removal inside a notice, a purge put back, a negative requirement and cleanup; 1 candidate against a walk of 1,003) and `one_tag_that_moves_is_judged_nearest_name_first_and_deferred_ones_as_applied`; Godot: the original's own tests of these lists ran at the pin (2026-12-22, 21/21, `artifacts/retest/gas-perf/original-89d8295.md`); within one tag a row put back is filed last, as in the original (`world/stack_index/tests/order.rs`); differences: lists of positions in place of filed rows, no lookup of an effect by identity, and a requirement that names no tag is not filed or judged again on a tag change, where the original reads those first (its answer cannot move, and one that already asks to leave refuses the application, so no result or notice differs); no comparable original timing, port latency under `effect_index_scaling` |
| `application/effects/gameplay_effect_requirement_dependencies.gd` | 7 | gas_core effects | ported: `gas_core` world; requirement lists are filed by tag (`world/stack_index.rs`) and judged in the original's order |
| `application/effects/gameplay_effect_timing_queries.gd` | 7 | gas_core effects | ported: `gas_core` world |
| `application/events/gameplay_event_dispatcher.gd` | 9 | gas_core entity | ported: `gas_core` world |
| `application/networking/gameplay_replication_use_case.gd` | 15 | gas_core net | ported: in the session |
| `application/ports/gameplay_activation_publication_port.gd` | 10 | gas_core abilities | ported: `gas_core` world |
| `application/ports/gameplay_attribute_read_port.gd` | 7 | gas_core effects | ported: `gas_core` world |
| `application/ports/gameplay_command_execution_port.gd` | 13 | gas_core commands | ported: `gas_core` world |
| `application/ports/gameplay_component_preparation_port.gd` | 8 | gas_core effects | ported: `EffectHooks`, which is handed the world |
| `application/ports/gameplay_cost_pricing_port.gd` | 11 | gas_core cost | ported: `gas_core` world |
| `application/ports/gameplay_effect_chain_port.gd` | 8 | gas_core effects | ported: `gas_core` world |
| `application/ports/gameplay_effect_grant_retirement_port.gd` | 8 | gas_core effects | ported: `gas_core` world |
| `application/ports/gameplay_effect_lifecycle_port.gd` | 7 | gas_core effects | ported: `gas_core` world |
| `application/ports/gameplay_effect_read_environment.gd` | 7 | gas_core effects | ported: `gas_core` world |
| `application/ports/gameplay_effect_state_publication_port.gd` | 7 | gas_core effects | ported: `gas_core` world |
| `application/ports/gameplay_evaluation_read_port.gd` | 7 | gas_core effects | ported: `gas_core` effects |
| `application/ports/gameplay_event_dispatch_port.gd` | 9 | gas_core entity | ported: `gas_core` world |
| `application/ports/gameplay_grant_lifecycle_port.gd` | 10 | gas_core abilities | ported: `gas_core` world |
| `application/ports/gameplay_net_actor_port.gd` | 15 | gas_core net | ported: in the session |
| `application/ports/gameplay_net_command_port.gd` | 13 | gas_core commands | ported: `NetRefusal` and the session |
| `application/ports/gameplay_net_exchange_port.gd` | 15 | gas_core net | ported: in the session |
| `application/ports/gameplay_owned_tag_port.gd` | 16 | gas_godot node | ported: the world owns the tags; nodes reach them with `with_world` |
| `application/ports/gameplay_prediction_reversal_port.gd` | 15 | gas_core net | ported: in the session |
| `application/ports/gameplay_purge_publication_port.gd` | 8 | gas_core effects | ported: `gas_core` world |
| `application/ports/gameplay_replication_entity_port.gd` | 15 | gas_core net | ported: `Session::attach` and `apply` |
| `attributes/attribute_aggregate_math.gd` | 5 | gas_core attributes | ported: `aggregate`, `stack_scaled` |
| `attributes/attribute_base_mutation.gd` | 5 | gas_core attributes | ported: `BaseWrite`; execute data in Task 7 |
| `attributes/attribute_data.gd` | 5 | gas_core attributes | ported: one slot per entity, with the same revisions |
| `attributes/attribute_modifier_contribution.gd` | 5 | gas_core attributes | ported: `Contribution` |
| `attributes/attribute_set.gd` | 5 | gas_core attributes | ported: `AttributeRules`, `SetDefinition`; change and execute hooks in Tasks 7 and 9 |
| `attributes/gameplay_attribute_catalog.gd` | 5 | gas_core attributes | not applicable: scans project classes for the editor; `Library` names the attributes a game declares |
| `attributes/gameplay_attribute_contributions.gd` | 5 | gas_core attributes | ported: ordered by attribute inside `Attributes` |
| `attributes/gameplay_attribute_dependency_plan.gd` | 5 | gas_core attributes | ported |
| `attributes/gameplay_attribute_evaluation.gd` | 5 | gas_core attributes | ported: `evaluate`, `value_up_to_channel`, `validate` |
| `attributes/gameplay_attribute_index.gd` | 5 | gas_core attributes | ported: first declaration wins, ambiguity by name |
| `attributes/gameplay_attribute_lookup.gd` | 5 | gas_core attributes | ported: `AttributeRef`; set names from resources in Task 17 |
| `attributes/gameplay_attribute_ref.gd` | 5 | gas_core attributes | ported: `AttributeRef`; the legacy name fallback in Task 17 |
| `attributes/gameplay_attribute_runtime.gd` | 5 | gas_core attributes | ported: recomposition and writes; hook notifications in Task 9 |
| `attributes/gameplay_attribute_write_fence.gd` | 5 | gas_core attributes | not needed: a rule reads the values and cannot write them |
| `attributes/registered_attribute_set_handle.gd` | 5 | gas_core attributes | ported: `SetHandle` |
| `compatibility/gameplay_compatibility_profile.gd` | 5 | gas_core attributes | ported: `Profile` |
| `components/ability_runtime.gd` | 10 | gas_core abilities | ported: `gas_core` world |
| `components/ability_runtime_grants.gd` | 10 | gas_core abilities | ported: `gas_core` world |
| `components/ability_system_component/ability_system_component.gd` | 16 | gas_godot node | ported: `AbilitySystemComponent`; its methods are those of the world on its entity, not copied; `suppress_cues` in Task 19; `share_attributes` not ported: an entity owns its values |
| `components/ability_system_component/cue_api.gd` | 9 | gas_core entity | ported: `gas_core` cues; presentation in Task 19 |
| `components/ability_system_component/effect_api.gd` | 9 | gas_core entity | ported: `gas_core` world |
| `components/ability_system_component/entity_contract.gd` | 9 | gas_core entity | ported: `gas_core` world |
| `components/ability_system_component/state_api.gd` | 9 | gas_core entity | ported: `gas_core` world |
| `components/gameplay_tag_runtime.gd` | 4 | gas_core tags | ported: `TagCounts`; receipts with their signals in Task 9 |
| `composition/gameplay_entity_composition.gd` | 9 | gas_core entity | ported: `gas_core` world |
| `cooldowns/ability_cooldown_state.gd` | 11 | gas_core cost | ported: `gas_core` world |
| `cues/gameplay_cue_animation.gd` | 19 | gas_godot cues | ported: `fire_cue`; compiles and lints; no engine run |
| `cues/gameplay_cue_binding.gd` | 14 | gas_core cues | ported: `CueBinding` of `gas_core` effects |
| `cues/gameplay_cue_catalog.gd` | 14 | gas_core cues | ported: `gas_core` cues; loading the registry is the adapter's (Task 19) |
| `cues/gameplay_cue_entry.gd` | 19 | gas_godot cues | not applicable: tags are bound in code (`bind_cue`), no registry or entry resources |
| `cues/gameplay_cue_flags.gd` | 14 | gas_core cues | ported: `gas_core` cues |
| `cues/gameplay_cue_generator.gd` | 17 | gas_godot resources | not applicable: cues are declared in code (`CueBinding`), nothing is generated from files |
| `cues/gameplay_cue_handle.gd` | 14 | gas_core cues | ported: `CueHandle` |
| `cues/gameplay_cue_handler.gd` | 14 | gas_core cues | ported: `gas_godot::CueHandler` |
| `cues/gameplay_cue_notify.gd` | 19 | gas_godot cues | ported: `gas_godot::cues`; run since in Godot by the sample game (2026-12-21) |
| `cues/gameplay_cue_params.gd` | 4 | gas_core signals | ported: data; `Session::send_cue` and `cue_params` |
| `cues/gameplay_cue_playback.gd` | 14 | gas_core cues | ported: `gas_core` cues |
| `cues/gameplay_cue_playback_registry.gd` | 14 | gas_core cues | ported: `gas_core` cues |
| `cues/gameplay_cue_pool_bucket.gd` | 19 | gas_godot cues | not applicable: tags are bound in code (`bind_cue`), no registry or entry resources |
| `cues/gameplay_cue_registry.gd` | 19 | gas_godot cues | not applicable: tags are bound in code (`bind_cue`), no registry or entry resources |
| `cues/gameplay_cue_wire.gd` | 14 | gas_core cues | ported: `CueWire` |
| `cues/notifies/gameplay_cue_effect_set.gd` | 19 | gas_godot cues | ported: `gas_godot::cues`; run since in Godot by the sample game (2026-12-21) |
| `cues/notifies/gameplay_cue_notify_burst.gd` | 19 | gas_godot cues | ported: merged into `CueNotify` (Rust has no class inheritance); run since in Godot through `CueNotify` |
| `cues/notifies/gameplay_cue_notify_looping.gd` | 19 | gas_godot cues | ported: merged into `CueNotify` (Rust has no class inheritance); run since in Godot through `CueNotify` |
| `cues/notifies/gameplay_cue_notify_template.gd` | 19 | gas_godot cues | ported: merged into `CueNotify` (Rust has no class inheritance); run since in Godot through `CueNotify` |
| `cues/notifies/gameplay_cue_placement.gd` | 19 | gas_godot cues | ported: `gas_godot::cues`; compiles and lints; no engine run (owner stopped engine probes 2026-12-20) |
| `debug/gas_attribute_history.gd` | 21 | gas_godot editor and debug | ported: `gas_core::observe::AttributeHistory`, a listener; the time of a change is not kept |
| `debug/gas_debug_channel.gd` | 21 | gas_godot editor and debug | not applicable: carries readings to a GDScript editor panel; the Frameworks editor reads them in the next phase |
| `debug/gas_debug_commands.gd` | 21 | gas_godot editor and debug | ported: `gas_godot::run_debug_command` |
| `debug/gas_debug_message.gd` | 21 | gas_godot editor and debug | not applicable: the wire of that channel |
| `debug/gas_debug_options.gd` | 21 | gas_godot editor and debug | ported: `gas_core::world::Debug` (costs, cooldowns) and the debug-build gate in `gas_godot::debug`; cue and grant suppression stay per entity |
| `debug/gas_debug_overlay.gd` | 21 | gas_godot editor and debug | ported: `GasOverlay` label, one page of one entity, with a `run_command` method; a console line answered since in Godot by the sample game (2026-12-20) |
| `debug/gas_debug_page.gd` | 21 | gas_godot editor and debug | ported: `debug::pages::Page` and `Row` |
| `debug/gas_debug_page_abilities.gd` | 21 | gas_godot editor and debug | ported: `pages::abilities`; the last activation result is not kept by the core |
| `debug/gas_debug_page_attributes.gd` | 21 | gas_godot editor and debug | ported: `pages::attributes` |
| `debug/gas_debug_page_effects.gd` | 21 | gas_godot editor and debug | ported: `pages::effects` |
| `debug/gas_debug_page_tags.gd` | 21 | gas_godot editor and debug | ported: `pages::tags` |
| `debug/gas_debug_table.gd` | 21 | gas_godot editor and debug | not applicable: draws the table in the original panel; rows are text |
| `debug/gas_runtime_snapshot.gd` | 21 | gas_godot editor and debug | ported: `gas_core::observe::Observed`, taken by `World::observe` |
| `domain/abilities/ability_grant_validation_result.gd` | 8 | gas_core effects | ported: `gas_core` world |
| `domain/abilities/gameplay_ability_activation_verdict.gd` | 10 | gas_core abilities | ported: `gas_core` world |
| `domain/abilities/gameplay_ability_grant_reading.gd` | 8 | gas_core effects | ported: `gas_core` world |
| `domain/abilities/gameplay_ability_grant_state.gd` | 8 | gas_core effects | ported: `gas_core` world |
| `domain/abilities/gameplay_ability_handle.gd` | 10 | gas_core abilities | ported: `gas_core` world |
| `domain/abilities/gameplay_commit_rules.gd` | 11 | gas_core cost | ported: `gas_core` world |
| `domain/abilities/gameplay_cost_math.gd` | 11 | gas_core cost | ported: `gas_core` world |
| `domain/abilities/gameplay_grant_policy.gd` | 10 | gas_core abilities | ported: `gas_core` world |
| `domain/abilities/gameplay_prepared_grant_state.gd` | 10 | gas_core abilities | ported: `gas_core` world |
| `domain/animation/gameplay_animation_claim.gd` | 18 | gas_godot animation | ported: compiles and lints; no engine run (owner stopped engine probes 2026-12-20) |
| `domain/attributes/attribute_aggregate_validation_result.gd` | 5 | gas_core attributes | ported: `validate` returns the attribute and why |
| `domain/attributes/attribute_capture_result.gd` | 5 | gas_core attributes | ported: `CaptureError` |
| `domain/attributes/attribute_evaluation_result.gd` | 5 | gas_core attributes | ported: `AttributeError`, `Evaluation`; effect statuses in Task 7 |
| `domain/attributes/attribute_mutation_result.gd` | 5 | gas_core attributes | ported: `Mutation` |
| `domain/attributes/gameplay_cost_reference_reading.gd` | 5 | gas_core attributes | ported: `Reading` |
| `domain/effects/gameplay_active_effect_reading.gd` | 7 | gas_core effects | ported: `gas_core` world |
| `domain/effects/gameplay_component_context_state.gd` | 8 | gas_core effects | ported: `EffectHooks`, which is handed the world |
| `domain/effects/gameplay_effect_clock_rules.gd` | 7 | gas_core effects | ported: `gas_core` world |
| `domain/effects/gameplay_effect_handle.gd` | 7 | gas_core effects | ported: `EffectHandle` carries its entity; no registry |
| `domain/effects/gameplay_effect_indexed_row.gd` | 7 | gas_core effects | partial: effects stay in application order; the stack to join, immunities and effects waiting for a tag are found through derived position lists (`world/stack_index.rs`, kept by `commit.rs` and `removal.rs`); lookups by handle read a list of handle numbers and the capacity count is a running sum of the modifiers held, under the same writers; the cleanup empties them; Rust: `world/stack_index/tests.rs` (each list against a walk through removal inside a notice, a purge put back, a negative requirement and cleanup; 1 candidate against a walk of 1,003) and `one_tag_that_moves_is_judged_nearest_name_first_and_deferred_ones_as_applied`; Godot: the original's own tests of these lists ran at the pin (2026-12-22, 21/21, `artifacts/retest/gas-perf/original-89d8295.md`); within one tag a row put back is filed last, as in the original (`world/stack_index/tests/order.rs`); differences: lists of positions in place of filed rows, no lookup of an effect by identity, and a requirement that names no tag is not filed or judged again on a tag change, where the original reads those first (its answer cannot move, and one that already asks to leave refuses the application, so no result or notice differs); no comparable original timing, port latency under `effect_index_scaling` |
| `domain/effects/gameplay_effect_removal_reason.gd` | 7 | gas_core effects | ported: `gas_core` world |
| `domain/effects/gameplay_effect_timing_state.gd` | 7 | gas_core effects | ported: `gas_core` world |
| `domain/effects/gameplay_effect_write_policy.gd` | 7 | gas_core effects | ported: `gas_core` effects |
| `domain/identity/gameplay_entity_identity_sequence.gd` | 4 | gas_core identity | ported: `Sequence`, `Handles`, `EntitySlots` |
| `domain/magnitudes/gameplay_magnitude_result.gd` | 6 | gas_core magnitudes | ported: `MagnitudeError` |
| `domain/networking/gameplay_net_grant_reading.gd` | 15 | gas_core net | ported |
| `domain/networking/gameplay_net_registration_ledger.gd` | 15 | gas_core net | ported |
| `domain/networking/gameplay_network_rules.gd` | 15 | gas_core net | ported |
| `domain/networking/gameplay_prediction_rejection.gd` | 15 | gas_core net | ported |
| `domain/networking/gameplay_remote_input_grant.gd` | 15 | gas_core net | ported |
| `domain/tags/gameplay_tag_family.gd` | 14 | gas_core cues | ported: `TagTable::family` |
| `domain/tags/gameplay_tag_grammar.gd` | 4 | gas_core tags | ported |
| `domain/tags/gameplay_tag_logic.gd` | 4 | gas_core tags | ported: inside query evaluation |
| `domain/tags/gameplay_tag_state.gd` | 4 | gas_core tags | ported: `TagCounts`; a full container refuses |
| `editor/attributes/gameplay_attribute_editor_property.gd` | 21 | gas_godot editor and debug | not applicable: Godot editor plugin in GDScript; editing is done in the Frameworks editor (next phase) |
| `editor/attributes/gameplay_attribute_inspector_plugin.gd` | 21 | gas_godot editor and debug | not applicable: Godot editor plugin in GDScript; editing is done in the Frameworks editor (next phase) |
| `editor/authoring/authored_path.gd` | 17 | gas_godot resources | not applicable: no authored files; definitions are Rust values registered by name |
| `editor/authoring/gameplay_effect_asset.gd` | 17 | gas_godot resources | not applicable: no authored files; the effect is an `EffectDefinition` registered in `Library` |
| `editor/debugger/gas_runtime_debugger_log.gd` | 21 | gas_godot editor and debug | not applicable: Godot editor plugin in GDScript; editing is done in the Frameworks editor (next phase) |
| `editor/debugger/gas_runtime_debugger_panel.gd` | 21 | gas_godot editor and debug | not applicable: Godot editor plugin in GDScript; editing is done in the Frameworks editor (next phase) |
| `editor/debugger/gas_runtime_debugger_plugin.gd` | 21 | gas_godot editor and debug | not applicable: Godot editor plugin in GDScript; editing is done in the Frameworks editor (next phase) |
| `editor/debugger/gas_trace_event.gd` | 21 | gas_godot editor and debug | not applicable: Godot editor plugin in GDScript; editing is done in the Frameworks editor (next phase) |
| `editor/effects/effect_component_menu.gd` | 21 | gas_godot editor and debug | not applicable: Godot editor plugin in GDScript; editing is done in the Frameworks editor (next phase) |
| `editor/effects/effect_modifier_row.gd` | 21 | gas_godot editor and debug | not applicable: Godot editor plugin in GDScript; editing is done in the Frameworks editor (next phase) |
| `editor/effects/gameplay_effect_document.gd` | 21 | gas_godot editor and debug | not applicable: Godot editor plugin in GDScript; editing is done in the Frameworks editor (next phase) |
| `editor/effects/gameplay_effect_editor.gd` | 21 | gas_godot editor and debug | not applicable: Godot editor plugin in GDScript; editing is done in the Frameworks editor (next phase) |
| `editor/effects/gameplay_effect_panel_host.gd` | 21 | gas_godot editor and debug | not applicable: Godot editor plugin in GDScript; editing is done in the Frameworks editor (next phase) |
| `editor/gameplay_asset_validation_result.gd` | 17 | gas_godot resources | ported: `Finding`, `Severity`, `Code`, `Place` in `library/validate.rs` |
| `editor/gameplay_asset_validator.gd` | 17 | gas_godot resources | ported: `Library::validate`; what types already forbid is not checked (see the findings list in `library/validate.rs`) |
| `editor/gas_editor_popup.gd` | 21 | gas_godot editor and debug | not applicable: Godot editor plugin in GDScript; editing is done in the Frameworks editor (next phase) |
| `editor/gas_resource_inspector_plugin.gd` | 21 | gas_godot editor and debug | not applicable: Godot editor plugin in GDScript; editing is done in the Frameworks editor (next phase) |
| `editor/tags/gameplay_tag_query_editor_property.gd` | 21 | gas_godot editor and debug | not applicable: Godot editor plugin in GDScript; editing is done in the Frameworks editor (next phase) |
| `editor/tags/gameplay_tag_query_edits.gd` | 21 | gas_godot editor and debug | not applicable: Godot editor plugin in GDScript; editing is done in the Frameworks editor (next phase) |
| `editor/tags/gameplay_tag_query_inspector_plugin.gd` | 21 | gas_godot editor and debug | not applicable: Godot editor plugin in GDScript; editing is done in the Frameworks editor (next phase) |
| `editor/theme/editor_theme.gd` | 21 | gas_godot editor and debug | not applicable: Godot editor plugin in GDScript; editing is done in the Frameworks editor (next phase) |
| `effects/active_gameplay_effect.gd` | 7 | gas_core effects | ported: `gas_core` effects |
| `effects/components/gameplay_effect_additional_effects_component.gd` | 8 | gas_core effects | ported: `Component` |
| `effects/components/gameplay_effect_application_requirement.gd` | 8 | gas_core effects | ported: `EffectHooks::can_apply` |
| `effects/components/gameplay_effect_asset_tags_component.gd` | 8 | gas_core effects | ported: `Component` |
| `effects/components/gameplay_effect_block_ability_tags_component.gd` | 8 | gas_core effects | partial: the data is ported; abilities answer in Task 10 |
| `effects/components/gameplay_effect_cancel_ability_tags_component.gd` | 8 | gas_core effects | partial: the data is ported; abilities answer in Task 10 |
| `effects/components/gameplay_effect_chance_to_apply_component.gd` | 8 | gas_core effects | ported: `Component` |
| `effects/components/gameplay_effect_component.gd` | 8 | gas_core effects | ported: `Component` |
| `effects/components/gameplay_effect_component_apply_request.gd` | 8 | gas_core effects | ported: `EffectHooks`, which is handed the world |
| `effects/components/gameplay_effect_component_context.gd` | 8 | gas_core effects | ported: `EffectHooks`, which is handed the world |
| `effects/components/gameplay_effect_component_decision.gd` | 8 | gas_core effects | ported: `EffectHooks`, which is handed the world |
| `effects/components/gameplay_effect_component_preparation_result.gd` | 8 | gas_core effects | ported: `EffectHooks`, which is handed the world |
| `effects/components/gameplay_effect_component_removal_context.gd` | 8 | gas_core effects | ported: `EffectHooks`, which is handed the world |
| `effects/components/gameplay_effect_component_runtime_context.gd` | 8 | gas_core effects | ported: `EffectHooks`, which is handed the world |
| `effects/components/gameplay_effect_component_state.gd` | 8 | gas_core effects | ported: `EffectHooks`, which is handed the world |
| `effects/components/gameplay_effect_component_validation_result.gd` | 8 | gas_core effects | ported: `EffectHooks`, which is handed the world |
| `effects/components/gameplay_effect_custom_can_apply_component.gd` | 8 | gas_core effects | ported: `EffectHooks::can_apply` |
| `effects/components/gameplay_effect_grant_abilities_component.gd` | 8 | gas_core effects | ported: `gas_core` world |
| `effects/components/gameplay_effect_grant_abilities_state.gd` | 8 | gas_core effects | ported: `gas_core` world |
| `effects/components/gameplay_effect_immunity_component.gd` | 8 | gas_core effects | ported: `Component` |
| `effects/components/gameplay_effect_remove_other_effects_component.gd` | 8 | gas_core effects | ported: `Component` |
| `effects/components/gameplay_effect_target_tag_requirements_component.gd` | 8 | gas_core effects | ported: `Component` |
| `effects/components/gameplay_effect_target_tags_component.gd` | 8 | gas_core effects | ported: `Component` |
| `effects/components/gameplay_effect_ui_data_component.gd` | 8 | gas_core effects | not applicable: presentation data; a game keeps it beside its own effect declarations |
| `effects/executions/gameplay_execution_context.gd` | 7 | gas_core effects | ported: `gas_core` effects |
| `effects/executions/gameplay_execution_scoped_modifier.gd` | 7 | gas_core effects | ported: `gas_core` effects |
| `effects/gameplay_attribute_capture_definition.gd` | 4 | gas_core effects (shared data) | ported: `CaptureDefinition` |
| `effects/gameplay_captured_attribute.gd` | 7 | gas_core effects | ported: `gas_core` effects |
| `effects/gameplay_effect.gd` | 7 | gas_core effects | ported: `gas_core` effects |
| `effects/gameplay_effect_ability_grant.gd` | 8 | gas_core effects | ported: `gas_core` world |
| `effects/gameplay_effect_active_index.gd` | 8 | gas_core effects | partial: effects stay in application order; the stack to join, immunities and effects waiting for a tag are found through derived position lists (`world/stack_index.rs`, kept by `commit.rs` and `removal.rs`); lookups by handle read a list of handle numbers and the capacity count is a running sum of the modifiers held, under the same writers; the cleanup empties them; Rust: `world/stack_index/tests.rs` (each list against a walk through removal inside a notice, a purge put back, a negative requirement and cleanup; 1 candidate against a walk of 1,003) and `one_tag_that_moves_is_judged_nearest_name_first_and_deferred_ones_as_applied`; Godot: the original's own tests of these lists ran at the pin (2026-12-22, 21/21, `artifacts/retest/gas-perf/original-89d8295.md`); within one tag a row put back is filed last, as in the original (`world/stack_index/tests/order.rs`); differences: lists of positions in place of filed rows, no lookup of an effect by identity, and a requirement that names no tag is not filed or judged again on a tag change, where the original reads those first (its answer cannot move, and one that already asks to leave refuses the application, so no result or notice differs); no comparable original timing, port latency under `effect_index_scaling` |
| `effects/gameplay_effect_application_result.gd` | 7 | gas_core effects | ported: `gas_core` effects |
| `effects/gameplay_effect_component_runtime.gd` | 7 | gas_core effects | ported: `gas_core` world |
| `effects/gameplay_effect_conditional_effect.gd` | 8 | gas_core effects | ported: `gas_core` world |
| `effects/gameplay_effect_evaluation_result.gd` | 7 | gas_core effects | ported: `gas_core` effects |
| `effects/gameplay_effect_evaluation_stages.gd` | 7 | gas_core effects | ported: `gas_core` effects |
| `effects/gameplay_effect_evaluator.gd` | 7 | gas_core effects | ported: `gas_core` effects |
| `effects/gameplay_effect_execute_data.gd` | 7 | gas_core effects | ported: `gas_core` effects |
| `effects/gameplay_effect_modifier.gd` | 7 | gas_core effects | ported: `gas_core` effects |
| `effects/gameplay_effect_mutation_result.gd` | 7 | gas_core effects | ported: `gas_core` effects |
| `effects/gameplay_effect_purge_transaction.gd` | 8 | gas_core effects | ported: `gas_core` world |
| `effects/gameplay_effect_query.gd` | 8 | gas_core effects | ported: `gas_core` world |
| `effects/gameplay_effect_runtime/application.gd` | 7 | gas_core effects | ported: `gas_core` world |
| `effects/gameplay_effect_runtime/execution.gd` | 7 | gas_core effects | ported: `gas_core` effects |
| `effects/gameplay_effect_runtime/gameplay_effect_runtime.gd` | 7 | gas_core effects | ported: `gas_core` world |
| `effects/gameplay_effect_runtime/runtime_state.gd` | 7 | gas_core effects | ported: `gas_core` world |
| `effects/gameplay_effect_spec.gd` | 7 | gas_core effects | ported: `gas_core` effects |
| `effects/gameplay_effect_spec_state.gd` | 7 | gas_core effects | ported: `gas_core` effects |
| `effects/gameplay_effect_stacking_runtime.gd` | 8 | gas_core effects | ported: `gas_core` world; the stack to join, the immunities and the effects that wait for a tag are found through derived position lists of the entity (`world/stack_index.rs`), kept by the only writers of the effect list |
| `effects/gameplay_execution_calculation.gd` | 7 | gas_core effects | ported: `gas_core` effects |
| `effects/gameplay_execution_output.gd` | 7 | gas_core effects | ported: `gas_core` effects |
| `effects/gameplay_execution_pipeline.gd` | 7 | gas_core effects | ported: `gas_core` effects |
| `effects/gameplay_live_magnitude_binding.gd` | 7 | gas_core effects | ported: `gas_core` world |
| `events/gameplay_event_data.gd` | 4 | gas_core signals | ported: data; context (7) and target data (14) to come |
| `events/gameplay_event_wire.gd` | 9 | gas_core entity | ported: `EventWire` |
| `gameplay_tag/gameplay_tag_editor_property.gd` | 21 | gas_godot editor | not applicable: Godot editor plugin in GDScript; editing is done in the Frameworks editor (next phase) |
| `gameplay_tag/gameplay_tag_generator.gd` | 17 | gas_godot resources | not applicable: tags are declared in code with `TagDeclarations`, not generated from files |
| `gameplay_tag/gameplay_tag_inspector_plugin.gd` | 21 | gas_godot editor | not applicable: Godot editor plugin in GDScript; editing is done in the Frameworks editor (next phase) |
| `gameplay_tag/gameplay_tag_owner.gd` | 4 | gas_core tags | ported: the tags of an entity are `World::tags`; the node is found with `find_for_node` |
| `gameplay_tag/gameplay_tag_query.gd` | 4 | gas_core tags | ported: an owned tree cannot be cyclic; resources check it in Task 17 |
| `gameplay_tag/gameplay_tag_query_expression.gd` | 4 | gas_core tags | ported |
| `gameplay_tag/gameplay_tag_query_validation_result.gd` | 4 | gas_core tags | ported: `validate` names the malformed tag |
| `gameplay_tag/gameplay_tag_redirects.gd` | 4 | gas_core tags | ported: `Resolution`; the one-time warning in Task 16 |
| `gameplay_tag/gameplay_tag_registry.gd` | 4 | gas_core tags | ported: `TagDeclarations`; the project file in Task 17 |
| `gameplay_tag/gameplay_tag_restrictions.gd` | 4 | gas_core tags | ported |
| `gameplay_tag/gameplay_tag_tree.gd` | 4 | gas_core tags | not applicable: editor tree; `TagTable::family` gives the hierarchy |
| `gas_engine_plugin.gd` | - | none (GDScript plugin lifecycle) | excluded |
| `integrations/dialogic/dialogic_gas_bridge.gd` | - | none (owner exclusion) | excluded |
| `integrations/dialogic/dialogic_gas_command.gd` | - | none (owner exclusion) | excluded |
| `integrations/dialogic/dialogic_gas_command_parser.gd` | - | none (owner exclusion) | excluded |
| `integrations/gameplay_integration_availability.gd` | - | none (owner exclusion) | excluded |
| `integrations/gloot/gloot_gas_bridge.gd` | - | none (owner exclusion) | excluded |
| `integrations/gloot/gloot_gas_equipment_catalog.gd` | - | none (owner exclusion) | excluded |
| `integrations/gloot/gloot_gas_equipment_grant.gd` | - | none (owner exclusion) | excluded |
| `integrations/gloot/gloot_gas_equipment_receipt.gd` | - | none (owner exclusion) | excluded |
| `integrations/quest_system/quest_gas_binding.gd` | - | none (owner exclusion) | excluded |
| `integrations/quest_system/quest_system_gas_bridge.gd` | - | none (owner exclusion) | excluded |
| `magnitudes/gameplay_attribute_based_magnitude.gd` | 6 | gas_core magnitudes | ported: `AttributeBased` |
| `magnitudes/gameplay_custom_magnitude.gd` | 6 | gas_core magnitudes | ported: `Custom`; external dependencies as invalidation in Task 7 |
| `magnitudes/gameplay_magnitude.gd` | 6 | gas_core magnitudes | ported: `Magnitude`; definitions are immutable, so nothing to freeze |
| `magnitudes/gameplay_magnitude_calculation.gd` | 6 | gas_core magnitudes | ported: `MagnitudeCalculation` |
| `magnitudes/gameplay_magnitude_context.gd` | 6 | gas_core magnitudes | ported: `MagnitudeContext` |
| `magnitudes/gameplay_scalable_float.gd` | 6 | gas_core magnitudes | ported: `Scalable` |
| `magnitudes/gameplay_scalable_magnitude.gd` | 6 | gas_core magnitudes | ported: `Magnitude::Scalable` |
| `magnitudes/gameplay_set_by_caller_magnitude.gd` | 6 | gas_core magnitudes | ported: `SetByCaller` |
| `magnitudes/gameplay_shaped_magnitude.gd` | 6 | gas_core magnitudes | ported: `Shape` |
| `managers/gameplay_cue_manager.gd` | 19 | gas_godot cues | ported: `gas_godot::cues`; binding and playback run since in Godot by the sample game (2026-12-20) |
| `managers/gameplay_cue_pool.gd` | 19 | gas_godot cues | ported: `gas_godot::cues`; a played cue seen back in the pool in Godot (2026-12-20) |
| `networking/gameplay_cue_translator.gd` | 15 | gas_core net | ported |
| `networking/gameplay_event_translator.gd` | 15 | gas_core net | ported |
| `networking/gameplay_net_ability_policy.gd` | 15 | gas_core net | ported |
| `networking/gameplay_net_activation_id.gd` | 15 | gas_core net | ported |
| `networking/gameplay_net_activation_runtime.gd` | 15 | gas_core net | ported |
| `networking/gameplay_net_aim.gd` | 15 | gas_core net | ported |
| `networking/gameplay_net_authority.gd` | 15 | gas_core net | ported |
| `networking/gameplay_net_batch.gd` | 15 | gas_core net | ported |
| `networking/gameplay_net_batch_runtime.gd` | 15 | gas_core net | ported |
| `networking/gameplay_net_codec.gd` | 15 | gas_core net | ported |
| `networking/gameplay_net_definition_id.gd` | 15 | gas_core net | ported |
| `networking/gameplay_net_effect_state.gd` | 15 | gas_core net | ported |
| `networking/gameplay_net_entity_id.gd` | 15 | gas_core net | ported |
| `networking/gameplay_net_message.gd` | 15 | gas_core net | ported |
| `networking/gameplay_net_naming.gd` | 15 | gas_core net | ported |
| `networking/gameplay_net_pending_intents.gd` | 15 | gas_core net | ported |
| `networking/gameplay_net_registry.gd` | 15 | gas_core net | ported |
| `networking/gameplay_net_replication.gd` | 15 | gas_core net | ported |
| `networking/gameplay_net_request_runtime.gd` | 15 | gas_core net | ported |
| `networking/gameplay_net_state.gd` | 15 | gas_core net | ported |
| `networking/gameplay_net_state_runtime.gd` | 15 | gas_core net | ported |
| `networking/gameplay_network_receive_api.gd` | 15 | gas_core net | ported |
| `networking/gameplay_network_runtime.gd` | 15 | gas_core net | ported |
| `networking/gameplay_prediction_journal.gd` | 15 | gas_core net | ported |
| `networking/gameplay_prediction_key.gd` | 15 | gas_core net | ported |
| `networking/gameplay_prediction_operation.gd` | 15 | gas_core net | ported |
| `networking/gameplay_target_data_translator.gd` | 15 | gas_core net | ported |
| `networking/transport/gameplay_net_session_envelope.gd` | 20 | gas_core net | ported: `Envelope` (clock and nonces come from the caller); 4 tests |
| `networking/transport/gameplay_net_transport.gd` | 20 | gas_godot net | ported: the core `Transport` trait |
| `networking/transport/gameplay_net_transport_multiplayer.gd` | 20 | gas_godot net | ported: `Carrier` over `SceneMultiplayer`, `net::open` and `pump`; run since in Godot, two processes over ENet (2026-12-20) |
| `networking/wire/gameplay_net_aim_serializer.gd` | 15 | gas_core net | ported |
| `networking/wire/gameplay_net_bit_reader.gd` | 15 | gas_core net | ported |
| `networking/wire/gameplay_net_bit_writer.gd` | 15 | gas_core net | ported |
| `networking/wire/gameplay_net_cue_serializer.gd` | 15 | gas_core net | ported |
| `networking/wire/gameplay_net_event_serializer.gd` | 15 | gas_core net | ported |
| `networking/wire/gameplay_net_names.gd` | 15 | gas_core net | ported |
| `networking/wire/gameplay_net_payload_serializer.gd` | 15 | gas_core net | ported |
| `networking/wire/gameplay_net_quantize.gd` | 15 | gas_core net | ported |
| `networking/wire/gameplay_net_state_serializer.gd` | 15 | gas_core net | ported |
| `reference/confirmed_blast.gd` | 22 | examples/action_sample | not ported: a reference script of the original; core tests hold the behaviour (timed effects, cues, targeting, confirmation) |
| `reference/costly_strike.gd` | 22 | examples/action_sample | ported: the Strike ability and its Damage effect of the sample |
| `reference/cued_dash.gd` | 22 | examples/action_sample | not ported: a reference script of the original; core tests hold the behaviour (timed effects, cues, targeting, confirmation) |
| `reference/instant_damage.gd` | 22 | examples/action_sample | ported: the Strike ability and its Damage effect of the sample |
| `reference/sweeping_volley.gd` | 22 | examples/action_sample | not ported: a reference script of the original; core tests hold the behaviour (timed effects, cues, targeting, confirmation) |
| `reference/timed_buff.gd` | 22 | examples/action_sample | not ported: a reference script of the original; core tests hold the behaviour (timed effects, cues, targeting, confirmation) |
| `target_data/gameplay_ability_target_data.gd` | 14 | gas_core target | ported: `gas_core` signals |
| `target_data/gameplay_effect_context.gd` | 7 | gas_core effects | ported: `gas_core` effects |
| `target_data/gameplay_effect_context_payload.gd` | 7 | gas_core effects | ported: `gas_core` effects |
| `target_data/gameplay_hit_context_payload.gd` | 14 | gas_core target | ported: `EffectSpec::aimed` carries the hits |
| `target_data/gameplay_target_hit.gd` | 14 | gas_core target | ported: `gas_core` signals |
| `targeting/ability_system_locator.gd` | 16 | gas_godot node | ported: `find_for_node` |
| `targeting/gameplay_overlap_request_2d.gd` | 18 | gas_godot targeting | ported: compiles and lints; no engine run (owner stopped engine probes 2026-12-20) |
| `targeting/gameplay_overlap_request_3d.gd` | 18 | gas_godot targeting | ported: compiles and lints; no engine run (owner stopped engine probes 2026-12-20) |
| `targeting/gameplay_raycast_request_2d.gd` | 18 | gas_godot targeting | ported: compiles and lints; no engine run (owner stopped engine probes 2026-12-20) |
| `targeting/gameplay_raycast_request_3d.gd` | 18 | gas_godot targeting | ported: compiles and lints; no engine run (owner stopped engine probes 2026-12-20) |
| `targeting/gameplay_target_application_result.gd` | 14 | gas_core target | ported: `gas_core` targeting |
| `targeting/gameplay_target_filter.gd` | 14 | gas_core target | ported: `gas_core` targeting |
| `targeting/gameplay_target_provider.gd` | 14 | gas_core target | ported: confirmation in `gas_core`; aiming is Task 18 |
| `targeting/gameplay_target_reticle_2d.gd` | 18 | gas_godot targeting | ported: compiles and lints; redraw run since in Godot by the sample game, not aimed by a request |
| `targeting/gameplay_target_reticle_3d.gd` | 18 | gas_godot targeting | ported: compiles and lints; redraw run since in Godot by the sample game, not aimed by a request |
| `targeting/gameplay_targeting_service.gd` | 18 | gas_godot targeting | ported: compiles and lints; no engine run (owner stopped engine probes 2026-12-20) |
| `targeting/presets/gameplay_targeting_preset.gd` | 18 | gas_godot targeting | ported: compiles and lints; no engine run (owner stopped engine probes 2026-12-20) |
| `targeting/presets/gameplay_targeting_task.gd` | 18 | gas_godot targeting | ported: compiles and lints; no engine run (owner stopped engine probes 2026-12-20) |
| `targeting/presets/tasks/targeting_filter_by_class.gd` | 18 | gas_godot targeting | ported: compiles and lints; no engine run (owner stopped engine probes 2026-12-20) |
| `targeting/presets/tasks/targeting_filter_by_tag_query.gd` | 18 | gas_godot targeting | ported: compiles and lints; no engine run (owner stopped engine probes 2026-12-20) |
| `targeting/presets/tasks/targeting_select_aoe.gd` | 18 | gas_godot targeting | ported: compiles and lints; no engine run (owner stopped engine probes 2026-12-20) |
| `targeting/presets/tasks/targeting_select_source.gd` | 18 | gas_godot targeting | ported: compiles and lints; no engine run (owner stopped engine probes 2026-12-20) |
| `targeting/presets/tasks/targeting_select_trace.gd` | 18 | gas_godot targeting | ported: compiles and lints; no engine run (owner stopped engine probes 2026-12-20) |
| `targeting/presets/tasks/targeting_sort_by_distance.gd` | 18 | gas_godot targeting | ported: compiles and lints; no engine run (owner stopped engine probes 2026-12-20) |
| `targeting/providers/gameplay_ground_trace_provider_3d.gd` | 18 | gas_godot targeting | ported: compiles and lints; no engine run (owner stopped engine probes 2026-12-20) |
| `targeting/providers/gameplay_location_provider_3d.gd` | 18 | gas_godot targeting | ported: compiles and lints; no engine run (owner stopped engine probes 2026-12-20) |
| `targeting/providers/gameplay_overlap_target_provider_2d.gd` | 18 | gas_godot targeting | ported: compiles and lints; no engine run (owner stopped engine probes 2026-12-20) |
| `targeting/providers/gameplay_overlap_target_provider_3d.gd` | 18 | gas_godot targeting | ported: compiles and lints; no engine run (owner stopped engine probes 2026-12-20) |
| `targeting/providers/gameplay_placement_provider_3d.gd` | 18 | gas_godot targeting | ported: compiles and lints; no engine run (owner stopped engine probes 2026-12-20) |
| `targeting/providers/gameplay_radius_provider_2d.gd` | 18 | gas_godot targeting | ported: compiles and lints; no engine run (owner stopped engine probes 2026-12-20) |
| `targeting/providers/gameplay_radius_provider_3d.gd` | 18 | gas_godot targeting | ported: compiles and lints; no engine run (owner stopped engine probes 2026-12-20) |
| `targeting/providers/gameplay_raycast_target_provider_2d.gd` | 18 | gas_godot targeting | ported: compiles and lints; no engine run (owner stopped engine probes 2026-12-20) |
| `targeting/providers/gameplay_raycast_target_provider_3d.gd` | 18 | gas_godot targeting | ported: compiles and lints; no engine run (owner stopped engine probes 2026-12-20) |
| `utilities/gas_theme_names.gd` | 21 | gas_godot editor and debug | not applicable: Godot editor plugin in GDScript; editing is done in the Frameworks editor (next phase) |
| `utilities/gdscript_class_scan.gd` | 21 | gas_godot editor and debug | not applicable: Godot editor plugin in GDScript; editing is done in the Frameworks editor (next phase) |
| `utilities/gdscript_source.gd` | 21 | gas_godot editor and debug | not applicable: Godot editor plugin in GDScript; editing is done in the Frameworks editor (next phase) |
| `utilities/project_settings.gd` | 21 | gas_godot editor and debug | not applicable: Godot editor plugin in GDScript; editing is done in the Frameworks editor (next phase) |
| `utilities/source_migration.gd` | 21 | gas_godot editor and debug | not applicable: Godot editor plugin in GDScript; editing is done in the Frameworks editor (next phase) |

## Public methods of the component

| Method | Source file | Task | State |
|---|---|---|---|
| `give_ability` | `ability_system_component.gd` | 10 | ported |
| `give_ability_with_options` | `ability_system_component.gd` | 10 | ported |
| `give_ability_script` | `ability_system_component.gd` | 10 | ported: `scene_ability` makes the definition of a scene; the grant is by definition |
| `get_ability_spec` | `ability_system_component.gd` | 10 | ported |
| `remove_ability_handle` | `ability_system_component.gd` | 10 | ported |
| `try_activate_ability_handle` | `ability_system_component.gd` | 10 | ported |
| `can_activate_ability_handle` | `ability_system_component.gd` | 10 | ported |
| `bind_ability_handle_to_input` | `ability_system_component.gd` | 10 | ported |
| `remove_ability` | `ability_system_component.gd` | 10 | ported |
| `can_activate_ability` | `ability_system_component.gd` | 10 | ported |
| `cancel_abilities_with_tags` | `ability_system_component.gd` | 10 | ported |
| `give_ability_and_activate_once` | `ability_system_component.gd` | 10 | ported |
| `set_remove_ability_on_end` | `ability_system_component.gd` | 10 | ported |
| `get_ability_specs` | `ability_system_component.gd` | 10 | ported |
| `get_ability_cooldown_state` | `ability_system_component.gd` | 11 | ported |
| `get_held_inputs` | `ability_system_component.gd` | 10 | ported |
| `cancel_abilities_matching` | `ability_system_component.gd` | 10 | ported |
| `cancel_all_abilities` | `ability_system_component.gd` | 10 | ported |
| `clear_all_abilities` | `ability_system_component.gd` | 10 | ported |
| `try_activate_abilities_by_query` | `ability_system_component.gd` | 10 | ported |
| `find_ability_specs` | `ability_system_component.gd` | 10 | ported |
| `find_ability_spec_by_input` | `ability_system_component.gd` | 10 | ported |
| `find_ability_spec_by_script` | `ability_system_component.gd` | 10 | ported: `find_ability_specs` by definition |
| `clear_abilities_with_input` | `ability_system_component.gd` | 10 | ported |
| `block_abilities_with_query` | `ability_system_component.gd` | 10 | ported |
| `unblock_abilities_with_query` | `ability_system_component.gd` | 10 | ported |
| `is_ability_blocked` | `ability_system_component.gd` | 10 | ported |
| `find_effect_handle_that_granted` | `ability_system_component.gd` | 7, 8 | ported |
| `bind_ability_to_input` | `ability_system_component.gd` | 10 | ported |
| `ability_local_input_pressed` | `ability_system_component.gd` | 10 | ported |
| `ability_local_input_action_pressed` | `ability_system_component.gd` | 10 | ported |
| `ability_local_input_action_released` | `ability_system_component.gd` | 10 | ported |
| `ability_local_input_released` | `ability_system_component.gd` | 10 | ported |
| `input_confirm` | `ability_system_component.gd` | 12 | ported |
| `input_cancel` | `ability_system_component.gd` | 12 | ported |
| `register_ability_task` | `ability_system_component.gd` | 12 | ported |
| `cancel_ability_tasks` | `ability_system_component.gd` | 12 | ported |
| `submit_ability_target_data` | `ability_system_component.gd` | 12 | ported |
| `read_ability` | `ability_system_component.gd` | 10 | ported |
| `execute_cue` | `cue_api.gd` | 14 | ported |
| `activate_persistent_cue` | `cue_api.gd` | 14 | ported: `add_cue` |
| `remove_all_gameplay_cues` | `cue_api.gd` | 14 | ported: `remove_all_cues` |
| `deactivate_persistent_cue` | `cue_api.gd` | 14 | ported: `remove_cue` |
| `apply_effect_spec_result` | `effect_api.gd` | 7, 8 | ported |
| `apply_effect_spec` | `effect_api.gd` | 7, 8 | ported |
| `apply_effect_spec_to_target_result` | `effect_api.gd` | 7, 8 | ported |
| `apply_effect_spec_to_target` | `effect_api.gd` | 7, 8 | ported |
| `apply_gameplay_effect_result` | `effect_api.gd` | 7, 8 | ported |
| `apply_gameplay_effect` | `effect_api.gd` | 7, 8 | ported |
| `admits_owned_charge` | `effect_api.gd` | 11 | ported |
| `apply_owned_charge` | `effect_api.gd` | 11 | ported |
| `remove_active_effect` | `effect_api.gd` | 7, 8 | ported |
| `get_active_effect` | `effect_api.gd` | 7, 8 | ported |
| `find_active_effects` | `effect_api.gd` | 7, 8 | ported |
| `find_active_effect_handles` | `effect_api.gd` | 7, 8 | ported |
| `count_active_effects` | `effect_api.gd` | 7, 8 | ported |
| `set_active_effect_level` | `effect_api.gd` | 7, 8 | ported |
| `set_active_effect_stack_count` | `effect_api.gd` | 7, 8 | ported |
| `remove_active_effect_stacks` | `effect_api.gd` | 7, 8 | ported |
| `update_active_effect_set_by_caller` | `effect_api.gd` | 7, 8 | ported |
| `set_active_effect_duration` | `effect_api.gd` | 7, 8 | ported |
| `remove_active_effects` | `effect_api.gd` | 7, 8 | ported |
| `remove_active_effect_by_handle` | `effect_api.gd` | 7, 8 | ported |
| `get_effect_duration_remaining` | `effect_api.gd` | 7, 8 | ported |
| `get_effect_turns_remaining` | `effect_api.gd` | 7, 8 | ported |
| `remove_effects_with_tag` | `effect_api.gd` | 7, 8 | ported |
| `remove_effects_from_source` | `effect_api.gd` | 7, 8 | ported |
| `get_active_effects` | `effect_api.gd` | 7, 8 | ported |
| `can_afford_cost` | `effect_api.gd` | 11 | ported |
| `read_active_effect` | `effect_api.gd` | 7, 8 | ported |
| `uses_channel_folded_contracts` | `entity_contract.gd` | 5, 7 | ported |
| `register_attribute_set` | `entity_contract.gd` | 5, 7 | ported |
| `unregister_attribute_set` | `entity_contract.gd` | 5, 7 | ported |
| `advance_turn` | `entity_contract.gd` | 7, 8 | ported |
| `can_accept_gameplay` | `entity_contract.gd` | 9 | ported |
| `cleanup` | `entity_contract.gd` | 9 | ported |
| `dispose` | `entity_contract.gd` | 9 | ported |
| `emit_tag_change` | `state_api.gd` | 9 | ported |
| `emit_attribute_changed` | `state_api.gd` | 9 | ported |
| `init_ability_actor_info` | `state_api.gd` | 9 | ported |
| `get_effect_target` | `state_api.gd` | 7, 8 | ported |
| `find_source_asc` | `state_api.gd` | 7, 8 | ported |
| `dispatch_effect_events` | `state_api.gd` | 9 | ported |
| `get_attribute` | `state_api.gd` | 5, 7 | ported |
| `has_attribute` | `state_api.gd` | 5, 7 | ported |
| `get_attribute_base` | `state_api.gd` | 5, 7 | ported |
| `get_attribute_current` | `state_api.gd` | 5, 7 | ported |
| `get_attribute_up_to_channel` | `state_api.gd` | 5, 7 | ported |
| `apply_replicated_attribute` | `state_api.gd` | 15 | ported |
| `set_attribute_base` | `state_api.gd` | 5, 7 | ported |
| `apply_attribute_base_delta` | `state_api.gd` | 5, 7 | ported |
| `initialize_attribute_overrides` | `state_api.gd` | 5, 7 | ported |
| `add_tag` | `state_api.gd` | 4, 7 | ported |
| `remove_tag` | `state_api.gd` | 4, 7 | ported |
| `set_tag_count` | `state_api.gd` | 4, 7 | ported |
| `clear_tag` | `state_api.gd` | 4, 7 | ported |
| `has_tag_exact` | `state_api.gd` | 4, 7 | ported |
| `has_tag` | `state_api.gd` | 4, 7 | ported |
| `has_any_tags` | `state_api.gd` | 4, 7 | ported |
| `has_all_tags` | `state_api.gd` | 4, 7 | ported |
| `get_tag_duration_remaining` | `state_api.gd` | 4, 7 | ported |
| `get_tag_turns_remaining` | `state_api.gd` | 4, 7 | ported |
| `send_gameplay_event` | `state_api.gd` | 9 | ported |
| `try_send_gameplay_event` | `state_api.gd` | 9 | ported |
| `read_attribute` | `state_api.gd` | 5, 7 | ported |

## Signals of the component

| Signal | Source file | Task | State |
|---|---|---|---|
| `tag_added` | `entity_contract.gd` | 4, 7 | ported |
| `tag_count_changed` | `entity_contract.gd` | 4, 7 | ported |
| `tag_removed` | `entity_contract.gd` | 4, 7 | ported |
| `tag_or_child_count_changed` | `entity_contract.gd` | 4, 7 | ported |
| `tag_or_child_presence_changed` | `entity_contract.gd` | 4, 7 | ported |
| `attribute_changed` | `entity_contract.gd` | 5, 7 | ported |
| `effect_applied_to_target` | `entity_contract.gd` | 7, 8 | ported |
| `effect_received` | `entity_contract.gd` | 7, 8 | ported |
| `effect_application_refused` | `entity_contract.gd` | 7, 8 | ported |
| `gameplay_effect_application_finished` | `entity_contract.gd` | 7, 8 | ported |
| `gameplay_effect_executed` | `entity_contract.gd` | 7, 8 | ported |
| `gameplay_event_received` | `entity_contract.gd` | 9 | ported |
| `active_effect_added` | `entity_contract.gd` | 7, 8 | ported |
| `active_effect_removed` | `entity_contract.gd` | 7, 8 | ported |
| `active_effect_refreshed` | `entity_contract.gd` | 7, 8 | ported |
| `ability_activation_failed` | `entity_contract.gd` | 10 | ported |
| `ability_activation_failed_with_tag` | `entity_contract.gd` | 10 | ported: `failure_tag` |
| `ability_granted` | `entity_contract.gd` | 10 | ported |
| `ability_committed` | `entity_contract.gd` | 11 | ported |
| `cue_executed` | `entity_contract.gd` | 14 | ported: `Notice::DirectCue` |
| `generic_confirmed` | `entity_contract.gd` | 12 | ported |
| `generic_cancelled` | `entity_contract.gd` | 12 | ported |
| `ability_activated` | `entity_contract.gd` | 10 | ported |
| `ability_actor_info_changed` | `entity_contract.gd` | 9 | ported |
| `ability_runtime_ended` | `entity_contract.gd` | 10 | ported |
| `live_magnitude_cycle_aborted` | `entity_contract.gd` | 5, 7 | ported |
| `active_effect_inhibition_changed` | `entity_contract.gd` | 7, 8 | ported |
| `effect_requirement_cycle_aborted` | `entity_contract.gd` | 7, 8 | ported |
| `active_effect_time_changed` | `entity_contract.gd` | 7, 8 | ported |
| `ability_spec_changed` | `entity_contract.gd` | 10 | ported |
| `active_effect_stack_changed` | `entity_contract.gd` | 7, 8 | ported |
| `active_effect_stack_overflowed` | `entity_contract.gd` | 7, 8 | ported |
| `gameplay_effect_removal_finished` | `entity_contract.gd` | 7, 8 | ported |

## Source test files

| Test file (`test/`, without `test_`) | Functions | Task | State |
|---|---|---|---|
| `handle_facade` | 13 | 4 | partial: handle cases in `identity.rs` |
| `runtime_integrity_boundaries` | 11 | 4 | ported |
| `native_boundary_contracts` | 9 | 4 | partial: tag logic and grammar ported; the rest with their tasks |
| `tag_queries` | 26 | 4 | partial: counted, hierarchical and timed cases ported |
| `gameplay_tag_query` | 22 | 4 | ported: `tags.rs` |
| `tag_registry` | 18 | 4 | partial: names and refusals ported; file generation in Task 17 |
| `gameplay_tag_redirects` | 14 | 4 | partial: resolution and ownership ported; file cases in Task 17 |
| `gameplay_tag_tree` | 9 | 4 | ported |
| `hierarchical_tag_counts` | 8 | 4 | ported: `tag_counts.rs`; signals through the node in Task 16 |
| `project_gameplay_tags` | 7 | 4 | not applicable: tags are declared in code, not in project settings |
| `attribute_aggregation` | 17 | 5 | partial: arithmetic, recomposition and seeding ported; application cases in Task 7, set isolation in Task 16 |
| `channel_folded_aggregate_algebra` | 11 | 5 | partial: every arm ported; stacks and tag requirements in Tasks 6 and 7 |
| `attribute_rollback_receipts` | 23 | 5 | partial: batches, receipts and bounds ported; prediction and cost cases in Tasks 10 and 15, signals in Task 9 |
| `attribute_evaluation` | 15 | 5 | partial: staging and division ported; executions and meta refusal in Task 7 |
| `attribute_reference` | 15 | 5 | partial: resolution ported; authored references in Tasks 7, 10 and 17 |
| `attribute_captures` | 9 | 5 | partial: ledger ported; specs and executions in Task 7 |
| `attribute_based_readings` | 7 | 5 | ported: `magnitudes.rs`; the case through an applied effect in Task 7 |
| `aggregator_policy` | 3 | 5 | ported: `aggregation.rs`, `storage.rs` |
| `compatibility_profile` | 5 | 5 | partial: default ported; per component in Task 16 |
| `gameplay_magnitudes` | 12 | 6 | ported: `magnitudes.rs`, `world/computed.rs` |
| `modifier_magnitudes` | 10 | 6 | partial: essential cases ported in `world/computed.rs` |
| `gameplay_live_magnitudes` | 10 | 6 | ported: essential cases in `world/computed.rs` |
| `gameplay_scalable_float` | 3 | 6 | ported: `magnitudes.rs` |
| `effect_pipeline` | 17 | 7 | partial: essential cases ported in `world/requirements.rs` |
| `effect_lifecycle` | 15 | 7 | partial: essential cases ported in `world/clocks.rs` |
| `effect_lifetime_definition` | 26 | 7 | not ported: definitions are immutable, so there is nothing to seal |
| `periodic_effects` | 16 | 7 | ported: essential cases in `world/clocks.rs` |
| `effect_mutation_and_timing` | 12 | 7 | partial: essential cases ported in `world/computed.rs` |
| `effect_context` | 20 | 7 | partial: essential cases in `targeting/` and `cues/` |
| `context_per_target` | 12 | 7 | partial: spec copies in `world/requirements.rs`; per-target copies in Task 14 |
| `spec_isolation` | 11 | 7 | partial: essential cases ported in `world/requirements.rs` |
| `scheduler_reentrancy` | 10 | 7 | partial: essential cases ported in `world/requirements.rs` |
| `delivery_and_clock_integrity` | 6 | 7 | partial: essential cases ported in `world/clocks.rs` |
| `snapshot_depth_and_source_tags` | 10 | 7 | partial: essential cases ported in `world/computed.rs` |
| `gameplay_effect_execute_hooks` | 13 | 7 | partial: essential cases ported in `world/computed.rs` |
| `typed_execution_output` | 12 | 7 | partial: essential cases ported in `world/computed.rs` |
| `refusal_statuses` | 12 | 7 | partial: statuses asserted where each refusal is tested |
| `effect_application_certification` | 2 | 7 | not ported: certification scaffolding |
| `gameplay_effect_stacking` | 26 | 8 | ported: essential cases in `world/stacking.rs` |
| `gameplay_effect_stacking_refusal` | 2 | 8 | partial: essential cases ported in `world/requirements.rs` |
| `live_stack_scaling_and_purge` | 7 | 8 | partial: stacking and purge are covered in `world/stacking.rs` and `world/requirements.rs` |
| `gameplay_effect_inhibition` | 15 | 8 | ported: essential cases in `world/requirements.rs`, `world/clocks.rs` |
| `gameplay_effect_immunities` | 12 | 8 | partial: essential cases ported in `world/requirements.rs` |
| `gameplay_effect_components` | 19 | 8 | partial: essential cases in `world/hooks.rs`, `world/requirements.rs`; ability ones in Task 10 |
| `gameplay_effect_chains` | 14 | 8 | partial: essential cases ported in `world/requirements.rs` |
| `gameplay_effect_ability_grants` | 12 | 8 | ported |
| `gameplay_effect_handles_and_queries` | 20 | 8 | ported: essential cases in `world/queries.rs` |
| `semantic_effect_membership` | 8 | 8 | partial: Rust `world/stack_index/tests.rs` (`the_lists_agree_with_a_walk_through_removal_rollback_and_cleanup`, `the_candidate_is_the_one_a_scan_finds`, `a_reset_leaves_no_entry_behind`) and `world/requirements.rs` (`what_is_found_by_position_still_is_after_an_earlier_effect_leaves`, `one_tag_that_moves_is_judged_nearest_name_first_and_deferred_ones_as_applied`) and `world/stack_index/tests/order.rs` cover a row put back judged last within its tag, handles found after a restore into a list that moved, order restored, one entry per tag, the source in the stack key and the encounter order; Godot: the original's 8 cases ran at the pin and pass (2026-12-22, `artifacts/retest/gas-perf/original-89d8295.md`); differences: no lookup of membership by identity and so no timed comparison of it, no file for requirements that name no tag (the original reads them first; here their answer cannot move), no random model of duplicate appends (the list is private and has one writer) |
| `semantic_commit_and_chain` | 4 | 8 | partial: essential cases ported in `world/requirements.rs` |
| `semantic_runtime_state` | 6 | 8 | not ported: exercises the original internal state object |
| `effect_index_scaling` | 9 | 8 | partial: Rust `world/stack_index/tests.rs` (stack, immunity and requirement searches read 1 candidate where a walk reads 19, 131 and 1,003; the original allows 2) and release cases in `tests/perf.rs` at 1,000: release p50, stack miss 0.7 µs, hit 0.4 µs against 0.7 µs for an effect that does not stack (8.3, 5.6 and 8.3 µs while handle lookups and the modifier count walked the list), applying a requiring effect 0.8 µs (5.6 µs), applying and removing one effect 1.0 µs (7.7 µs, `world/entity_scans.rs`); a tag that flips one dependent 11.4 µs (329 µs when every requirement was read and each effect of a pass was looked up from the start of the list; as in the original, a pass after a transition still walks every effect), a tag nobody names 0.2 µs (6.8 µs before); Godot: the original's 9 cases ran at the pin and pass (2026-12-22, `artifacts/retest/gas-perf/original-89d8295.md`): at most 2 candidates for a stack search at 100, 1,000 and 10,000 and each indexed answer equal to its scan; the port reads 1 at 16, 128 and 1,000; differences: a requirement that names no tag is not judged again (the original judges it on every change, to the same result); the original asserts counts, not times; no parity claimed |
| `gf_empty_cohort_regression` | 2 | 8 | not ported: regression of the original internal cohorts |
| `entity_composition` | 13 | 9 | partial: essential cases in `entity/mod.rs` |
| `asc_teardown_ownership` | 7 | 9 | partial: essential cases in `entity/mod.rs` |
| `ability_actor_info` | 6 | 9 | partial: essential cases in `entity/mod.rs` |
| `gameplay_events` | 17 | 9 | partial: essential cases in `abilities/triggers.rs` and `entity/mod.rs` |
| `event_activation_payload` | 19 | 9 | partial: essential cases in `abilities/triggers.rs` |
| `execution_scope` | 4 | 9 | partial: essential cases in `abilities/activation.rs` |
| `ability_activation_policies` | 17 | 10 | partial: essential cases in `abilities/triggers.rs` |
| `ability_lifecycle` | 26 | 10 | partial: essential cases in `abilities/activation.rs` |
| `ability_spec_and_handle` | 25 | 10 | partial: essential cases in `abilities/granting.rs` |
| `ability_instancing` | 13 | 10 | partial: essential cases in `abilities/activation.rs` |
| `ability_input` | 18 | 10 | partial: essential cases in `abilities/input.rs` |
| `ability_set` | 7 | 10 | ported: `gas_core` world |
| `ability_tag_relationships` | 6 | 10 | partial: essential cases in `abilities/tags.rs` |
| `ability_tag_semantics` | 20 | 10 | partial: essential cases in `abilities/tags.rs` |
| `ability_query_surface` | 19 | 10 | partial: essential cases in `abilities/granting.rs` |
| `explicit_ability_lifecycle` | 10 | 10 | partial: essential cases in `abilities/activation.rs` |
| `ability_loadout_contract_walk` | 1 | 10 | partial: essential cases in `abilities/sets.rs` |
| `ability_commit` | 19 | 11 | partial: essential cases in `abilities/commit.rs` |
| `ability_commit_contract` | 23 | 11 | partial: essential cases in `abilities/commit.rs` |
| `commit_preflight_contract` | 7 | 11 | ported: `gas_core` world |
| `commit_and_activation_order` | 12 | 11 | partial: essential cases in `abilities/commit.rs` |
| `ability_cost_pricing` | 20 | 11 | partial: essential cases in `abilities/commit.rs` |
| `gameplay_ability_cost_resolver` | 12 | 11 | partial: essential cases in `abilities/commit.rs` |
| `ability_custom_costs` | 16 | 11 | partial: essential cases in `abilities/commit.rs` |
| `cost_preview` | 5 | 11 | partial: essential cases in `abilities/commit.rs` |
| `cooldown_state` | 13 | 11 | partial: essential cases in `abilities/commit.rs` |
| `ability_tasks` | 29 | 12 | partial: essential cases in `abilities/tasks.rs` |
| `ability_task_groups` | 11 | 12 | ported |
| `ability_task_library` | 25 | 12 | partial: essential cases in `abilities/tasks.rs` |
| `new_ability_tasks` | 12 | 12 | partial: essential cases in `abilities/tasks.rs` |
| `new_ability_task_behaviour` | 19 | 12 | partial: essential cases in `abilities/tasks.rs` |
| `ability_persistent_cues` | 4 | 12 | partial: essential cases in `cues/` |
| `code_authoring_and_commands` | 25 | 13 | partial: essential cases in `world/commands.rs` |
| `s5_causal_trace` | 3 | 13 | partial: command cases in `world/commands.rs`; essential network cases in `net/` |
| `s3_residual_guarantees` | 5 | 13 | partial: command cases in `world/commands.rs`; essential network cases in `net/` |
| `s5_residual_models` | 4 | 13 | partial: command cases in `world/commands.rs`; essential network cases in `net/` |
| `s5_transition_models` | 3 | 13 | partial: command cases in `world/commands.rs`; essential network cases in `net/` |
| `target_data` | 13 | 14 | partial: essential cases in `targeting/` |
| `target_data_locations` | 8 | 14 | partial: essential cases in `targeting/` |
| `ability_target_application` | 13 | 14 | partial: essential cases in `targeting/` |
| `target_confirmation_policy` | 8 | 14 | partial: essential cases in `targeting/` |
| `target_provider_lifecycle` | 19 | 14 | partial: confirmation cases in `targeting/`; engine cases in Task 18 |
| `cue_hierarchy` | 15 | 14 | partial: essential cases in `cues/` |
| `project_gameplay_cues` | 11 | 14 | partial: resolution in `cues/`; project registry in Task 19 |
| `network_ability_policies` | 12 | 15 | partial: essential cases in `net/` |
| `network_activation_replication` | 4 | 15 | partial: essential cases in `net/` |
| `network_authority` | 17 | 15 | partial: essential cases in `net/` |
| `network_authority_requests` | 14 | 15 | partial: essential cases in `net/` |
| `network_batching` | 19 | 15 | partial: essential cases in `net/` |
| `network_bit_stream` | 22 | 15 | partial: essential cases in `net/` |
| `network_codec` | 15 | 15 | partial: essential cases in `net/` |
| `network_codec_refusals` | 3 | 15 | partial: essential cases in `net/` |
| `network_entity_lifecycle` | 17 | 15 | partial: essential cases in `net/` |
| `network_entity_replication` | 7 | 15 | partial: essential cases in `net/` |
| `network_peer_identity` | 12 | 15 | partial: essential cases in `net/` |
| `network_replication` | 19 | 15 | partial: essential cases in `net/` |
| `network_s4_guarantees` | 15 | 15 | partial: essential cases in `net/` |
| `network_sync_point` | 6 | 15 | partial: essential cases in `net/` |
| `networking_identity` | 20 | 15 | partial: essential cases in `net/` |
| `prediction_journal` | 9 | 15 | partial: essential cases in `net/` |
| `prediction_rejection_outcome` | 4 | 15 | partial: essential cases in `net/` |
| `prediction_window` | 14 | 15 | partial: essential cases in `net/` |
| `replicated_attribute_signals` | 2 | 15 | partial: essential cases in `net/` |
| `s5_wire_fuzz` | 6 | 15 | partial: essential cases in `net/` |
| `ability_system_locator` | 9 | 16 | ported: engine check `the_component_of_a_body_is_found` |
| `effect_asset_authoring` | 7 | 17 | not applicable: no authored effect files |
| `gameplay_asset_validator` | 21 | 17 | ported: `library::validation` in `tests/gas/library.rs` |
| `effect_authoring_one_hit_walk` | 1 | 17 | not applicable: no authored effect files |
| `effect_authoring_session_walk` | 1 | 17 | not applicable: no authored effect files |
| `s5_authoring_equivalence` | 6 | 17 | not applicable: no authored files to compare with code |
| `targeting_2d` | 13 | 18 | not ported: owner ruled out engine probes and tests (2026-12-20) |
| `targeting_3d` | 12 | 18 | not ported: owner ruled out engine probes and tests (2026-12-20) |
| `targeting_presets` | 12 | 18 | not ported: owner ruled out engine probes and tests (2026-12-20) |
| `targeting_reticle` | 6 | 18 | not ported: owner ruled out engine probes and tests (2026-12-20) |
| `targeting_lifecycle_end_to_end_walk` | 10 | 18 | not ported: owner ruled out engine probes and tests (2026-12-20) |
| `targeting_to_three_victims_walk` | 1 | 18 | not ported: owner ruled out engine probes and tests (2026-12-20) |
| `animation_ownership` | 14 | 18 | not ported: owner ruled out engine probes and tests (2026-12-20) |
| `cue_manager_surface` | 6 | 19 | not ported: owner ruled out engine probes and tests (2026-12-20) |
| `cue_templates` | 6 | 19 | not ported: owner ruled out engine probes and tests (2026-12-20) |
| `gameplay_cues` | 25 | 19 | not ported: owner ruled out engine probes and tests (2026-12-20) |
| `gameplay_cue_effects` | 13 | 19 | not ported: owner ruled out engine probes and tests (2026-12-20) |
| `network_transport` | 13 | 20 | not ported: the envelope is tested in the core; engine and ENet runs ruled out by the owner (2026-12-20) |
| `network_enet_three_peers` | 1 | 20 | not ported: the envelope is tested in the core; engine and ENet runs ruled out by the owner (2026-12-20) |
| `integration/network_two_processes` | 4 | 20 | not ported: the envelope is tested in the core; engine and ENet runs ruled out by the owner (2026-12-20) |
| `real_transport_conditions_walk` | 7 | 20 | not ported: the envelope is tested in the core; engine and ENet runs ruled out by the owner (2026-12-20) |
| `network_conditions_end_to_end_walk` | 11 | 20 | not ported: the envelope is tested in the core; engine and ENet runs ruled out by the owner (2026-12-20) |
| `gas_debug_commands` | 23 | 21 | not ported: engine tests ruled out by the owner; switches and the observer are core tests |
| `gas_debug_overlay` | 21 | 21 | not ported: engine tests ruled out by the owner |
| `gas_debug_overlay_in_a_themed_game` | 2 | 21 | not applicable: tests an original GDScript editor plugin or panel |
| `gas_runtime_debugger` | 25 | 21 | not applicable: tests an original GDScript editor plugin or panel |
| `gas_runtime_debugger_panel` | 5 | 21 | not applicable: tests an original GDScript editor plugin or panel |
| `gameplay_attribute_inspector` | 7 | 21 | not applicable: tests an original GDScript editor plugin or panel |
| `gameplay_effect_editor` | 16 | 21 | not applicable: tests an original GDScript editor plugin or panel |
| `gameplay_tag_inspector_plugin` | 5 | 21 | not applicable: tests an original GDScript editor plugin or panel |
| `gameplay_tag_query_editor` | 19 | 21 | not applicable: tests an original GDScript editor plugin or panel |
| `reference_abilities` | 9 | 22 | not ported: engine tests ruled out by the owner; the scenario is `examples/action_sample`, run in Godot by hand and by `cargo xtask export` |
| `action_sample_probe` | 7 | 22 | not ported: engine tests ruled out by the owner; the scenario is `examples/action_sample`, run in Godot by hand and by `cargo xtask export` |
| `readme_quick_start` | 8 | 22 | not ported: engine tests ruled out by the owner; the scenario is `examples/action_sample`, run in Godot by hand and by `cargo xtask export` |
| `worked_example` | 1 | 22 | not ported: engine tests ruled out by the owner; the scenario is `examples/action_sample`, run in Godot by hand and by `cargo xtask export` |
| `cross_feature_vertical_scenarios` | 5 | 22 | not ported: engine tests ruled out by the owner; the scenario is `examples/action_sample`, run in Godot by hand and by `cargo xtask export` |
| `cross_subsystem_invariants` | 3 | 22 | not ported: engine tests ruled out by the owner; the scenario is `examples/action_sample`, run in Godot by hand and by `cargo xtask export` |
| `parity_corpus` | 5 | 23 | not ported: compares with the original by running it; no behavior of the map is marked compared, and no harness is built (owner ruling) |
| `randomized_regression` | 2 | 23 | not ported: same ruling; core tests keep the guarantees |
| `performance_and_determinism` | 8 | 23 | partial: `crates/gas_core/tests/perf.rs` (release timings, `artifacts/retest/gas-perf`) and `tests/allocations.rs` |
| `s6_hot_path_profiles` | 8 | 23 | partial: `crates/gas_core/tests/perf.rs` (release timings, `artifacts/retest/gas-perf`) and `tests/allocations.rs` |
| `gf_runtime_optimization` | 20 | 23 | partial: `crates/gas_core/tests/perf.rs` (release timings, `artifacts/retest/gas-perf`) and `tests/allocations.rs` |
| `indexed_search_performance_certification` | 4 | 23 | partial: `crates/gas_core/tests/perf.rs` (release timings), `tests/allocations.rs` and the candidate counts of `world/stack_index/tests.rs`, all in `artifacts/retest/gas-perf`; warmed, activation, check, commit with its receipt kept, refusals, cooldown commits and custom costs allocate nothing (a game that boxes a new prepared cost allocates once; the `World::cooldown` diagnostic snapshot returns a `Vec`); the original ran at the pin (2026-12-22, `artifacts/retest/gas-perf/original-89d8295.md`, debug GDScript, same machine): 1,000 stack searches with no crowd p50 3.5 ms (3.5 µs each), 1,000 tag changes with one dependent p50 91 ms (91 µs each); the port, release, at a crowd of 16: a stacking apply 0.4 to 0.5 µs, a tag flip with one dependent 0.5 µs. Build and loads differ, so no ratio is claimed |
| `dependency_inversion` | 17 | - | not applicable |
| `final_hexagonal_contracts` | 4 | - | not applicable |
| `editor_separation` | 2 | - | not applicable |
| `uncalled_public_surface` | 7 | - | not applicable |
| `smoke` | 13 | - | not applicable |
| `gas_engine_plugin_autoload` | 13 | - | not applicable |
| `source_migration` | 6 | - | not applicable |
| `authoring_friction` | 2 | - | not applicable |
| `dialogic_bridge` | 23 | - | excluded |
| `gloot_bridge` | 15 | - | excluded |
| `quest_system_bridge` | 19 | - | excluded |
| `integration_availability` | 4 | - | excluded |
