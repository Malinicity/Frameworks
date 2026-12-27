# Inventory_Core, Quest_Core and Dialogue_Core: audited model

Internal engineering record. It is not part of the product documentation.

Status: model approved by the owner (section 12). `snapshot`, the three cores, their `rpg_godot`
adapter and the compiled content tables are now in the workspace. Sections 1 to 11 keep the plan as
written before implementation, so "nothing here builds a Godot adapter" and similar statements
describe that first scope. World, Sound and AI cores remain future work. Run results live in
`docs/Editor_Retest.md`; this plan certifies none.

Since 2026-12-22, `states_core` (not part of this plan; `docs/States_Core_Design_ADR.md`) builds on
these: with its `gas` feature it depends on `gas_core` and `dialogue_core`, a state tree acts through
the same `rpg_godot::perform` as a dialogue, and its `Talk` task runs a dialogue on the game's
`DialogueRunner`.

Input: the owner's ADR set `Frameworks_RPG_Core_Subsystems_ADRs` (ADR-005 to ADR-008, "the ADR"),
audited against the canon, `gas_core` as it is now, the Frameworks code, and the three upstream
repositories and Unreal Engine 5.9 read in place (nothing copied or saved).

Upstream revisions read: GLoot `ce88b7a` (`core/`), QuestSystem `d1d933c` (`addons/quest_system/`),
Dialogic `e301e1b` (`Modules/`, `Core/`). Unreal: `Engine/Plugins/Experimental/CommonConversation`
(5.9). Unreal Engine has no inventory or quest system (they are Lyra sample code, outside the
engine repository), so those two cores have no Unreal reference to compare; Unreal's conversation
plugin and `StateTree` are the references for dialogue.

## 1. What the ADR gets right and keeps

- Three pure Rust cores with no Godot, `#![forbid(unsafe_code)]`, presentation outside, readings
  detached from the state they read.
- Typed ids, fixed capacities, rejection with a typed reason instead of silent growth.
- Equipment as one transaction with a receipt; consumption that only takes the item when GAS
  accepts; quests that never scan inactive quests; dialogues that suspend and resume explicitly.
- Rewards that are checked before a quest closes; dialogue actions that go through the gates of
  the other systems and never around them.

## 2. Findings: where the ADR does not hold, and what replaces it

