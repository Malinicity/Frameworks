# Visual editor: source audit, interaction specification and rendering decision

Date: 2026-12-15. Frameworks baseline: [b305479](https://github.com/Malinicity/Frameworks/commit/b305479e7533fb3409f4ce1efcb06334cf5be923); [CI 49597883949](https://github.com/Malinicity/Frameworks/actions/runs/49597883949) passed on Windows x86_64, Godot 4.8 API/runtime and Rust 1.100.1, including breakpoint and four independent exports. GUI NOT_RUN. This is a source-based forensic investigation and proposed design, not interactive UX certification, an implementation of the editor, a benchmark result, or a claim of parity. Canon chapters 8–14 and 20 remain normative. No upstream code, icons, stylesheets or assets are incorporated.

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

## 7. Behavioral parity inventory (initial families)

States: S = source-supported reference behavior, D = proposed Frameworks design not implemented, E = existing minimum boundary evidence only. No row is marked verified parity. Rows are families to expand against exact installed UE build/plugin set and Orchestrator; not a closed per-node inventory. Source keys: UE Graph = official graph/shortcut/node guides and SGraphPanel/Node/Pin; UE Schema = EdGraphSchema_K2; UE Editor = BlueprintEditor and UI guides; UE Lang = official foundations and compiler; UE Debug = debugging guide/compiler; O = source paths above; Canon = normative chapter. All scenarios compare equivalent developer tasks, not identical pixels.

| Family / source | Required behavior and independent acceptance | State |
|---|---|---|
| Workspace / UE Editor | Open multiple graphs, tabs, breadcrumbs, back/forward, restore per-document camera; correct dirty and external-conflict labels | S/D |
| Canvas / UE Graph | Pan/zoom around cursor, frame selection/all, minimap navigation; no position drift at scale extremes | S/D |
| Selection / UE Graph | Single/multi/marquee, modifiers, keyboard, deselect, protected nodes; stable selection across view refresh | S/D |
| Movement / UE Graph, O | Group move, snap, align/distribute; Esc restores layout/history; one undo for group; no focus-loss commit | S/D |
| Create / UE Graph | Right-click/search, drag from pin, drop variable/function/resource/scene node; accurate context and position | S/D |
| Search / UE Editor | Fuzzy exact/category/synonym search, typed context, keyboard, current revision, no stale results; show reason unavailable | S/D |
| Node defaults / UE Graph | Editable typed values incl enum, bool, numbers, strings, vectors, refs; invalid text never changes model | S/D |
| Links / UE Schema | Exec/data direction, cardinality, typed assignability, visually explain refusal, same result from UI/API | S/D |
| Replace / UE Schema | Replace occupied input or output with impact preview, atomic remove/add, undo restores both | S/D |
| Conversion/promotion / UE Schema | Explicit compatible conversion or generic specialization, no silent lossy cast; undo converter and wires | S/D |
| Connection gesture / UE Graph | Drag from either pin, empty drop creates context menu, cancel leaves originals; multiwire plan | S/D |
| Disconnect / UE Graph | Single, all, nearest/overlap disambiguation; only admitted links removed, one undo | S/D |
| Reroutes / UE Schema, O | Insert/remove on wire without semantic change; preserve straight line and edge identity relationship | S/D |
| Comments / UE Graph, O | Resize/move frame, nested membership, detach selection, no cyclic membership or double movement | S/D |
| Clipboard / UE Editor, O | Copy/cut/duplicate/paste with dependencies, IDs, explicit conflicts, malformed data refusal, failed write leaves graph intact | S/D |
| Delete / UE Editor | Multi-delete with incident links, protected nodes/confirmation, undo restores exact identities/content | S/D |
| Undo/redo / UE Editor | Revisions monotonic; history grouped per gesture, no redo after divergent edit, save does not discard history | S/D |
| Variables / UE Lang | Get/set, member/local/export/readonly/default/visibility, promote pin, type change and reference diagnostics | S/D |
| Functions / UE Lang | Typed parameters and returns, pure vs impure, local scope, recursion, call navigation, signature migration | S/D |
| Events / UE Lang | Native overrides and custom events; validate scope, no duplicate handler ambiguity, explicit dispatch ordering | S/D |
| Macros / UE Lang | Reusable graph expansion, multiple execution outputs, hygiene, recursion/cycle refusal, source provenance | S/D |
| Collapse/expand / UE Editor | Equivalent extraction with live boundary pins; rollback on invalid scope or latent behavior | S/D |
| Structs/dynamic pins / UE Editor | Split/recombine, add/remove/reorder dynamic slots, preserve stable identity and orphaned links | S/D |
| Class model / UE Lang | Native/script inheritance, scene composition, constructors, virtual calls, parent invocation, typed properties | S/D; E native override |
| Interfaces/signals / UE Lang | Contract validation, typed arguments, connect/disconnect and lifetime; exact Godot equivalent or documented gap | S/D |
| Value system / UE Lang | Scalars, enums, vectors, resources, nullable refs, collections, own records and wildcard specialization | S/D |
| Flow / UE Lang | Branch, sequence, loops, switch, gate/do-once, short circuit, dataflow evaluation; per-instance state | S/D |
| Async / UE Lang | Delay, await signal, timers/tweens, cancellation, owner freed, multiple instances, nested continuation | S/D |
| Authority/network / UE Lang | RPC parameters, peer authority, replication-related nodes; validate actual Godot semantics | S/D |
| Native catalog / UE Schema, O | Godot ClassDB/API signatures, script symbols, defaults/overloads, editor/runtime filters, search metadata | S/D |
| Refactor / UE Editor | Rename by symbol ID, find references across documents, move/replace with preview, conflict refusal | S/D |
| Details/inspector / UE Editor | Multi-selection common/mixed fields, validation, reset defaults, undo, inherited/readonly states | S/D |
| Compile / UE Lang | Separate structural and semantic diagnostics, navigate to node/pin, artifact tied to revision; no corrupted publication | S/D; E integer emission |
| Runtime / UE Lang | Compiled classes execute in the exported game, interop with handwritten Rust and GDScript, no hidden editor load | S/D; E basic exports of the boundary probe |
| Debugger / UE Debug | Breakpoints, step in/over/out, pause, call stack, locals/watch, instance selection and source mapping | S/D; E one real breakpoint |
| Runtime visualization / UE Debug | Executed edges, values and timing, bounded traces, no overhead when instrumentation disabled | S/D |
| Diff/merge / UE Editor | Stable IDs, semantic/layout diff, change preview, conflicts, recovery and unknown descriptor preservation | S/D |
| Accessibility / Canon | Keyboard-only tasks, focus, screen reader labels, DPI, readable contrast, configurable keymap | D |
| Specialized editors / UE UI | Animation, materials, Niagara, Control Rig, behavior trees, PCG and editor utilities: inventory accessible behavior, graph distinctions and equivalent Godot workflows; no silent scope exclusion | S/D; scope pending |
| Tooling/extensions / UE 5.9 release | Catalog extension, scriptable editor operations and machine-readable commands including navigation/deep links; reuse same permission/revision contracts | S/D |

Concrete UE docs for [nodes/collapse](https://dev.epicgames.com/documentation/en-us/unreal-engine/nodes-in-unreal-engine), [menu/diff](https://dev.epicgames.com/documentation/en-us/unreal-engine/menu-for-the-blueprints-visual-scripting-editor-in-unreal-engine), [search](https://dev.epicgames.com/documentation/en-us/unreal-engine/find-result-panel-in-the-blueprints-visual-scripting-editor-for-unreal-engine), [details](https://dev.epicgames.com/documentation/en-us/unreal-engine/details-panel-in-the-blueprints-visual-scriting-editor-for-unreal-engine). UE 5.9 introduces new AI/tooling workflows; scope remains governed by canon (MCP later, not now). Parity means achievable user outcomes, not copying Unreal-specific APIs.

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
- Separate initial build/import/index cost, steady idle, cold/warm search, compile/save and interaction. Include dense edge crossing and rapid zoom while dragging, DPI change, focus loss, close during callback. A headless timing sample cannot establish visual quality or input latency.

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

