# Visual editor: source audit, interaction specification and rendering decision

Date: 2026-12-15. Frameworks baseline: [b305479](https://github.com/Malinicity/Frameworks/commit/b305479e7533fb3409f4ce1efcb06334cf5be923); [CI 49597883949](https://github.com/Malinicity/Frameworks/actions/runs/49597883949) passed on Windows x86_64, Godot 4.8 API/runtime and Rust 1.100.1, including breakpoint and four independent exports. GUI NOT_RUN. This is a source-based forensic investigation and proposed design, not interactive UX certification, an implementation of the editor, a benchmark result, or a claim of parity. Canon chapters 8–14 and 20 remain normative. No upstream code, icons, stylesheets or assets are incorporated.

**Current status (note added 2026-12-21, updated 2026-12-23):** historical source audit and design proposal; the findings and dated statements are kept as written. The editor and compiler have been implemented since, and hosted CI is now suspended, so the CI run cited above is historical. Games are Rust only and the editor is a standalone program that never connects to an open Godot editor. It now starts at a welcome hub that also adopts existing Godot projects, and state trees and spatial queries are authored in it; no row of §7 covers those two, and they are not the animation state machines of BP-18 or the behavior trees of BP-26. Current limits are in the [README](../README.md) and dated evidence in [Editor_Retest.md](Editor_Retest.md). No parity is claimed. On 2026-12-24 the rows of BP-18 to BP-23 were brought up to the specialized editors, the debugger and the extension manifests; their trials on screen are pending, paused by the owner.

**Owner update (2026-12-15):** Iced 0.14.0 selected; Rust-first game authoring and dark-only premium workspace. Prior GraphEdit recommendation superseded. Source findings and issue-derived cases remain unchanged. See [editor design](editor-design.md).

**Owner update (2026-12-17):** the AOT compiler emits native Rust only (canon 1.1). The GDScript emission, exports and breakpoint cited as evidence here belong to the native boundary experiments; the statements below that prescribe compiler work have been brought to that decision.

## 1. Frozen references and evidence quality

| Reference | Observed version and provenance | Scope |
|---|---|---|
| Unreal Engine | [5.9 release](https://www.unrealengine.com/news/unreal-engine-5-9-is-now-available), 2026-12-10; public release source [3eff67728f3af055923319b71972e86b39cc77bd](https://github.com/UnrealEngine/UnrealEngine/tree/3eff67728f3af055923319b71972e86b39cc77bd); [Build.version](https://github.com/UnrealEngine/UnrealEngine/blob/3eff67728f3af055923319b71972e86b39cc77bd/Engine/Build/Build.version) says 5.9.0 | Source and official 5.9 documentation. Source revision is not a verified installed binary changelist. |
| Orchestrator stable | [v2.5.stable](https://github.com/CraterCrash/godot-orchestrator/releases/tag/v2.5.stable), 2026-07-04; prior 2.5 branch reference 92d72754989e5367a470b29718b46c2d6ed12033 | Stable historical baseline for Godot 4.7; not the supported 4.8 target. |
| Orchestrator active development | [2.6 main](https://github.com/CraterCrash/godot-orchestrator/tree/311b31080523172f09e7e12b0a2957a994cfe9a0), 951 blobs | README compatibility table assigns 4.8 to this development branch. Inspect this revision; no production stability or interactive equivalence claim. |
| Godot | [4.8-stable](https://github.com/godotengine/godot/tree/4.8-stable), 2026-12-10; Frameworks already runs native API 4.8 | Source and versioned API docs; no change of target. |
| Iced | [0.14.0](https://github.com/iced-rs/iced/releases/tag/0.14.0), 2025-12-07; current online docs may describe 0.15.0-dev | Selected stable UI framework. |
| wgpu | [31.0.1](https://github.com/gfx-rs/wgpu/releases/tag/v31.0.1), 2026-12-05 | Standalone GPU API candidate, not a UI toolkit. |
| egui | [0.38.1](https://github.com/emilk/egui/releases/tag/0.38.1), 2026-12-15 | Immediate-mode UI alternative. |
| Slint | [1.19.1](https://github.com/slint-ui/slint/releases/tag/v1.19.1), 2026-11-24 | Declarative UI alternative, license review required for distribution. |

Source review is targeted: inspected concrete editor/schema/compiler paths, Orchestrator graph/clipboard/actions/debug/runtime paths, and Godot GraphEdit implementation. File lengths below are approximate physical lines including comments and whitespace, not complexity metrics. The complete UE catalog, installed plugins and specialized editors are not enumerated here; inventory must be expanded using the installed reference and actual Godot API before design acceptance. Issues are observations/reports, not bugs reproduced in Frameworks. No benchmark numbers are invented.

## 2. Blueprint 5.9: architecture forensic findings

| Source at frozen revision | Observed responsibility | Frameworks design requirement |
|---|---|---|
| [SGraphPanel.cpp](https://github.com/UnrealEngine/UnrealEngine/blob/3eff67728f3af055923319b71972e86b39cc77bd/Engine/Source/Editor/GraphEditor/Private/SGraphPanel.cpp#L184) (~2,863 lines), paint 184, connection policy 528, culling 578, context menu 1882, update 2454 | Slate presentation, culling/visible children, edge drawing policy, selection/input, node view creation | Canvas projects document and interaction state; no language decisions. Separate geometry, picking and visual style; offscreen culling and LOD candidates. |
| [SGraphNode.cpp](https://github.com/UnrealEngine/UnrealEngine/blob/3eff67728f3af055923319b71972e86b39cc77bd/Engine/Source/Editor/GraphEditor/Private/SGraphNode.cpp#L848) (~2,006 lines), title LOD 944, pin widgets 1239, pin addition 1267 | Node composition, title/icons, editable controls, dynamic pin views, zoom-dependent detail | Node categories share visual grammar and stable semantic IDs. LOD must preserve geometry and links while hiding detail. |
| [SGraphPin.cpp](https://github.com/UnrealEngine/UnrealEngine/blob/3eff67728f3af055923319b71972e86b39cc77bd/Engine/Source/Editor/GraphEditor/Private/SGraphPin.cpp#L426) (~1,682 lines), drag 624, release/transaction 647–659, schema call 853 | Pin interaction, default widgets and transactional link creation | Pin views are projections; delegate admission to typed schema. User gets feedback before mutation. |
| [EdGraphSchema_K2.cpp](https://github.com/UnrealEngine/UnrealEngine/blob/3eff67728f3af055923319b71972e86b39cc77bd/Engine/Source/Editor/BlueprintGraph/Private/EdGraphSchema_K2.cpp#L2175) (~8,258 lines), compatibility 4083, conversion 2885, reroute 7633 | Connection rejection, cardinality replacement, promotion, conversion, orphan pins and type compatibility | One pure connection planner for UI/CLI/MCP. Explicit outcomes: reject, connect, replace, specialize/promote, insert converter. Converter plus edges atomic. |
| [BlueprintEditor.cpp](https://github.com/UnrealEngine/UnrealEngine/blob/3eff67728f3af055923319b71972e86b39cc77bd/Engine/Source/Editor/Kismet/Private/BlueprintEditor.cpp#L4005) (~11,207 lines), undo/redo 4005–4016, context menu 4137, compile 4293, jump 4751, promote 4877, split/recombine 5075–5110 | Workspace orchestration, commands, editor history, selection, compile and refactoring | Shared application use cases; no 11k-line coordinator, no mutation from view widgets. Selection and search are not semantic history. |
| [KismetCompiler.cpp](https://github.com/UnrealEngine/UnrealEngine/blob/3eff67728f3af055923319b71972e86b39cc77bd/Engine/Source/Editor/KismetCompiler/Private/KismetCompiler.cpp#L2711) (~6,057 lines), class members 1237, precompile 2223, statement/breakpoint mapping 2730–2757, expansion 3831, validation 4590, class/function compilation 4750/4957 | Staged compilation, expansion, validation, statement lowering and debug provenance | Preserve node/pin origin through lowering. The Frameworks backend emits Rust source for Cargo and rustc, not Kismet bytecode; no equivalent of its VM is needed. |

This architecture, rather than visual imitation, is the reference. Blueprint's editor is a programming environment: graph, class/members, details, context-sensitive action discovery, compiler diagnostics, debugging, search, assets and navigation. Its engine types and runtime semantics do not transfer verbatim to Godot. See [UI reference](https://dev.epicgames.com/documentation/en-us/unreal-engine/user-interface-reference-for-the-blueprints-visual-scripting-editor-in-unreal-engine), [graph interaction](https://dev.epicgames.com/documentation/en-us/unreal-engine/graph-editor-for-the-blueprints-visual-scripting-editor-in-unreal-engine), [shortcuts](https://dev.epicgames.com/documentation/en-us/unreal-engine/blueprint-editor-cheat-sheet-in-unreal-engine), [foundations](https://dev.epicgames.com/documentation/en-us/unreal-engine/blueprint-foundations), [compiler](https://dev.epicgames.com/documentation/en-us/unreal-engine/compiler-overview-for-blueprints-visual-scripting-in-unreal-engine), [debugging](https://dev.epicgames.com/documentation/en-us/unreal-engine/blueprint-debugging-example-in-unreal-engine). The updated UE EULA does not alter the canon's prohibition on copying Epic code/assets.

## 3. Orchestrator 2.6: strengths, hazards and independent requirements

All line references in this section refer to the pinned development revision, not the stable release. The editor extends GraphEdit in [graph_panel.h:48](https://github.com/CraterCrash/godot-orchestrator/blob/311b31080523172f09e7e12b0a2957a994cfe9a0/src/editor/graph/graph_panel.h#L48). This is evidence that Godot's native UI can host a substantial visual scripting plugin, not proof that it meets our quality or scale targets.

| Source / observation | Requirement, opportunity or risk |
|---|---|
| [graph_panel.cpp:132–169](https://github.com/CraterCrash/godot-orchestrator/blob/311b31080523172f09e7e12b0a2957a994cfe9a0/src/editor/graph/graph_panel.cpp#L132): resolve node name/port handles then link/unlink | Map engine indices to persistent PinId. Never store widget indices as semantic endpoints; after signature reconstruction, detect stale projection. |
| [217–240](https://github.com/CraterCrash/godot-orchestrator/blob/311b31080523172f09e7e12b0a2957a994cfe9a0/src/editor/graph/graph_panel.cpp#L217): optional exec-drag setting unlinks at drag start | Do not disconnect on preview. Escape, loss of capture, invalid drop and document close leave old edge/history unchanged. This is a source-identified risk, not a reproduced cancellation defect. |
| [338–352](https://github.com/CraterCrash/godot-orchestrator/blob/311b31080523172f09e7e12b0a2957a994cfe9a0/src/editor/graph/graph_panel.cpp#L338), [610–635](https://github.com/CraterCrash/godot-orchestrator/blob/311b31080523172f09e7e12b0a2957a994cfe9a0/src/editor/graph/graph_panel.cpp#L610): movement callback updates stored layout, defers lane planning until movement ends | Good optimization lesson: schedule expensive routing at commit. Our drag is transient until one revision/history entry; no model updates for individual mouse motion. |
| [graph_clipboard.cpp:853–1024](https://github.com/CraterCrash/godot-orchestrator/blob/311b31080523172f09e7e12b0a2957a994cfe9a0/src/editor/graph/graph_clipboard.cpp#L853): dependency paste, conflict decisions, remapping, skipped items, import | Preserve useful dependency-aware clipboard semantics; preflight complete write set and explicit omission choices before commit. Existing source demonstrates multiple stages and skipped items, not an independently proven all-or-nothing rollback. |
| [port_rule.cpp:29–176](https://github.com/CraterCrash/godot-orchestrator/blob/311b31080523172f09e7e12b0a2957a994cfe9a0/src/editor/actions/rules/port_rule.cpp#L29): context from types, hierarchy, variants, promotion | Index descriptor metadata once per catalog version; filter by graph context, direction/type, authority, visibility and actual lowering availability; use same planner for selection and commit. |
| [graph_pin.cpp:216](https://github.com/CraterCrash/godot-orchestrator/blob/311b31080523172f09e7e12b0a2957a994cfe9a0/src/editor/graph/graph_pin.cpp#L216), typed pin controls and tooltips | Use native text/number/enum/resource controls with semantic editing and validation; no generic variant field for all pins. |
| [graph_panel.cpp:2292–2490](https://github.com/CraterCrash/godot-orchestrator/blob/311b31080523172f09e7e12b0a2957a994cfe9a0/src/editor/graph/graph_panel.cpp#L2292), [graph_connection_line_style.cpp](https://github.com/CraterCrash/godot-orchestrator/blob/311b31080523172f09e7e12b0a2957a994cfe9a0/src/editor/graph/graph_connection_line_style.cpp): shared wire lane planning and custom shape | Maintain stable edge identity, readable parallel wires, selection and picking in screen coordinates. Do not globally reroute on pointer motion; avoid changing semantics through layout. |
| [script_debugger_plugin.cpp:42–120](https://github.com/CraterCrash/godot-orchestrator/blob/311b31080523172f09e7e12b0a2957a994cfe9a0/src/editor/debugger/script_debugger_plugin.cpp#L42): editor sessions, breakpoint set/continue/step, line offset | Key debug state by session/run/build/instance; line convention at adapter; stale mapping visible. Frameworks already proved native breakpoint at generated.gd:4, not full debugger. |
| [script_vm.cpp:543](https://github.com/CraterCrash/godot-orchestrator/blob/311b31080523172f09e7e12b0a2957a994cfe9a0/src/script/script_vm.cpp#L543): OScript call frame, opcode dispatch, native profiling; 4,092 lines | Do not port custom runtime, bytecode, parser or script language. Compile to native code with Cargo and rustc. Compare output with equivalent handwritten Rust. |

Additional size context: graph_panel.cpp 4,451 lines, graph_clipboard.cpp 1,096, graph_pin.cpp 571. These files combine responsibilities that Frameworks will separate by ownership, not by arbitrary fragmentation. The 450-line cap applies to our production code only.

### Upstream issue-derived acceptance scenarios

Status retrieved 2026-12-15. These are upstream reports and proposed Frameworks cases, not evidence that our implementation has passed or failed them.

| Issue | Status | Scenario |
|---|---|---|
| [1864](https://github.com/CraterCrash/godot-orchestrator/issues/1864) shutdown | Open | Close editor, runtime and exported process after native callbacks; nonzero exit always fails. Existing Frameworks CI covers its minimum boundary. |
| [1867](https://github.com/CraterCrash/godot-orchestrator/issues/1867) inheritance | Closed | Extend class_name and file-based custom script; override, instantiate and call via handwritten GDScript. |
| [1935](https://github.com/CraterCrash/godot-orchestrator/issues/1935) constructor | Open | Typed constructor with arguments, no-arg and invalid arity; GDScript new and inherited init. |
| [1944](https://github.com/CraterCrash/godot-orchestrator/issues/1944) scope | Open | Array element output used across branches; definite assignment, missing symbol and legitimate lexical scope. |
| [1933](https://github.com/CraterCrash/godot-orchestrator/issues/1933) detach selection | Open | Multi-select frame children, detach all in one undoable transaction. |
| [1934](https://github.com/CraterCrash/godot-orchestrator/issues/1934) nested frame | Open | Move child between nested frames; deepest explicit membership, cycle refusal, no double translation. |
| [1931](https://github.com/CraterCrash/godot-orchestrator/issues/1931) high-contrast dark theme | Open | Comment readable on default high-contrast dark theme at every supported scale, not requiring manual recolor. |
| [1932](https://github.com/CraterCrash/godot-orchestrator/issues/1932) snap | Open | Reopen tab/project, preserve personal grid preference without semantic dirty state. |
| [1900](https://github.com/CraterCrash/godot-orchestrator/issues/1900) VM cost | Open | Compare calls, casts, allocations and instance creation of compiled graphs against handwritten Rust, avoid custom VM. |
| [1713](https://github.com/CraterCrash/godot-orchestrator/issues/1713) reroute shape | Open | Insert reroute on straight wire without geometry drift or semantic change. |

## 4. Revised rendering and UI decision

Owner selected [Iced 0.14.0](https://github.com/iced-rs/iced/releases/tag/0.14.0), latest stable as of 2026-12-15. Its [Cargo manifest](https://github.com/iced-rs/iced/blob/0.14.0/Cargo.toml) declares MIT, Rust 1.88, wgpu 27.0, canvas and advanced widget features. Actual Frameworks build, dependencies and GUI compatibility unverified.

| Candidate | Decision |
|---|---|
| Iced desktop workspace + Godot 4.8 bridge | Selected toolkit; recommended independent process, integration proof pending |
| Iced Canvas / custom widget | One production canvas |
| Iced-supported GPU specialization | Only after profiling |
| Godot GraphEdit/Control | Research reference only |
| Independent wgpu, egui, Slint | Not selected |

Retain GraphEdit evidence: [issue 123550](https://github.com/godotengine/godot/issues/123550) reports repeated zoom updates on 4.7.1, [PR 125214](https://github.com/godotengine/godot/pull/125214) unmerged at inspection. Godot 4.8 source contains relevant paths; no measured Frameworks performance. Avoid repeated layout, tessellation and full graph traversal on pointer movement in Iced. Iced [accessibility issue 552](https://github.com/iced-rs/iced/issues/552) remains open; prove actual screen-reader support, keyboard navigation and contrast. Do not claim built-in full accessibility. No standalone wgpu 31 dependency or foreign-window embedding. See [editor design](editor-design.md).

## 5. Product architecture and contracts

One authoritative document, one history, one type/schema/catalog authority. Pure Rust domain and application depend on no Godot classes, window objects, Variant, GUI IDs or renderer handles. Iced owns widgets, theme and window lifecycle; Godot adapter owns native objects and callbacks. UI is a projection, not a second graph.

```mermaid
flowchart TD
    U[Iced workspace and graph canvas] --> I[Typed intent and gesture session]
    I --> A[Application preflight and transaction]
    A --> D[Pure Rust document and semantic contracts]
    A --> H[History and revision receipt]
    D --> S[Immutable snapshot]
    S --> V[View projection and diagnostics]
    V --> U
    S --> C[AOT compiler]
    C --> G[Native GDExtension and source map]
    G --> R[Godot runtime and debugger]
    R --> V
```

This is logical data flow, not a proposal to create nine crates. Existing visual and godot crates suffice until a consuming boundary justifies a split. UI observes published snapshots; reentrant signal handlers cannot hold a mutable domain borrow across callbacks. No global mutable event bus. Geometry and rendering can cache derived values, never change document identity. Runtime only loads generated script and required native services.

Minimum model follows canon 12.1: GraphDocument, GraphId, NodeId, PinId, EdgeId, SymbolId, NodeDefinitionId/version; separate layout and semantic state, document/session/revision and catalog generation. Pin direction, role, type, cardinality, default, optionality and orphan status are distinct. Immutable outward snapshots and semantic newtypes; stable endpoint identity after port reordering. Document can be structurally valid yet noncompilable. All typed edits use preflight, explicit plan, commit, receipt and history. Failed compile does not mutate accepted graph. Save is separate from command; dirty by content comparison. Camera, hover, selection, tooltips, transient search and drag previews are workspace state. Undo/redo advance revisions, not time travel over stale callbacks. Dynamic pin migration is explicit.

Connection planner contract: direction, graph context, same-node constraints, output and input cardinality, assignability, symbol scope, conversion policy, cycles and control/data rules. Distinguish legal control loops from invalid unresolvable data cycles. Multiple outputs and fan-out do not imply simultaneous execution. Explicit evaluation, side effects and conversion. On release revalidate identity/revision; replacement or converter insertion and rewiring publish one transaction. Esc/capture loss cancels. Keyboard uses same planner, not a separate edit implementation.

AOT constraints: the only backend is Rust source built by Cargo and rustc into a GDExtension (canon 1.1). Blueprint no-exec is not automatically referentially pure; preserve demand evaluation and mutable state reads. Macro expansion keeps hygienic identity and provenance. Rust and Godot differ from Blueprint, and from each other, in generics, interfaces, value/reference/collection semantics, latent actions, visibility and overloads. Resolve statically or use explicit typed adapters with behavioral tests; unsupported cases block compilation, never emit Variant as a silent universal substitute. Waits lower to compiled continuations with cancellation/owner guards and defined terminal outcomes; no custom per-frame graph VM. Deterministic source, source maps with node/pin/expansion origin and debug run/build identity. No automatic reverse parsing of edited generated code. See canon 12–13 for language contracts and [the compiler semantics decision record](Compiler_Semantics_ADR.md).

Persistence candidates: deterministic line-oriented declarative text with schema and canonical stable ordering (e.g. a constrained TOML-style document), or purpose-built text records; Godot resources may be integration references, not domain authority. Evaluate with actual fixture roundtrip, Unicode/path escaping, unknown descriptor preservation, version migration, deterministic merge/diff, external edit conflict and interrupted atomic save. Do not choose a parser or format until evidence and approval; no runtime JSON configuration, no copied OScript format. Do not serialize ephemeral UI state into shared semantic content.

## 6. Revised professional experience

Dark-only original premium desktop workspace, neutral graphite/carbon, warm accents, precise typography and restraint. No corporate blue, high-contrast dark theme or copied Apple assets. [Editor design](editor-design.md) defines tokens, layout, menus, real command availability, canvas states and first functional vertical. A visual reference is not functional evidence. Prior UX/semantic/accessibility requirements remain, with dark high contrast instead of a high-contrast dark theme.

## 7. Behavioral parity with Unreal Engine 5.9

**Reference.** Public documentation of Unreal Engine 5.9, read on 2026-12-19. No
build of the engine was installed or pinned here, so nothing below was compared
by running Unreal. The owner approved this reference on 2026-12-19. A *verified*
row states what Frameworks does; no row was compared by running both.

| Key | Page (`dev.epicgames.com/documentation/en-us/unreal-engine/…`) | Read |
|---|---|---|
| FC | `flow-control-in-unreal-engine` | whole |
| FN | `functions-in-unreal-engine` | whole; nothing on locals, overrides, replication |
| VA | `blueprint-variables-in-unreal-engine` | whole |
| MA | `macros-in-unreal-engine` | whole |
| IN | `blueprint-interface-in-unreal-engine` | whole |
| EV | `events-in-unreal-engine` | whole; nothing on the replication of custom events |
| ED | `event-dispatchers-in-unreal-engine` | whole |
| CS | `construction-script-in-unreal-engine` | whole |
| CO | `blueprint-communication-usage-in-unreal-engine` | whole |
| NO | `nodes-in-unreal-engine` | whole; nothing on latent nodes, reroutes, wildcards |
| TY | `types-of-blueprints-in-unreal-engine` | whole |
| TL | `timelines-in-unreal-engine` | whole; nothing on the pins of the node |
| DB | `blueprint-debugger-in-unreal-engine` | whole |
| ME | `menu-for-the-blueprints-visual-scripting-editor-in-unreal-engine` | whole |
| DT | `data-driven-gameplay-elements-in-unreal-engine` | whole |
| — | `timeline-nodes-…`, `replicating-functions-in-blueprints-…` | the pages came empty |

**Not inspected**: widget designer (UMG), Animation Blueprint, Behavior Trees,
Niagara, Control Rig, PCG, material graphs, editor utility widgets, the level
editor, Sequencer, physics assets, the exact list of nodes of a pinned build,
and everything of plugins. Where a row rests on general knowledge of Unreal and
on no page above, its source says *not documented here*.

**States** are those of the canon: *pending*, *blocked*, *implemented without
evidence*, *verified*, *accepted difference* (accepted by the owner in
`docs/General_Language.md` §2). Only *verified* counts. Evidence is a test of
this repository; *engine* means it runs the generated library in Godot 4.8.

**Cost** counts what the author does from an open graph: a menu choice, a click,
a drag or a typed value is one. It comes from the commands of the editor, not
from timed sessions; `=` says the pages read describe the same number, `·` that
they do not say.

### BP-01 to BP-04: classes, events, scenes, construction

| Row | Capability and variants (source) | Equivalent here | Scenario and evidence | State | Difference | Cost |
|---|---|---|---|---|---|---|
| BP-01 | Class from a class of the engine (TY) | a class whose base is any class of Godot | A, F; engine `members::a_class_answers…` | verified | none | 3 · |
| BP-01 | Class from another visual class; parent call, abstract, inherited values (TY) | inheritance in one or several documents, `Parent` | F; engine `heirs::a_class_is_what_it_inherits…` | verified | in Godot both are siblings under the same engine class | 2 · |
| BP-01 | `is` between visual classes seen from GDScript (not documented here) | `is_only`/`Is a` in graphs | — | accepted difference | §2, decision 2 | — |
| BP-01 | Data-only class (TY) | class of `Resource`; values by instance | F; engine `properties::godot_shows…` | verified | edited in the Inspector of Godot | · |
| BP-01 | Reparent (ME) | the base in the Inspector, with what is lost shown first | `classes::reparenting_away_releases…` | verified | none | 2 = |
| BP-02 | Begin, end, tick (EV) | `_ready`, `_exit_tree`, `_process`, `_physics_process` and every virtual method of the engine | A, G; engine `members::`, `player::` | verified | names of Godot | 3 = |
| BP-02 | Overlap, hit (EV) | signals of areas and bodies with a handler | B; engine `projectile::a_projectile_hits_once…` | verified | a hit of a body comes from `move_and_slide` | 3 = |
| BP-02 | Damage events, HUD draw, level reset (EV) | a function or a signal of the author | B | accepted difference | Godot has no damage system | · |
| BP-02 | Custom events (EV) | functions and signals | E; engine `flow::` | verified | an event that gives nothing is a function | 2 = |
| BP-02 | Input (not documented here) | actions of the project, chosen from a list | A; engine `player::` | verified | actions are made in Godot | 3 · |
| BP-02 | Events of GAS | — | — | pending | later delivery | — |
| BP-03 | Level Blueprint (TY) | a class on the root of the scene | B, F; `assets::` | verified | Godot has no graph of a level | 2 · |
| BP-03 | Spawn with values, deferred, parent (VA, CO) | `Spawn` with its exported scene | B; engine `services::the_frequent_jobs…` | verified | values are set after making it and before it enters the tree | 3 = |
| BP-03 | Open level, wait until it loads (not documented here) | `get_tree`, then `change_scene_to_file`; its signal `scene_changed` tells when it is there | engine `travel::a_game_changes_its_scene_and_closes` | verified | names of Godot; outside of the tree it is a `Null` fault | 3 · |
| BP-04 | Construction script (CS) | the function `Construction` of a class of nodes | F; engine `construct::a_class_makes_itself…` | verified | runs once before `_ready`; what reaches the game is refused (FC0025) | 2 = |
| BP-04 | See it without playing (CS) | preview in a process and folder of its own, without the game's autoloads | engine, the same test | verified | not live in the viewport; engine classes only | 1 · |

### BP-05 to BP-10: variables, functions, macros, interfaces, dispatchers

| Row | Capability and variants (source) | Equivalent here | Scenario and evidence | State | Difference | Cost |
|---|---|---|---|---|---|---|
| BP-05 | Boolean, integers, float, name, string, text, vectors, transform, object (VA) | the same families; `i64`, `f64` | A, E; engine `numeric`, `player::` | verified | one width of integer and float; no byte | 2 = |
| BP-05 | Text for translation (VA) | `tr` and the translations of Godot, from the catalog | engine `interface::a_text_is_shown_in_the_language…` | verified | no type apart | 3 · |
| BP-05 | Instance editable, category, tooltip, range, multi line (VA) | exported property: hint, group, range, help | A, F; engine `properties::godot_shows…` | verified | the help is not shown in Godot (`register-docs` not authorized) | 2 = |
| BP-05 | Read only, private, protected (VA) | access and read only, checked when compiling | `interfaces::a_protected_member…`, `a_read_only…` | verified | none | 1 = |
| BP-05 | Changed default and existing instances (not documented here) | the instances that never differed follow it | F; engine `defaults::a_changed_default…` | verified | none | 1 · |
| BP-05 | Rename, retype or remove with saved instances (not documented here) | migration shown and allowed by the author | F; engine `with_engine::moved` | verified | none | 2 · |
| BP-05 | Expose to cinematics (VA) | an exported property is animated by `AnimationPlayer` | A; engine `properties::godot_shows…` | verified | Godot has no Sequencer | · |
| BP-05 | Deprecated, with a message (VA) | a variable or a function marked in the Inspector; every node that uses it is warned (FW0046) with the message, also from another document | `semantics::deprecation`, `declare::tests::deprecation` | verified | variables and functions, not whole classes | 2 · |
| BP-05 | 3D widget (VA) | the value is typed in the Inspector of Godot | — | accepted difference | Godot draws no handle for an exported value | — |
| BP-05 | Config variable (VA) | the setting of the project is read with `ProjectSettings.get_setting` | — | accepted difference | read by a node, not filled in by itself | — |
| BP-05 | SaveGame flag (VA) | a structure is saved whole | D | accepted difference | see BP-25 | · |
| BP-06 | Parameters, results, defaults, several results (FN) | the same | E; engine `flow::`, corpus | verified | no pass by reference | 3 = |
| BP-06 | Pure and not pure (FN) | the same; a pure one runs once for each arrival that needs it | corpus `a_producer_shared…` | verified | Unreal runs it once for each connected node | 1 = |
| BP-06 | Public, protected, private (FN) | the same | `classes::a_private_member…` | verified | none | 1 = |
| BP-06 | Locals, recursion (not documented here) | the same, with a limit of depth that faults | E; engine, both profiles | verified | 1,024 calls | 2 · |
| BP-06 | Library of functions (not documented here) | functions of a document without class, imported | engine `project::a_structure_a_macro…` | verified | none | 2 · |
| BP-06 | Static (not documented here) | static functions of a class | engine `promises::` | verified | none | 1 · |
| BP-06 | Functions that wait | a function may wait and give results | engine `flow::` | verified | Unreal allows no latent node in a function | 1 · |
| BP-06 | Overloads by number | one function for each name | — | accepted difference | §21.2 | — |
| BP-07 | Macro with many ways in and out, data only (MA) | the same | E; `macros::`, engine corpus | verified | none | 3 = |
| BP-07 | Macro library (MA, TY) | macros imported from a document | engine `project::` | verified | none | 2 = |
| BP-07 | Colour of the macro (MA) | every macro is amber | — | accepted difference | the canon fixes one colour for each family | · |
| BP-08 | Collapse, expand, turn into function or macro (NO) | the same | E; `macros::collapsing_keeps…`, `expanding…`, `extracting…` | verified | none | 1 = |
| BP-09 | Interface with functions, defaults (IN) | interface class; a class states what it implements | F; engine `promises::objects_go…` | verified | an object without it takes the other way instead of ignoring the call | 2 = |
| BP-09 | Replicated interface function (IN) | remote is of the function that implements it | — | accepted difference | see BP-17 | · |
| BP-10 | Call, bind, unbind, assign (ED) | `Emit`, `Connect`, `Disconnect`, `Is connected`, handler | B, C, G; engine `listeners::signals_of…` | verified | a function is joined by name | 3 = |
| BP-10 | Bind once, deferred | options of the same node | engine, the same test | verified | not in the pages read | 1 · |
| BP-10 | Unbind all (not documented here) | `Disconnect all` of a signal | C; engine `listeners::signals_of…` | verified | a wait for the signal goes on waiting | 1 = |

### BP-11 to BP-16: flow, data, references, time

| Row | Capability and variants (source) | Equivalent here | Scenario and evidence | State | Difference | Cost |
|---|---|---|---|---|---|---|
| BP-11 | Branch, Sequence, Switch on integer, string, name, enumeration (FC) | the same; `Match` on enumerations must name every case | E; engine `flow::execution_goes…` | verified | none | 3 = |
| BP-11 | For, While, For Each, Break (FC) | the same, and `Continue`; any step | E; engine `flow::` | verified | the last index of `For` is not included | 3 = |
| BP-11 | Gate, Do Once, Do N, Flip Flop, Multi Gate (FC) | the same; a state for each instance and use | E; engine `flow::` | verified | Multi Gate has no random order | 3 = |
| BP-11 | Wait inside a loop or a sequence (not documented here) | allowed; the next turn waits | E, G; engine `flow::` | accepted difference | §13.1: Unreal goes on with the next turn at once | · |
| BP-12 | Operators, conversions, autocast (NO) | operators by type; a wire offers the conversion and inserts it | A, E; engine `words::`, `player::` | verified | overflow and division by zero are faults, not silent | 1 = |
| BP-12 | Math expression (not inspected in detail) | *Add Math Expression*: the formula typed becomes its operator nodes | E; `tests/expression.rs`, `studio::express::` | verified | nodes in the graph, not one node that holds them; operators and parentheses, no function calls | 2 = |
| BP-12 | Random stream (not inspected in detail) | `RandomNumberGenerator`; `Shuffle` with a seed | engine `words::` | verified | none | 3 · |
| BP-12 | Split and join the parts of a value (NO) | `Compose`, `Decompose` | engine `player::` | verified | nodes, not pins | 3 · |
| BP-13 | Array, set, map and their operations (VA) | list, set, map; find, sort, slice, filter, map, reduce… | E; engine `words::texts_lists…` | verified | sets and maps keep the order things were added in | 3 · |
| BP-14 | Direct reference, cast, valid (CO) | `Is valid`, `Is a`, `Cast` with its other way | B, F; engine `heirs::`, `projectile::` | verified | a freed object faults with its node named | 3 = |
| BP-14 | Soft reference (not documented here) | exported reference to a scene or a resource, loaded by a node | engine `services::` | verified | none | 2 · |
| BP-14 | Load without stopping the game | — | — | blocked | needs `experimental-threads`, not authorized (§2) | — |
| BP-15 | Components and their tree (TY) | made in the editor of Godot; nodes picked by path or class | F; `assets::` | verified | the tree is not edited here | 2 · |
| BP-16 | Delay, retriggerable delay (not documented here) | the same | G; engine, both profiles | verified | a wait keeps its place when the tree pauses | 3 = |
| BP-16 | Timeline: events, float, vector, colour tracks (TL) | the same, and vectors of two numbers; play, reverse, from the beginning, stop, seek, loop | G; engine `moving::a_timeline_passes…` | verified | keys on one panel, without zoom | 4 · |
| BP-16 | Wait for a signal with a time limit | `Await` with three ways out | G; engine `listeners::`, `lasting::` | verified | not in the pages read | 3 · |
| BP-16 | Tasks of GAS | — | — | pending | later delivery | — |

### BP-17 to BP-26: network, presentation, tools, work in the editor

| Row | Capability and variants (source) | Equivalent here | Scenario and evidence | State | Difference | Cost |
|---|---|---|---|---|---|---|
| BP-17 | Remote function: to who has authority, to all, to one; reliable or not (page empty) | remote function of a class, with channel and a check of its own | H; engine, two processes of an exported game | verified | peers of Godot, not roles of Unreal | 2 · |
| BP-17 | Replicated variable, with a callback (VA) | `MultiplayerSynchronizer` of Godot, set in the scene; the function that writes the property hears of each change | H; engine `network::`, two processes of an exported game | verified | no mark on the variable | · |
| BP-17 | Prediction of GAS | — | — | pending | later delivery | — |
| BP-18 | Play an animation and wait, tween (not inspected) | nodes that wait until it ends, fails or is lost | G; engine `lasting::` | verified | none | 3 · |
| BP-18 | State machines and blend graphs (engine source) | state machine authored as content and compiled to `AnimationTree`: transitions, 1D and 2D blend spaces, layers with a track filter that replace or add, root motion into variables, notifies as signals, curves as variables | engine `animation` tests; panel tried once on screen (2026-12-24), a machine built by a class not run there | verified | blend spaces have points only, no grid or smoothing; layers filter whole tracks, no weight per bone; no linked layers, sync groups or root scale; notify and variable names are typed | · |
| BP-19 | Bind a value, focus, menus (not inspected) | signals, `Set UI value`, `Set UI text` | C; engine `interface::an_interface_follows…` | verified | layout is made in Godot | 3 · |
| BP-19 | Widget designer (engine source) | canvas over the controls of Godot: move, resize, reorder, reparent and drag from the list, one undo step each; preview of the compiled class with the theme and stretch of the project | `widget` tests; engine `widget_theme::`; drag and nested widget tried on screen (2026-12-24) | verified | the picture is of the last build, so an edit shows after building; what cannot be drawn is listed in the panel | · |
| BP-20 | Action of the editor over the selection (not inspected) | document marked Editor tool, shown and undone in Godot | H; engine `tools::the_editor_shows…` | verified | changes are shown before they are made | 3 · |
| BP-20 | Utility widget (not inspected) | editor tools with typed parameters in a form and reports that lead to the asset, listed and run also from `editor api` and `editor mcp` | engine `tools::`, `api` tests; previewed, applied, undone and redone on screen (2026-12-24) | verified | no widgets of its own and no inspector plugins (choice taken without the owner) | · |
| BP-21 | Breakpoints, enable, disable, delete all (DB, ME) | list with each breakpoint on or off, condition, hit count and logpoint, for nodes and for states; clear all; stops before the node acts | E, G; `debug::a_breakpoint_stops_before…`, `run::` | verified | conditions read flags and numbers; no engine test reads a state tree's values; conditions and logpoints not in the pages read | 1 = |
| BP-21 | Profiler and trace of what waits (engine source) | calls, durations with percentiles and Rust allocations per node, function and graph, with CSV; trace of waits, stepped over also inside macros | debugger and `debug::` tests; profiler, trace and two games tried on screen (2026-12-24) | verified | allocations made by the engine are not measured; up to eight games on one machine, none on another | · |
| BP-21 | Step, resume, pause; filter by object (DB) | into, over, out, continue, pause; by instance | `debug::` 16 tests with the real debugger | verified | none | 1 = |
| BP-21 | Error of the running game leads to its node | fault named with document, node, input and count | `run::faults`, engine | verified | not in the pages read | 1 · |
| BP-21 | Watches, value of a pin, call stack (DB) | values read from the frames of the stopped game; the stack names each call | E; `readable::`, `debug::`, `run::sites::` | verified | what a frame does not give is written by the game in a Debug build | 1 = |
| BP-21 | Execution on the wires (DB) | a debug build records what it reaches; wires and nodes stay lit until the run ends, brighter where it has just passed | E; `passed::`, `debug::`, `run::passed::` | verified | read from a ring of the last 4,096 nodes reached; the trail does not fade out during the run, as Unreal's does (owner decision, 2026-12-22) | 0 = |
| BP-21 | Values of other types (DB) | every type, with the running game and when stopped; continuations marked and the instance chosen from a list | debugger and `debug::` tests; panel not tried on screen | implemented without evidence | no filter by entity or peer | · |
| BP-22 | Find in Blueprints, find references (ME) | find in all graphs, open or not; uses in the project | I; `navigate::` | verified | none | 2 = |
| BP-22 | Diff (ME) | compare with the saved file or another version, before and after side by side | I; `files::comparing` | verified | the graphs are listed, not drawn | 2 = |
| BP-22 | Bookmarks (not listed in ME) | on a node or a place, personal or shared | I; `semantics settings`, `preferences::` | verified | none | 2 · |
| BP-22 | Merge, recovery | three way merge, drafts, journal | I; `merging::`, `recovery::`, `files::` | verified | not in the pages read | · |
| BP-23 | Every function of the engine (ME) | 23,356 members of Godot, checked one by one against the binding | I; engine `catalog::every_offered_member…` | verified | 134 not offered, each with its reason | 3 = |
| BP-23 | Plugins and scripts | members of scripts and extensions of the project | F; engine `scripts::a_graph_and_a_script…` | verified | untyped members go by name | 3 · |
| BP-23 | Extension kit for others | `<name>.fwext` data manifest beside a `.gdextension`, checked at catalogue sync and at build | `catalog` tests, engine `offered::` | implemented without evidence | it only annotates members the engine reports: no new kinds of node and no lowering of its own | · |
| BP-23 | Catalog changed with the engine | stops at the node and is updated by the author | I; `build::a_member_the_engine_changed…` | verified | none | 1 · |
| BP-24 | Compile, results that lead to the node (ME) | the same, with the input that caused it | `build::a_failed_build…`, `store::` | verified | needs Rust and the tools of Microsoft | 1 = |
| BP-24 | Package a game | export from the menu or the command line | J; `delivery::games_are_delivered_whole…` | verified | Windows x86_64 only | 2 · |
| BP-24 | Distribution of Frameworks | `cargo xtask package`: the editor with its licences and no path of the building machine | `package.txt` in `artifacts/retest/canon9/` | implemented without evidence | never run on a machine without the tools | · |
| BP-25 | Data table: CSV, rows by name, references (DT) | table of a structure; import from a spreadsheet, refused cell by cell | K; engine `moving::a_table_gives…`, `contents::` | verified | no JSON; the grid of the Data Table panel is read and the chosen row edited in the Inspector | 3 = |
| BP-25 | Curve table (DT) | a timeline with a curve | G | accepted difference | no table of curves | · |
| BP-25 | Save and load (not inspected) | a structure saved whole, with its version; the previous whole value is kept | D; engine `saving::` | verified | fields added later take their default | 3 · |
| BP-26 | Materials, Niagara, behavior trees, PCG, Control Rig (not inspected) | shared graph contracts only | — | pending | all of them | — |

The differences marked *accepted difference* outside §2 and §21.2 of
`docs/General_Language.md` (damage events, SaveGame flag, replicated interface
function, curve table) were approved by the owner on 2026-12-19, with UE 5.9 as the
frozen reference. The 3D widget, the config variable and the colour of the
macro were approved on 2026-12-20.

Concrete pages for [nodes](https://dev.epicgames.com/documentation/en-us/unreal-engine/nodes-in-unreal-engine), [menu and diff](https://dev.epicgames.com/documentation/en-us/unreal-engine/menu-for-the-blueprints-visual-scripting-editor-in-unreal-engine), [search](https://dev.epicgames.com/documentation/en-us/unreal-engine/find-result-panel-in-the-blueprints-visual-scripting-editor-for-unreal-engine) and [details](https://dev.epicgames.com/documentation/en-us/unreal-engine/details-panel-in-the-blueprints-visual-scriting-editor-for-unreal-engine). Parity means outcomes a user can reach, not copying the interfaces of Unreal.

### Differentiators to prove

1. Atomic edit/refactor with preflight and explicit impact, undo and guaranteed cancellation, rather than merely visually similar graphs.
2. Explainable context actions, type mismatch and conversion reasons, diagnostic navigation to exact pin, stale result rejection.
3. Smooth large-document interaction, consistent keymap, focus/IME behavior, readable themes and accessible workflow.
4. Deterministic Git-friendly authoring, semantic diff and deterministic generated Rust compiled into the game's native library.
5. Explicit run/compile identity and debugger provenance, native integration where required.

These are acceptance hypotheses, not assertions that Frameworks already exceeds either reference.

## 8. Evidence-driven canvas evaluation

Use Iced 0.14.0, Rust and Godot 4.8 in a small real workspace/canvas with actual Godot integration. Measure launch, focus, close/reopen, interaction and renderer cost. Optimize within Iced only where measured. No extra production renderer, generalized benchmark platform or GraphEdit candidate.

Corpus:
- 100, 1,000 and 10,000 nodes, deterministic graph layout and identical contents across candidates; sparse and dense fan-out (record edge count and degree distribution), cycles that are legal control-flow, long crossing wires, offscreen endpoints, nested frames, reroutes, nodes with 2–16 pins, inline string/number/enum/resource controls, selected/error/orphan states. Record seed if randomized. Measure visible vs total element count.
- 100% and high DPI, 1080p/1440p representative window size, dark and high-contrast dark; record actual hardware, monitor, renderer, clocks/power, Godot build/hash, Rust profile. Actual UE 5.9 build and plugins recorded; Orchestrator compatible 2.6 build pinned. Same workstation and equivalent task complexity, not cross-machine FPS ranking.
- Warmup, then repeated pan, zoom, marquee, 1/100-node movement, connection/replacement/cancel, context search, inline edit, nested-frame detach, undo, tab change, teardown. Capture actual input-to-feedback, p50/p95/p99 frame times and dropped frames, CPU layout/paint/hit-test, GPU timing if available, memory/object counts, time to complete task and misoperations/recovery. Use existing engine profiler and simple native timings, save raw samples. Screenshot/video actual interaction, not static mockup. No fabricated results.
- Separate initial build/import/index cost, steady idle, cold/warm search, compile/save and interaction. Include dense edge crossing and rapid zoom while dragging, focus loss, close during callback. A headless timing sample cannot establish visual quality or input latency.

Budgets from canon 20.3, unchanged:
| Metric | Acceptance target |
|---|---|
| 100 and 1,000 nodes | p95 frame <=16.7 ms, 60 FPS representative interaction |
| 10,000 nodes | p95 <=33.3 ms stressed view; 60 FPS target where feasible; usable navigation |
| Selection/drag | p95 input-to-feedback <=50 ms, next frame where possible |
| Warm context search | p95 first result <=100 ms, cancelable cold indexing |
| Small edit | p95 <=50 ms, large edit progress/cancellation |
| Memory | No improper retained sessions; no sustained growth after teardown |
| Generated runtime | Equivalent handwritten Rust in the same build profile, median <=+5%, p95 <=+10%; defined paired workload |

Acceptance decision: Iced selected. Validate, profile deficiencies and improve within Iced. GPU optimization only for measured render bottlenecks. Document blockers rather than silently change toolkit.

## 9. Remaining acceptance work

- On actual workstation, open UE 5.9.0 and record exact installed build/changelist/plugin set. Perform source-backed gesture corpus and capture real evidence. Inspect compatible Orchestrator 2.6 build with same tasks; do not install its 2.5 artifact in Godot 4.8 as evidence.
- Expand catalog/specialized editor inventory from actual reference, including scope distinctions and exact Godot outcomes. Keep one inventory and reference links rather than generating a requirements platform.
- Validate Iced workspace/canvas and Godot integration with actual performance, accessibility and lifecycle evidence. Approve persisted format, design, keymap and first editing vertical.
- Record current basic GUI surface on actual Godot editor. Existing automated baseline is green, not interactive acceptance. No unsupported claim of full phase closure or parity.
- No new crates, dependencies, GPU backend, code import, additional CI jobs, or production editor code added by this source audit. After approval, first usable edit vertical is create/connect/move/delete/undo/feedback with one real model and projection, not an isolated UI mockup or full compiler.