| # | The ADR says | What is true | Replacement |
|---|---|---|---|
| F1 | A dialogue is `&'static [DialogueStep]` run by a generic `advance` (ADR-006). | That is a loop reading instructions from a table: canon NO-RUNTIME-VM forbids it ("no general runtime loop reading instructions, node IDs, edges"). Allowed: "an explicit function-specific generated state machine". | Each dialogue compiles to its own generated Rust state machine (`enum` of states, one `match`). Static tables hold only data (lines, speakers), never control flow. Section 6. |
| F2 | Quests reference `ReachDialogueNode{DialogueId}`; dialogues reference `QuestId`. | A crate cycle (NO-CYCLES). | Dependencies form a line, section 3. A quest hears a dialogue through a gameplay event the dialogue sends, never through a dialogue type. |
| F3 | `ReachWorldCell{RegionId}`, `Sound_Core`, `World_Core`, `AI_Core`, "ADR-004". | None of them exists in the canon or the repository, and the "Core Subsystems ADRs" file is not in the repository. | These are events and typed ports, not dependencies: a region is a tag event, audio is a presentation command. If `World_Core` is wanted it needs its own canon entry first. |
| F4 | Quest bindings are matched by tag "subtree ranges `(id, subtree_end)` of GAS_Core". | `TagTable` has no subtree ranges; it has the family of a tag (itself and its ancestors). | An event is matched by walking its ancestors: a dense array indexed by tag id gives each ancestor's bindings in O(1), so O(depth + k), zero allocation, no change to `gas_core`. |
| F5 | `EventSource::Quest(id)` marks an event as a quest's own. | `EventData` has no source field. | Add one typed field (`origin`) to `EventData` (section 9), plus a depth guard in the quest log for events delivered in the same call. Both are needed: a queued event arrives after the guard has gone. |
| F6 | Equip uses `GameplayAbilityNamedSource::Item(proto)`. | The core has `GrantSource::Named(Rc<str>)`. | One `Rc<str>` per prototype is created when the table is built; equip clones it. No change to the core. |
| F7 | Unequip must keep "the exact tag count" so a shared tag survives. | Tags are counted holds in the core: `add_tag` adds one, `remove_tag` removes one. A tag held by two sources already survives one removal. | The receipt lists the tags it added, once each. No special case. |
| F8 | "Silent" passive effects, rollback in reverse order. | Removing an effect still emits notices and cues. Rollback is not invisible. | Preflight everything that can fail (requirements, slots, capacity of abilities, effects, modifiers, tags) before the first change, so rollback only covers a race that cannot happen on one thread. Cue bindings on equipment effects are forbidden by validation. |
| F9 | Weight "maintained incrementally in `f64`". | `a + b - b != a` in floating point: the total drifts and a full bag can refuse an item that fits. | Weight is fixed point (`Mass(u32)`, thousandths), the total is exact, conversion happens once when the table is built. |
| F10 | Items have only prototype data; no per-item state. | GLoot items carry property overrides (durability-like state, `stack_size`, `max_stack_size`, rotation). Dropping them loses what a game needs. | Prototype declares a typed state schema (up to 8 `i64` slots); each instance stores them inline. Item effects read them as SetByCaller magnitudes. Section 4. |
| F11 | One `slot_mask: u32`; one item in one slot. | A two-handed weapon needs two slots; 32 slots is a hidden limit. | `SlotSet` (a `u64` bit set of typed `SlotId`s); an item may occupy several. |
| F12 | Grid occupancy "in O(cells / 64)" with `[u64; WORDS]`. | The size is a runtime property of each inventory, and a free-rectangle search is not O(cells/64). | One boxed bit array per inventory, allocated when it is created. Rows up to 64 wide use one word per row: finding a place is O(rows x item height) word operations, stated honestly. |
| F13 | `HaveItem{..., consume_on_complete}` is an event objective like the others. | An item count is a level, not an edge: dropping the items must un-complete it, and picking the same item twice must not count twice. Consuming at completion races with the player using the item. | Level-triggered objective recomputed from the inventory on its change notice; optional latch; consumption happens only at turn-in, inside the reward transaction. |
| F14 | A quest becomes `Available` when a quest it requires completes. | Prerequisites also name tags, attributes and items; a quest behind "level 5" would never unlock. | The same inverse index watches every kind of prerequisite: tag, attribute and inventory notices re-evaluate only the quests that depend on them. |
| F15 | States `Failed` and `Abandoned` exist. | No rule moves a quest into them. | Declared failure conditions (tag, event, timer), abandon policy, and repeatable quests with a cooldown. Section 5. |
| F16 | "`QuestStateSlot` per player/world." | Ambiguous: two players need two logs. | A `QuestLog` belongs to an owner entity, like an ability system component; a quest may be marked world-shared and then lives in one shared log. (The world-shared mark is not built: a log belongs to one owner.) |
| F17 | Dialogic's choice behaviour is not modelled. | Dialogic has hide/disable/default with a disabled text; Unreal's conversation has the same three-way result (server-only, available, unavailable). | `ChoiceState { Hidden, Enabled, Disabled }` with an optional disabled line. |
| F18 | Dialogic's jump stack, visited events, glossary, text input, auto/skip, text effects are left out or generic. | They are the behaviour that makes a dialogue tool usable. | Call stack with return, visited bit set per dialogue, glossary table, `PromptInput`, text compiled to typed segments (effects, pauses, variable slots) instead of regular expressions at run time. |
| F19 | One conversation per entity. | Unreal's conversation has named participants (speaker, player) and a server-authoritative instance with checkpoints for clients. | `DialogueSession` has a small fixed set of typed participants; the server owns the session, clients receive the prompt only. |
| F20 | Persistence "reuses the safe save of phase 6" through a `CoreSnapshot` trait. | The safe save exists, but in the generated game library, bound to Godot `Variant` records (`saves.rs`, `save_files.rs`). A pure core cannot call it. The editor's document save is a different thing. | Each core writes and reads a versioned, size-limited byte snapshot; the game's save record carries those bytes through the existing mechanism. No second save system. |
| F21 | Step 6: restored state equal "bit by bit". | Handles are runtime ids; re-equipping after a restart produces new handles. GAS state derived from equipment would also be restored twice (by the GAS snapshot and by re-equip). | Equality is defined on canonical readings (attributes, tags, effects and abilities by definition and source), not handle ids. The inventory is the authority for equipment-derived GAS state: GAS persistence skips grants and effects whose source is an item, and restore re-runs equip. |
| F22 | Data tables are said to be "already built in phase 6". | True: the editor has the Data Table panel (rows by name, structure per table, CSV import), so item and quest tables need no new editor. | Row name is the stable reference; the compiler numbers rows into `ItemProtoId`, `QuestId` and writes the constants. |
| F23 | A single `CustomCondition`. | An open escape hatch would be a script in disguise. | A typed Rust predicate registered by the game (a function pointer in a table, no evaluation of text). |

## 3. Architecture

```
gas_core  <-  inventory_core  <-  quest_core  <-  dialogue_core
                  (feature gas)     (features gas, inventory)   (features gas, inventory, quest)
```

- One line of dependencies, no cycles. A game takes only what it uses: the dependency on the
  crate below is a Cargo feature, and the code that talks to it is in a module gated by that
  feature. Tests of each core run with the feature on and off.
- No port traits for the sake of ports. Where a core talks to the crate below it calls the real
  type, and tests use the real type (the canon forbids mocks that hide defects). A trait appears
  only where two implementations really exist, such as the dialogue's read view.
- Snapshots: one small crate `snapshot` (versioned header, checksum, size limit before
  allocation, bit reader and writer), used by `gas_core`, `inventory_core`, `quest_core` and
  `dialogue_core`. Four consumers share one contract, which is what the canon asks before it
  allows a shared crate.
- No Godot in this work: the three cores are pure Rust, tested in Rust only, with no engine test
  and no harness. Their presentation reaches Godot through the generated game library when they
  are integrated visually (see the next point); nothing here builds a Godot adapter.
- Visual integration of the three cores happens in canon phase 8, together with the visual
  integration of the GAS port: one node for every public capability, the dialogue graph kind, and
  tables for items and quests as ordinary Data Tables.
- Generated code: item prototypes, quest definitions and glossary rows are static tables made
  from Data Tables. Dialogues are generated state machines (F1). Both are written by
  `crates/compiler` into the game's own library, which already is the single registration
  authority.
- Visual authoring (canon phase 8 and its extension to these cores): every operation of the three
  cores that is public gets a node, as the canon asks for GAS. Dialogue graphs are a new
  document kind compiled to the state machines of F1.

## 4. Inventory_Core

### Data (all fixed when the table is built)

- `ItemProtoId(u32)`, `SlotId(u8)`, `Mass(u32)`, `ItemInstanceId` (slot index plus generation, so a
  stale id is refused, as `EntityId` in the core).
- `ItemPrototype`: size `(u8, u8)`, `mass`, `max_stack`, `slots: SlotSet`, `tags`, `state schema`
  (up to 8 named `i64` slots with defaults), `equip`: abilities to grant, effects to apply (each
  `Infinite`, no cue bindings), tags to hold, requirement `TagQuery`; `consume`: one effect or one
  ability. Inheritance is flattened by the compiler; a prototype can be derived from another in
  the table (a `parent` column) and the compiler rejects a cycle.
- `ItemInstance`: prototype, count, rotation, state slots. Instances live in one arena sized by the
  inventory's `max_items`.

### Inventory

- Constraints are a closed set, checked together: `Grid` (width, height, rotation allowed),
  `Mass` (capacity), `Count` (most items, or unlimited). Space is a query, `space_for(item) ->
  Count`, as GLoot's `get_space_for`, so partial stacks work.
- Operations (each returns a typed error and changes nothing on error): `add`, `add_at` (grid),
  `remove`, `move`, `rotate`, `split`, `merge`, `add_automerge`, `add_autosplit`, `sort`,
  `transfer(from, item, to)`, and bundles: `check(bundle)` then `apply(bundle)` for several items
  at once (crafting, trade, quest turn-in).
- Stack rules as GLoot: compatible means same prototype and same state; merge fills the
  destination, splits the rest when asked.
- Invariants kept by tests: occupied cells equal the sum of item rectangles; total mass equals the
  sum of item masses; counts never exceed `max_stack`; a failed operation leaves the bytes of the
  inventory equal to what they were.

### Equipment (against `gas_core`)

`equip(owner, slots, item)`:

1. Preflight: slot compatibility and free (every slot of `SlotSet`), requirement query on the
   owner's tags and attributes, the owner has room for every ability, effect, modifier and tag the
   item brings.
2. Commit: grant abilities with the prototype's source name, apply the effects (state slots become
   SetByCaller magnitudes), add the tags once, move the item into the slot, store the receipt
   (handles and tags added).
3. A failure after step 1 (only possible if the core changed under it) removes what was added in
   reverse order and leaves the slot as it was.

`unequip` removes exactly the receipt. `consume(owner, item)` applies the item's effect or
activates its ability and takes one from the stack only if GAS accepted; a refusal leaves the stack
and the world as they were.

### Network

Server authoritative. A client sends `Move`, `Equip`, `Consume`, `Split`, `Drop` with ids and
positions; the server answers with the result and sends the owner a snapshot with a revision. There
is no client prediction in the first version; it is a stated limit, not a hidden one.

### Tests (the guarantees, not a count)

`grid_places_rotates_and_refuses`, `mass_is_exact_after_any_sequence`, `stacks_merge_and_split`,
`failed_operation_changes_nothing`, `bundle_is_all_or_nothing`, `equip_grants_and_unequip_restores`
(attributes, tags, abilities and effects compared by reading), `equip_refused_leaves_slot_and_world`,
`shared_tag_survives_unequip`, `two_handed_takes_two_slots`, `consume_takes_only_on_acceptance`,
`snapshot_round_trip_and_rejects_damage`, `warmed_operations_do_not_allocate`.

## 5. Quest_Core

### Data

`QuestId(u32)`, `ObjectiveId(u8)`, a static `QuestDef` table:

- `requires`: quest ids that must be complete, plus a `Prerequisite` list of typed conditions (tag
  query, attribute comparison, item count, custom predicate). The compiler rejects a cycle among
  quest ids.
- Objectives, at most 16 per quest: `OnEvent {tag, target}` (edge triggered), `HaveItem {proto,
  count, latch}` (level triggered, F13), `Predicate(fn)` (F23). Mode `All` or `Sequential`; each
  objective may be `optional` and `hidden`. Reaching a place or a dialogue line is an `OnEvent`.
- `fail_when`: conditions (tag held, event, time limit); `abandon`: allowed or not, and what it
  does to the objectives; `repeat`: none, or a cooldown after completion.
- `rewards`: item bundle, effects to apply, tags to add, abilities to grant, events to send.
- Texts are `LocKey`s (title, description, objective lines); the core never holds a string.

### Log

A `QuestLog` per owner entity: a state and `[i32; 16]` counters per quest, all preallocated.
States `Locked, Available, Active, Completed, Failed, Abandoned`. Counts per state are kept, so
asking how many quests are active is O(1); listing them walks only that state's index.

- Event input: `Notice::GameplayEvent` reaches the log through the owner's listener. The bindings of
  active objectives are indexed by tag id (F4). An event whose origin is the log's own transition
  is ignored; a chain of transitions is limited to 16 (F5).
- Inventory input: the log hears `ItemsChanged(proto)` and recomputes only objectives on that proto.
- Prerequisite input: tag, attribute and item notices re-evaluate only the quests that named them
  (F14). Completing a quest re-evaluates its dependents through a reverse index built at compile
  time.
- Turn-in: `turn_in(quest)` runs the reward transaction: (1) preflight everything: all objectives
  satisfied, inventory space for the reward bundle after removing consumed items, GAS room for
  effects and abilities; (2) commit in a fixed order: take required items, give reward items,
  apply effects, tags, grants, send events; (3) mark `Completed` and promote dependents. A preflight
  refusal returns a typed error (`InventoryFull`, `ObjectiveOpen`, `Refused(reason)`) and nothing
  changed. The state is marked last, so a quest is never `Completed` with its rewards undelivered.
- Upstream parity: `start`, `update`, `complete`, the three pools and their queries, and
  serialization, with the pools expressed as states. Upstream's user-defined pools are expressed
  as tags on the quest (any grouping is a tag query), not as a fourth kind of container.

### Network and persistence

Server authoritative; clients send `Accept`, `Abandon`, `TurnIn` with a quest id; the log of the
owner is replicated to the owner only. Snapshot: states, counters, cooldown timers.

### Tests

`dag_cycle_is_a_compile_error`, `event_matches_ancestor_tags_only_for_active_objectives`,
`own_events_do_not_reenter_and_chains_stop_at_the_budget`, `item_objective_follows_the_inventory`,
`locked_quest_unlocks_on_tag_attribute_and_item`, `sequential_and_optional_objectives`,
`failure_timer_and_abandon`, `repeatable_after_cooldown`, `turn_in_is_all_or_nothing`,
`rewards_apply_in_order_and_mark_last`, `two_owners_have_two_logs`, `snapshot_round_trip`,
`warmed_events_do_not_allocate`.

## 6. Dialogue_Core

### Shape (F1)

The compiler turns a dialogue graph into a generated module per dialogue:

```
enum State { Start, Line3, Choice4, Wait5, End, ... }   // one variant per suspension point
fn advance(session, view, input) -> Flow                 // one match; straight-line code between points
```

`Flow` is `Suspended(Prompt)` or `Ended`, the same shape as the core's ability `Flow`. Branches,
conditions, assignments and actions between two suspension points are ordinary Rust statements
generated from the graph. A loop with no suspension point is a compile error (it would freeze a
frame); the per-advance step budget stays as a second guard. Texts, segments, speakers and every other datum of a dialogue live in `&'static` tables: data only, no
control flow. The generated `match` holds only transitions between suspension points, so a dialogue
of several hundred lines with many branches keeps `rustc` time small in Debug (to be measured with a
long dialogue when the generator exists, against the warm-compile budget).

Calling another dialogue pushes a
`(dialogue, state)` frame on a bounded stack and dispatches through a generated `match` over
dialogue ids (the "static local dispatcher" the canon allows).

### Runtime types (in the library, not generated)

- `DialogueSession`: participants (a small fixed set of typed roles), the current state id, the
  bounded call stack, local variables, a bounded history ring, the visited bit set per dialogue.
- `Prompt`: `Line {speaker, portrait, text segments, voice}`, `Choices {options}`, `Wait(seconds)`,
  `WaitEvent(tag)`, `Input {variable}`.
- `Option`: text, `ChoiceState { Hidden, Enabled, Disabled }` and an optional disabled line (F17).
- `Input`: `Continue`, `Choose(index)`, `Text(value)`, `Cancel`.
- Text is a list of typed segments (plain, variable slot, pause, speed, effect, glossary link)
  written by the compiler; presentation maps them to its own rich text (phase 8). The core never parses a
  string.
- Variables are typed (`bool`, `i64`, `f64`, enum) with three scopes: session, persistent (saved),
  and read-only views of GAS, inventory and quests through `NarrativeReadView`.
- Actions are typed commands and go through the other systems' gates: send a gameplay event, add or
  remove a tag, give or take items, start or advance a quest, play a cue. An ability is only ever
  asked to activate, never run.
- Output for presentation is `PresentationCommand`s (show line, background, voice, cue) in a bounded
  queue that presentation drains (phase 8); with no audio core in the canon, nothing plays them yet.

### Network and persistence

The server owns the session; a client receives the prompt, with server-only options removed, and
answers by index. Snapshot: persistent variables, visited bits, history, and for a running session
its state id, stack and local variables, tagged with the dialogue's content hash: a snapshot of a
dialogue that changed since is refused with a typed error rather than resumed in the wrong place.

### Tests

`dialogue_is_a_generated_state_machine` (no table interpreter in the crate),
`loop_without_pause_is_a_compile_error`, `choices_hide_disable_and_enable`,
`call_returns_to_the_caller_and_stack_is_bounded`, `actions_respect_the_gates` (a dialogue cannot
skip a cooldown or a cost), `two_sessions_do_not_share_state`, `history_ring_is_bounded`,
`visited_marks_survive_snapshot`, `changed_dialogue_refuses_old_snapshot`,
`server_filters_options_for_the_client`.

## 7. Integrated scenario, corrected

The ADR's end-to-end scenario stays, with these changes: step 6 compares canonical readings (F21);
step 4 is one turn-in transaction (consume ore, check space, give sword, mark completed); step 5
checks that unequip restores attributes, tags and abilities by reading, with another buff active the
whole time. It runs as Rust tests with no engine, zero allocation after warm-up. Running it in an
exported game belongs to the visual integration of phase 8.

## 8. Order of work

1. Snapshot crate and the changes `gas_core` needs (section 9), after the GAS port closes.
2. `inventory_core` without GAS, then its GAS module.
3. `quest_core` without inventory or GAS, then each module.
4. `dialogue_core` runtime in Rust. The compiler part (state machine generation) and the editor
   graph belong to phase 8.
5. The integrated scenario of section 7, in Rust tests.

Each step ends with its tests passing, `cargo lint` and the format check, one entry in
`docs/Editor_Retest.md`, and a port-style map of what upstream feature went where, including what
was left out on purpose: GLoot's editor and UI controls; Dialogic's styles, layouts, layered
portrait scenes and settings panel (presentation, phase 8); QuestSystem's translation plugin
(texts are `LocKey`s).

## 9. Changes this needs in existing code

- `gas_core`: an `origin` field on `EventData` (F5); a capacity reading for an entity (abilities,
  effects, modifiers and tags still free) for the equip and reward preflights; state persistence
  that skips item-sourced grants and effects (F21) and can write and read the byte snapshot.
- `crates/compiler`: a document kind and generator for dialogues; constants for table row ids.
- `crates/visual`, `crates/editor`: the dialogue graph, its diagnostics, and tables for items and
  quests as ordinary Data Tables.
- Canon: a chapter for the three cores and a place in the roadmap; the "excluded" row for the
  bridges stays true for GAS_Core.

Status: `EventData::origin` and the capacity reading (`World::room`) are in. Since 2026-12-23 `gas_core`
writes and reads its own byte record (`World::save`/`restore`, through `snapshot`) and leaves out what
worn items give (`Equipment::derived`); see "Save and load" in `GAS_Core_API.md`.

## 10. Decisions for the owner

1. Approve the line of dependencies and feature gates (section 3) over the ADR's optional ports.
2. Approve the `snapshot` crate.
3. Approve F1: dialogues as generated state machines, not tables.
4. Approve the canon amendment (a chapter and a roadmap place after the GAS visual integration).
5. Whether `World_Core`, `Sound_Core` and `AI_Core` are to be modelled next (the ADR assumes them).

## 11. Not verified

- The ADR's `ADR-004` and the file it cites are not in the repository, so nothing here depends on
  them.
- Upstream was read at the three revisions above, by signature and by the modules that matter to
  the model; features not listed in the ADR may exist in modules not read (Dialogic's `Settings`,
  `Save`, `Style`, `Background` were identified, not read in depth).
- Costs (cycles, allocations) are targets until each core has its own measurements.

## 12. Owner decisions (2026-12-20)

Approved by the owner: decisions 1 to 4 of section 10 as written.

- Decision 5: `World_Core`, `Sound_Core` and `AI_Core` are future work. Nothing is done about them
  now; until they exist regions are tag events and audio is a presentation command.
- `EventData::origin` (F5) is added when `quest_core` starts, not before. Approved.
- Order: `inventory_core`, `quest_core`, `dialogue_core`. Approved. Runtimes follow the close of
  the GAS port.
- Pure Rust for the cores: no Godot tests, no harness, no Godot adapter. Their visual integration
  happens in phase 8 together with the GAS port. (Owner correction.)
- Dependencies (2026-12-20, owner "Sí, autorizo"): the library the editor generates may link the
  cores by path (`gas_core`, `gas_godot`, `rpg_godot` and what they bring) so that one library is
  the game's library with one world. Not executed when approved (done since, see "Status after the
  owner's authorization"): it waited for quests and for abilities and effects to be authorable,
  because a generated-only game cannot install content it cannot author.
  Items are authorable now (table of the structure `Item`, written by `Build > Write Game Content…`).

## 12. Phase 8 sequence for the three cores (finding of 2026-12-20)

What was verified: a graph authored in the editor drives the cores through the native members of `ItemBag`, `QuestJournal` and
`DialogueRunner` (the catalog lists them; a compiled graph ran them in Godot 4.8).

Finding that orders the rest: the editor's compiled library (`frameworks_generated`) and a game's own library (`action_sample`) are two
libraries of the engine. `rpg_godot::install`, the `World` of GAS and the dialogue `Library` are statics of the library that links them, so
generated code can reach them only through the engine (by name), never as Rust values. Anything the compiler generates for the cores
(item and quest tables, `Content`, dialogue state machines, GAS declarations authored from graphs) therefore needs one library that links
`gas_godot`, `rpg_godot` and the cores **and** holds the generated source: the game's single library of canon 6.7. Order of work:

1. Builder: let the generated library depend on the framework cores a document uses and call `install` for the content it generated
   (this is the "GAS link into generated library" leftover; no second runtime, the same crates the sample links today).
2. Tables: item prototypes and quest definitions as `Table` contents (rows of structures), compiled to the `Catalog`, `Book`, `Rewards`
   and `Content` that `examples/action_sample/src/rpg.rs` writes by hand today. The sample then drops its hand-written copy.
3. Dialogue as a content kind (`Held::Dialogue`, beside `Table` and `Timeline`: model, record, authoring action, diagnostics), compiled
   to `Script` state machines with `&'static` text tables (the shape of `town.rs`) and a `Talk` list; it needs no new graph nodes, since a
   graph starts it with `DialogueRunner.start_dialogue(name)`.
4. GAS declarations authored from graphs, then the GAS_Core Browser over the declarations the documents hold.

Each step is verified by driving the editor and an exported game, as the canon asks.

### Status of that sequence (2026-12-20)

- Step 2 done: item and quest tables compile to `catalog()` and `book()` (`compiler::items`, `compiler::quests`); the sample drops its hand copy.
- Step 3 done: the Smith and the Greeter are authored in the editor; persistent variables, waits, event waits, Call/Return and rich-text marks are implemented (later sections).
- Step 4, declarations: attributes, tags, effects and changes are tables (`compiler::gas`), written with the rest by `compiler::content`; `Tools > GAS_Core Browser…` lists them (`compiler::browse`). Abilities stay code: a compiled-graph ability would need its own design, without a declarative VM.
- Step 1 (linking the cores into the editor-generated library) was, at that point, **not done and blocked on a design decision** (done since, see below), not on code: the store (`crates/builder/src/store*`) hashes every input into the generation identity and allows only `Cargo.toml` and `src/*.rs`, and `approved.lock` is sealed. Path dependencies on `gas_core`, `gas_godot`, `rpg_godot` and the three cores (they have no registry dependency besides `godot`, so the registry part of the lock stays as is) need three answers from the owner: where the core sources live for an installed editor (a `cores/` folder shipped beside it, or embedded in the binary), how their bytes enter the generation identity, and how the lock lists path packages. Until then the sample (a workspace member) is the game library that links them, and the export gate proves it.

#### Linking the cores into the generated library: what was found (2026-12-20)

Reading `compiler::compile`, `builder::store` and the sample showed the work is larger than packaging, which is why it stopped short of a guess:

- Packaging alone is feasible: the cores have no registry dependency besides `godot`; they could be laid out as `cores/<name>/` inside the fixed crate directory of each profile (so Cargo caches them), with `compiler::Generated` carrying them in a field of its own, a second sealed lock for crates that use them, `Store::write`/`ours` accepting the folder, and the cores' bytes in `Generated::identity`. A build script in `compiler` would list their files (no new dependency).
- The game side is the real gap. `examples/action_sample/src/rpg.rs` and `rules.rs` are host glue that a sealed generated crate (only `Cargo.toml` and `src/*.rs` written by the compiler) cannot receive from the author: the bag rules (grid, capacity, `max_items`), the wearable slots, the quest rewards (items given, effects applied), the names of events and levels the game raises, the abilities and the world. Until those are data the author can edit in the editor (like items and quests are), a generated library that links the cores could not build a `Content` on its own.
- Recommended order, each step verified in the editor and an export: (1) tables for bag rules, slots and rewards; (2) the packaging above, conditional on the document having game content; (3) graph-authored abilities, designed against `gas_core::world::Ability` without a declarative VM.

### Status after the owner's authorization (2026-12-20)

- **Linked.** A document that holds the tables of items, quests and a bag now makes the editor-generated library link the cores: `compiler::link` adds `src/content.rs` (the content, `install()` and `forget()` registered by the library's own entry point) and the cores as `Generated::cores` (`cores/<name>/Cargo.toml` flattened of workspace inheritance by `compiler/build.rs`, plus their `src/**/*.rs`). The generation identity hashes them. The builder (`store/layout.rs`) admits only those paths, writes them in the one crate directory of the profile and uses a second sealed lock (`environment/approved_cores.lock`): it differs from `approved.lock` only by the path packages, the registry holds the same crates. A crate that gains or loses the cores gets its lock put right; any other lock is still refused and set aside.
- **Host rules are tables** (`+ New game rule tables`): Bag, Slot, Ability, Kit, Reward, Event, Level, written by `compiler::host` and `compiler::abilities`. An ability is a row that pays an attribute cost, applies an effect to its owner or to the target of the event, plays cues and starts a cooldown in seconds (`Cooldown`) or in turns (`CooldownTurns`); it is one generated type implementing the core's `Ability` trait, not a program a runtime reads. Creating the tables adds only the missing ones.
- Still code at that point (the sample's `rpg.rs`): the abilities a dialogue may ask for, the tags its checks use. Since done: `rpg.rs` is gone and the sample's declarations and content, those abilities included, are generated from `smith.fwdoc` (`examples/action_sample/generated/content.rs`; `src/extra.rs` holds what it writes by hand). Abilities that need real logic: a graph that listens to the component's signals and answers with its methods (decided and proven in `docs/Editor_Retest.md`, "Abilities with logic of their own"); no declarative ability language.
- Dialogues now have persistent counters (`{#n}`), waits, event waits, calls between dialogues and marks in lines (`{pause}`, `{speed}`, `{effect}`, `{glossary}`), all authored in the editor; every signal of the three cores is heard by the sample through `Object.connect`.

- Status 2026-12-21: persistent counters, waits, event waits, calls between dialogues (by identity), marks in lines, the listener signals and every member of the three cores called from the sample game are done and recorded in `docs/Editor_Retest.md`. What remains is what the plan names as future: World, Sound and AI cores.

- Status 2026-12-22: the linked cores (`compiler/build.rs`) now include `states_core` and `states_godot`, added with States_Core, which is outside this plan.

- Status 2026-12-23: a graph exchanges several items at once through `ItemBag.can_exchange_bundle` and `ItemBag.exchange_bundle`, each taking the names and the counts of what is taken and of what is given, paired by position. Both go to the one atomic `Inventory::exchange`; the preview reserves nothing and the commit judges the whole bundle again, and `items_changed` is told once. They answer 0 or why the bag was left as it was: 1 not ready, 2 names and counts differ in length, 3 both sides empty, 4 more than 64 lines on a side, 5 a count of zero or less or past `u32`, 6 unknown item, 7 no such item, 8 incompatible, 9 no room, 10 bad place, 11 too heavy, 12 full, 13 no grid, 14 not enough, 15 bad record. An unknown name is also reported as an error, as for the other methods. Lines of one item are taken together; a need takes units of an item without choosing their state, and an offer has the state the catalog starts with. This is one bag only: no trade between bags, no money, no transaction with quests or effects.
