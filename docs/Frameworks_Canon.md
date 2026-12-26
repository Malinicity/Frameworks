# Frameworks

**Technical canon, engineering constitution, product specification, and execution roadmap**  
Canon version: 5.20 · December 26, 2026\
**Status.** Normative product design. Implementation authorization remains separate.

**Revision 5.20.** The product owner made this tree the Linux version of Frameworks. It supports Linux x86_64 only, and no Windows code, test or configuration is kept in it; the Windows version is a separate product line outside this tree. Every guarantee a Windows test held is held by a Linux test. §1.1, §4.1, §5.3 and §5.3.2 carry the change, and platform wording elsewhere follows it. Historical receipts and incident records that name Windows stay as history.

**Revision 5.19.** A Frameworks project is identified by one root-level `.fwks` manifest, and the desktop application opens it through one welcome hub. Project execution authority is granted once, at the project boundary, by an explicit Trust and Open, Trust Project or labeled trusted adoption or upgrade action; Safe Mode withholds it. §12.6, §13.1.2, §13.2, §19.1 and the `deny_external` case carry the contract.

**Revision 5.18.** The product owner removed two acceptance requirements from every part of this canon: dragging a file into the editor from outside its window, and verification at another display scale (DPI). No case, gate or review asks for either; the handling of display scale already in the product stays as it is.

**Revision 5.17.** Observable behavior is tried in the real application on the product owner's computer, driven with computer control, and no probe is written to observe it in place of that trial (§20.1). Automated tests keep their place as regression and contract evidence.

**Revision 5.16.** No case of this canon needs a second or clean machine: installation, package and launch are observed on the development machine. Guided setup and binaries that need no Rust stay as product requirements. The product owner removed the remaining clean-installation wording of §4, §20 and §21, and with it the clean-machine cases that later audits listed (A and B).

**Revision 5.15.** Frameworks is a standalone desktop application. Godot runs headless, one operation at a time, in a process the application starts and ends; there is no EditorPlugin, mailbox or connection to an open Godot editor, and no second way to reach one. §1.1 carries the definition once.

**Revision 5.14.** Rust-only execution now applies to the entire product and its games. The native boundary, tooling and acceptance rules follow that decision. The state and query contracts now distinguish committed actions from refusals, live state from saved data, and reproducible replay from live engine behavior. Chapter 21 separates the evidence for each capability while retaining the combined exit requirements.

**How to read this canon.** Chapters 1–4 govern all subsystems. A subsystem defines its behavior. Chapters 20–24 define evidence and closure. Only chapter 21 sequences delivery. Examples, diagrams, proposals and budgets grant no exceptions. Resolve conflicts with the contract owner and obtain product-owner approval for changes to mandates. Proposed names and signatures are not published APIs. This document does not authorize code changes, repository creation or changes to GAS_Engine.

## Contents

- 1. Identity, scope, and irrevocable decisions
- 2. Sources of authority and independent modeling
- 3. Engineering constitution
- 4. Verification with xtask: minimal development tooling
- 5. Platform architecture and native integration contract
- 6. Gameplay cores, direct GAS_Engine port, states and spatial queries
- 7. Forensic research of the reference
- 8. UX as the first priority: product definition
- 9. Forensic interaction catalog: operational specification
- 10. UI/UX: comparison and approval protocol
- 11. Comprehensive visual system architecture
- 12. Graph Core, language, and persistence
- 13. Compiler and execution
- 14. Capability parity matrix
- 15. Standard node library and API exposure
- 16. Comprehensive native integration with GAS_Core
- 17. Debugger, profiler, and runtime experience
- 18. Specialized graphs and consistent UX
- 19. Developer Experience, AI, and MCP
- 20. Testing, quality, and performance
- 21. Normative execution and acceptance roadmap
- 22. Independent product and use-case validation
- 23. Risks, pending decisions, and treatment
- 24. Comprehensive definition of done
- 25. Reference sources

## 1. Identity, scope, and irrevocable decisions

Frameworks is a modular game development platform for Godot. Its two primary capabilities are general-purpose visual programming, with Unreal Blueprint as the reference, and GAS_Core, the Rust port of GAS_Engine. They can run independently or together. Inventory, quests, dialogue, state trees and spatial queries add opt-in gameplay capabilities. The product name is `Frameworks`. The public gameplay module name is `GAS_Core` and its Rust identifier is `gas_core`.

### 1.1 Mandates

- **Standalone application.** Frameworks is an Iced desktop application that owns every workflow. It invokes Godot headless for one scoped operation at a time (import, catalog, contract and proof checks, a Resource Tool on a copy, export) and ends the process. Play and Preview may open a render window of their own. Nothing is loaded into an open Godot editor: no EditorPlugin, no mailbox, no bridge and no second path or feature flag. Resource Tools run in a scratch copy of the project, show what they would change, and publish exactly that with recovery and Undo. The development library is installed beside the application, never in a project, and never in a game export.
- **Rust only.** All Frameworks and game code must be handwritten Rust or generated Rust compiled ahead of time. This includes the domain, editor, compiler, Godot adapters, extensions, tools, installation and verification logic, probes, previews, examples, tests, fixtures and export consumers. No GDScript, C#, Python, shell glue or other scripting backend is permitted, including temporary files or source strings embedded in Rust. This rule supersedes earlier language exceptions.
- **Native boundary.** Games integrate with the standard Godot engine through Rust and GDExtension. Scenes, resources, `project.godot`, `.gdextension`, metadata and visual documents carry data. They cannot embed or load a script, interpreter or secondary gameplay runtime. Register native Rust classes and instantiate them directly from scenes. The language rule governs Frameworks and game code. Godot itself, its engine APIs, the operating system, graphics drivers and standard platform tools retain their existing implementations.
- **Supported build.** Target Godot 4.8 stable on Linux x86_64 (`x86_64-unknown-linux-gnu`), Rust 1.100.1, edition 2024 and gdext 0.5.6. Generate the matching API and GDExtension interface from the validated editor with `api-custom`. Keep generated binding artifacts in Cargo build output. No fallback to an older API or committed API dump. Verify generator and runtime compatibility on the actual target before certifying it. Retain the pinned minimum until another profile passes the same checks. Installation requires no custom engine build.
- The visual product must be general-purpose, with professional UI/UX equal to or better than Blueprint and demonstrable functional parity. **Visual experience is the first product priority.** The minimum infrastructure needed for interaction is part of the same implementation; do not build a fictional UI disconnected from the graph or postpone UX until a massive compiler is complete.
- **Game authoring.** Support handwritten Rust without graphs, visually authored games compiled entirely to Rust, and both in one game. “Hybrid” means handwritten Rust plus AOT-generated Rust throughout this document. Each definition has one authoring source. Both routes use the same native APIs, costs, state and refusal behavior. A game that has no GAS dependency needs no GAS installation.
- **Editor.** Use Iced 0.14.0 with its compatible wgpu renderer for the production workspace. Integrate the desktop process with a thin Rust Godot adapter. Prove lifecycle and transport. Do not build a second production workspace with GraphEdit, GraphNode, Godot Control or raw GPU rendering. See [editor design](editor-design.md).
- **Single backend.** The only visual compilation pipeline is `Visual Graph → Semantic Analysis → Typed IR and CFG → Rust Source → Cargo and rustc → Native GDExtension`. Link handwritten and generated game logic into one native game library with one registration authority and one gameplay world per simulation context. Preserve source mapping, isolation and functional parity. Prohibit bytecode, a graph interpreter, a second compiler backend and dynamic evaluation of visual instructions. Historical alternative emitters and exports without the game library confer no compatibility obligation.
- **Authoring without toolchain administration:** compiling a graph needs the pinned Rust toolchain, a C compiler driver with its linker, the C runtime development files and the Godot 4.8 editor on the authoring machine, and the user must not have to administer them by hand. The product detects and validates them, guides their installation and reports their failures in visual-programming terms (5.3.2). Running the published editor, an already built game or published native libraries needs no Rust or C toolchain. No remote build service is required.
- **Visual identity:** dark-only premium graphite/carbon workspace with restrained warm accents, no corporate blue chrome or light theme. Keep semantic pin colors separate from brand accents. High-contrast dark, keyboard and accessibility remain mandatory. Menus have executable action contracts; unavailable actions state why, never fake success.
- **GAS_Core is ported from GAS_Engine**, not redesigned as though the original never existed. Directly preserve algorithms, solutions, invariants, order, contracts, and the guarantees their tests hold; replace only language constructs, representation, integration, and ownership where Rust/Godot require it. Improvements are not automatically part of the port; equivalence first, then demonstrated and authorized optimization. Do not reopen the design of systems that already work. The port is the only module expressly authorized to reuse and transfer our own GAS_Engine code; this authorization does not extend to third-party upstream code.
- **GAS consumers.** Expose Rust traits, typed native methods, signals, callbacks and graph operations compiled to those same contracts. Preserve the semantics of original abilities, effects and extensions through native equivalents. Keep the original reference outside the Frameworks implementation and verification dependency graph. Record Godot 4.8 differences as they are observed under §6.4.
- **The game must adapt to Frameworks and GAS_Core; Frameworks and GAS_Core must never be modified to adapt to a game.** The installed addon is a read-only dependency. Consumers place logic, graphs, scenes, adapters, tests, and configuration outside it. Reproduce a genuine defect independently and handle it through authorized product maintenance; never patch it inside a consumer.
- **Frozen source.** Keep the original GAS_Engine repository, history, implementation and license intact. Its source and independently obtained results establish the baseline under §6.4. Never vendor the original runtime, fixtures or harness into Frameworks. Do not modify the original product or its branches without explicit authorization. Existing authorizations retain their scope.
- Blueprint parity and GAS equivalence are separate obligations; neither substitutes for the other. The visual editor works without GAS_Core; GAS_Core works code-first without the visual editor. Their integration explicitly extends the catalog, never providing a second implementation of abilities, effects, or networking.
- Phases exist only in this canon's roadmap. No roadmap phase names, prefixes, suffixes, numbers or codes in technical artifacts, tests, paths, crates, APIs, fixtures, tools, jobs, commands, diagnostics, resources, branch names, or public documentation. Names must be short and based on responsibilities or behaviors. Policy names and documentary requirement IDs provide traceability; they are neither phase names nor code/test prefixes. Historical oracle paths and evidence links remain external references, not Frameworks conventions.
- Linux x86_64 is the environment. Do not require Docker, a virtual machine, subscriptions, or paid services for local builds and verification. The multiplatform matrix may use native CI runners when authorized. Tool availability never establishes CI success.

### 1.2 Modular identity and boundaries

| Logical module | Responsibility | Does not own |
|---|---|---|
| Frameworks | Product, composition, explicit registration, distribution | Game-specific gameplay rules |
| Visual programming (`visual`) | Language, graph, editing, compilation, tools, general catalog | GAS internals or direct engine-state access from the domain |
| GAS_Core (`gas_core`) | Native port of GAS_Engine mechanics and contracts | UI, graph editor, narrative, balance, input mapping, character AI, inventory, game-specific orchestration |
| `gas_visual` integration | Descriptors, lowering, bindings for public GAS_Core contracts | Reimplementing damage, costs, effects, tasks, or replication |
| Godot adapters | Rust GDExtension classes, scenes, inspector, signals, native calls, lifecycle and export | Domain decisions or hidden rules in native properties |
| Inventory, quests and dialogue | Their own items, progression and dialogue sessions under §6.7 | A second ability system or shadow copies of another owner's state |
| States and queries | Active path, local progress, state-owned receipts and bounded spatial requests under §6.8 | Navigation, physics, gameplay authority or another content registry |
| Minimal foundation (`foundation`, only if justified) | Genuinely shared values, contracts, primitives | Global service locator, ambient event bus, universal objects, Godot dependencies, arbitrary utilities |
| `xtask` | Automation, tests, audits, CI, packaging, evidence | Distributed production code or substitute implementation of the product |

Do not extract a crate per class or create a speculative foundation. Justify each boundary by state ownership, dependency direction, independent testability, or an actual distribution variant. Record a short decision when a public boundary or guarantee changes; do not hide dependency cycles behind traits, events, or singletons.

### 1.3 Focus, complexity, and requirement authority

**Frameworks is a visual programming and gameplay product. It is not a testing platform, auditing platform, development task runner, or project management system.** Architecture, tests, automation, and documentation serve the product; they are not developed for their own sake. A delivery must yield a usable capability, a preserved port guarantee, or the demonstrable resolution of a real technical obstacle. Infrastructure without a consuming capability is not progress.

All fifteen policies in chapter 3 remain mandatory. Minimal engineering does not mean improvisation: it means fulfilling them using the least complex solution that preserves required behavior, readability, and guarantees. Do not reduce Blueprint parity, UX detail, original GAS coverage, or modular independence.

Complexity admission rules:

- Before adding a crate, trait, service, cache, queue, process, format, registry, code generation, or abstraction, identify the current use case, the concrete limitation of the simple solution, and the expected benefit. The answer may be in the change itself; no approval document per local decision is necessary. Without a real consumer, defer it.
- Use Cargo, Rust, gdext, and Godot wherever they already solve the need. Do not build another scheduler, plugin system, UI engine, DI container, package manager, test engine, or general bus simply because the project is modular. The original GAS **gameplay** schedulers, commands, and tasks are ported: they are product functionality, not tooling.
- Hexagonal does not mean one trait per struct, crate per class, universal command bus, or forwarding-only layers. Use concrete functions and types in pure Rust; introduce ports at external boundaries, dependencies that must be inverted, and actual extension points. Prefer explicit composition over a service container.
- LOC-450 does not demand meaningless algorithm fragmentation. Divide by responsibility and keep types and functions cohesive; do not create wrappers merely to satisfy metrics or compress code. Do not search for aesthetic test duplication or repeat global audits for local changes.
- Do not optimize by intuition: start with simple idiomatic structures, measure bottlenecks, and add indexes, virtualization, parallelism, or caches when required scale/latency justifies them. Chapter 20 UX and performance budgets remain enforceable; optimize when it contributes to the result.
- Prefer eliminating a mechanism before building another to coordinate it. Reversible implementation decisions need no ADR, register, or additional approval. Public API, persisted format, protocol, security, scope, and guarantee changes need a short record and authorization when they contradict the canon.

**One record per obligation.** The canon defines requirements. The chapter 14 parity catalog records visual behavior and gaps. The GAS port map records source guarantees and their Rust equivalents. The existing retest records executions. Link them by case and revision. A run may support several obligations when it actually exercises each one. Never duplicate status tables per phase, command or release. No additional tracker, requirements database, traceability platform or certification dashboard.

**Engineering stop rule:** if delivery work neither changes nor unlocks a concrete editor, compiler, GAS_Core, integration, debugging, or distribution capability, and does not fix a reproduced loss of guarantees, stop and reassess its necessity. No arbitrary test quota or time percentage substitutes for that decision. Fix the cause of failed verification; do not turn it into a new infrastructure initiative unless existing tools are demonstrably insufficient.

## 2. Sources of authority and independent modeling

### 2.1 Blueprint: product standard

Frozen source reference: Unreal Engine 5.9.0, released 10 December 2026; public release revision [3eff67728f3af055923319b71972e86b39cc77bd](https://github.com/UnrealEngine/UnrealEngine/tree/3eff67728f3af055923319b71972e86b39cc77bd). Confirm the installed binary build and plugins for interactive comparison. See the [visual editor source audit and proposed design](visual-editor-audit.md). Official documentation and public screenshots are initial evidence, not certification of every gesture. Inventory all relevant language capabilities, editor tools, nodes, and extensions; each row contains source/version, reproducible behavior, Godot equivalent, limitations, test, and evidence. For Unreal-exclusive APIs, seek a functional equivalent, not a nominal copy. If no equivalent exists, record a blocking gap; do not reduce parity for convenience. Material/Niagara/Control Rig/Behavior Tree are not automatically Blueprint, but inventory their accessible interactions and related specialized graphs before fixing the exact scope of the commercial claim. Do not reuse Epic code, icons, or assets.

- [Blueprint Visual Scripting](https://dev.epicgames.com/documentation/en-us/unreal-engine/blueprints-visual-scripting-in-unreal-engine)
- [Blueprint Editor Cheat Sheet](https://dev.epicgames.com/documentation/en-us/unreal-engine/blueprint-editor-cheat-sheet-in-unreal-engine)
- [Connecting Nodes](https://dev.epicgames.com/documentation/en-us/unreal-engine/connecting-nodes-in-unreal-engine)
- [UI Reference](https://dev.epicgames.com/documentation/en-us/unreal-engine/user-interface-reference-for-the-blueprints-visual-scripting-editor-in-unreal-engine)

### 2.2 Orchestrator: modeling reference, not codebase

Mandatory reference repository: **https://github.com/CraterCrash/godot-orchestrator**. As the previously established Godot 4.7.2 reference, study [branch 2.5](https://github.com/CraterCrash/godot-orchestrator/tree/2.5), pinned at [`92d72754989e5367a470b29718b46c2d6ed12033`](https://github.com/CraterCrash/godot-orchestrator/tree/92d72754989e5367a470b29718b46c2d6ed12033), and the [inspected main revision](https://github.com/CraterCrash/godot-orchestrator/tree/311b31080523172f09e7e12b0a2957a994cfe9a0) for further research. The inspected main branch targeted 2.6 in development, not the compatible production release. The upstream compatibility table assigns Godot 4.8 to 2.6 main in active development; latest stable v2.5 is the historical Godot 4.7 reference. Use the pinned 2.6 revision for source investigation and confirm the installed compatible build for interactive comparison; historical reference pins remain unchanged. Observed inventory: 839 blobs in 2.5 and 951 in main; source code is Apache 2.0. Its OScript compiler and native VM will not be incorporated.

**Provenance rule:** model upstream semantics, operations, edge cases, functional design, and lessons; write an original Rust implementation within our boundaries. No fork, vendoring, upstream submodule, line-by-line translation, copying AST, code, substantial snippets, fixtures, tests, assets, logos, serializer, VM, or private structures as implementation. Do not adopt its class names as product contracts. Record evidence links and an independently written behavioral description. Any future literal reuse would require independent authorization and license review; this canon provides no implicit exception.

| Area to model | Reference paths at pinned SHA | Learn / do not inherit |
|---|---|---|
| Canvas | `src/editor/graph/graph_panel.cpp`, `graph_node.cpp`, `graph_pin.cpp` | Menus, gestures, pin resolution, selection, alignment, zoom; do not import a panel thousands of LOC long or direct graph mutation during gestures. |
| Wires and frames | `src/editor/graph/graph_connection_line_style.cpp`, `nodes/comment_graph_frame.cpp`, `nodes/reroute_graph_node.cpp` | Routing, layers, frames, labels, actions; do not sacrifice transactions or assume scalability. |
| Clipboard | `src/editor/graph/graph_clipboard.cpp` | Dependency copying, versioning, ID remapping, symbol conflicts; require all-or-nothing and rollback. |
| Model | `src/orchestration/graph.cpp`, `node.cpp`, `node_pin.cpp`, `orchestration.cpp` | Identity, pins, signatures, nodes, edges, declarations; pure Rust data, no Godot Ref/Variant in domain. |
| Catalog | `src/orchestration/nodes/`, `src/editor/actions/` | Discovery, events, native calls, math nodes, construction, coercion; implement from specification and official API. |
| Types and compilation | `src/script/parser/`, `src/script/compiler/` | Symbol resolution, control flow, errors, types, dependencies; original Rust source backend, no OScript bytecode/VM. |
| Runtime | `src/script/script_vm.cpp`, `script.cpp`, `script_instance.cpp`, `language.cpp` | Study lifecycle, cancellation and coroutine boundaries. Use native Rust and existing Godot services for equivalent behavior. |
| Serialization | `src/orchestration/serialization/`, `src/script/serialization/` | Migration, validation, resources, export; original deterministic format, no copying `.torch`/`.os`. |
| Debug | `src/editor/debugger/`, `src/script/language.cpp` | Breakpoints, navigation, stack, profiling; test adapter and real Godot capabilities. |
| Negative cases | `tests/scenes/`, `tests/run_integration_tests.py` | Design original tests from observed failures; never copy code or fixtures. |

Prior audit findings: `graph_panel.cpp` in 2.5 had approximately 4,268 physical lines; `script_vm.cpp` 4,093, `parser.cpp` 3,995, and `compiler.cpp` 3,417. Drag detection could disconnect control flow at gesture start rather than completion. Clipboard handled conflicts and avoided cutting uncopied nodes, but a comprehensive transaction was not demonstrated. OScript maintained its own script hierarchy; calling GDScript does not imply inheriting it. These observations are not allegations of universal defects. Translate them into Frameworks requirements: cancellation without mutation, prior snapshot, explicit compatibility, no proprietary VM, safe ownership.

Initial upstream incident register for original scenarios (historical status; do not claim issues remain unresolved): [#1864 Windows shutdown](https://github.com/CraterCrash/godot-orchestrator/issues/1864), [#1867 inheritance](https://github.com/CraterCrash/godot-orchestrator/issues/1867), [#1935 GDScript construction](https://github.com/CraterCrash/godot-orchestrator/issues/1935), [#1944 symbol resolution](https://github.com/CraterCrash/godot-orchestrator/issues/1944), [#1900 VM](https://github.com/CraterCrash/godot-orchestrator/issues/1900), [#1934 nested frames](https://github.com/CraterCrash/godot-orchestrator/issues/1934), [#1933 selection detach](https://github.com/CraterCrash/godot-orchestrator/issues/1933), [#1932 snap](https://github.com/CraterCrash/godot-orchestrator/issues/1932), [#1931 high-contrast dark theme](https://github.com/CraterCrash/godot-orchestrator/issues/1931), [#1713 reroutes](https://github.com/CraterCrash/godot-orchestrator/issues/1713). Observed [upstream CI](https://github.com/CraterCrash/godot-orchestrator/actions/runs/49283026256) passed its jobs, not those of Frameworks. No failure is considered reproduced in our implementation before execution. A permissive license is not an excuse to copy when the mandate is to model.

### 2.3 GAS_Engine: our own code to port, not merely inspiration

Source: https://github.com/Malinicity/Godot_GAS_Engine. Frozen executable reference: [`89d829527a036e6b4610966087f993c6e98172b6`](https://github.com/Malinicity/Godot_GAS_Engine/tree/89d829527a036e6b4610966087f993c6e98172b6). Original addon tree: `e66601a3dd13114a1e38df31a0b09a1f830f66b8`. [Public agent contract](https://github.com/Malinicity/Godot_GAS_Engine/blob/99161897301c0446d3a979f21bb7422f134781c0/llms.md), [manual](https://github.com/Malinicity/Godot_GAS_Engine/tree/99161897301c0446d3a979f21bb7422f134781c0/documentation), [executed OpenRPG consumer](https://github.com/Malinicity/Godot_GAS_Engine/tree/3a9fd2d4236069252339eaaf4518d20447a3fe7d). Documentation revision is later than the frozen runtime; cross-check real declarations. Live-branch links in chapter 25 are navigation, not exact sources of authority. [Reference CI](https://github.com/Malinicity/Godot_GAS_Engine/actions/runs/49245399652) passed four lanes, reporting 114,844 GUT assertions in its exact receipt and zero failed/pending/orphans. These are reported assertions, not 114,844 independent cases or universal certification. The automated consumer [passed](https://github.com/Malinicity/Godot_GAS_Engine/actions/runs/49363645930) without changing the addon; both battles ended in defeat, and manual evaluation, victory, editor observations, and sustained performance remain outstanding. These limits do not authorize discarding existing solutions.

Before porting, obtain an exact file and symbol inventory of the chosen revision; the observed 444 scripts and 2,756 lexical declarations are a starting point, not a substitute for semantic coverage. Identify code, tests, fixtures, assets, public API, policies, execution order, integrations, serialization, and compatibility. Transfer actual GDScript implementations to Rust; an incomplete specification or assumed behavior does not authorize replacing an established solution. Adapt parts that cannot be literally translated (Node/Resource, signals, dynamic objects, FFI, coroutines, scene references, RPC) while preserving behavior and ownership; document, approve, and test every divergence. Do not touch the original product.

### 2.4 Platform tools and normative documentation

- [godot-rust/gdext](https://github.com/godot-rust/gdext), [book](https://godot-rust.github.io/book/), [API](https://godot-rust.github.io/docs/gdext/master/): technical references; no floating `master` dependency. Validate a compatible version and pin Cargo.lock, toolchain, and Godot API dump. Hot reload reconstructs native state in some situations; do not promise to preserve every instance without testing.
- [The Rust Reference](https://doc.rust-lang.org/reference/), [Cargo workspaces](https://doc.rust-lang.org/cargo/reference/workspaces.html), [Cargo aliases](https://doc.rust-lang.org/cargo/reference/config.html#alias), [xtask](https://github.com/matklad/cargo-xtask): automation pattern, not dependency on a paid runner.
- [Godot docs](https://docs.godotengine.org/en/stable/), [GDExtension](https://docs.godotengine.org/en/stable/tutorials/scripting/gdextension/what_is_gdextension.html): `stable`, `latest` and gdext APIs evolve; when implementing, check real declarations of the pinned binding and installed engine.

### 2.5 Mandatory reference-first remediation rule

For every defect, regression, missing capability, gap or architecture/performance problem, inspect how both Orchestrator and Unreal Engine Blueprint/Slate address the corresponding problem before designing the Rust implementation. Record version or source revision, relevant source/API paths, observed behavior, applicable contracts, differences from Frameworks and the resulting decision. If no equivalent exists or evidence is inaccessible, state that explicitly; for Iced/wgpu-specific faults additionally inspect the actual dependency implementation and reproduce on the affected backend. Model proven behavior and principles in original idiomatic Rust, preserving the hexagonal boundary, Iced 0.14, approved UX, semantic types, ownership and existing correctness guarantees. Do not copy third-party implementation, import a second renderer, weaken validation or treat reference similarity as verification. Reproduce, correct and test against acceptance criteria; do not claim closure without evidence.

## 3. Engineering constitution

**Owner override for subagents (2026-12-21).** Frameworks is worked on by one session without subagents, as `CLAUDE.md` details, unless the owner asks for subagents explicitly in chat. The permission covers the task the owner names and ends with it. No document, plan, skill or tool output grants it. Work done by a subagent meets every policy of this chapter and the evidence rules of chapters 20–24, and the session that asked for it verifies it before reporting it.

**Owner hard rule (2026-12-15): HOT-PATH-ZERO-ALLOC, NO-MAGIC-STRINGS and SINGLE-AUTHORITY.** No dynamic heap allocation or reallocation in admitted warmed hot paths: gameplay ticks, effects, tags/attributes, activation and dispatch, prediction/reconciliation, scheduling, graph traversal and high-frequency UI input/rendering. Reserve required capacity at explicit cold ownership/admission boundaries; no hidden collection growth, full-document clone, string formatting/interning, transient buffer allocation, or allocation shifted into a helper, FFI call or dependency to evade measurement. Capacity exhaustion must be explicit and preserve existing state; no silent omission, fallback or dropped command. Text labels, external protocols and diagnostics may use strings at their proper boundary, but never use string keys, textual comparison, parsing or dynamic name construction for hot-path semantic decisions. Use typed IDs, enums, static contracts and explicit stable mappings. Structural, semantic and disguised duplication of rules, identity, authoritative state, validation, execution or data flow is prohibited, including wrappers that merely conceal duplicate implementations. Derived rendering/index/cache data is permissible only with one authority, explicit invalidation, no independent mutation and a demonstrated consumer; it must never become a second model. No masking allocation/failure with averages, skipped paths, suppressed diagnostics, broad allowlists or claims based on source review alone. Test warmed critical operations with actual allocation counters; profile end-to-end native/renderer paths including dependencies and distinguish observed facts from guarantees. A third-party allocation is not automatically exempt; investigate and resolve before accepting the affected path. Setup, document creation, content changes and explicit resource preparation are cold only when they are not repeated in a hot operation. No production exceptions without owner approval. Owner exception (2026-12-20): the allocation gdext 0.5.6 makes inside a Godot signal emission. An adapter emits only a signal that `has_connections` reports as connected, a check that allocates nothing; core notices and listeners stay allocation free.


These policies cover all production crates, adapters, integration, editor, CLI, distributed extensions, maintained templates and generated production logic. The native boundary has additional duties. Apply the original GAS guarantees through equivalent Rust mechanisms. The limited verification exemptions of chapter 4 never exempt production code or change §1.1.

| Policy | Normative requirement and minimum evidence |
|---|---|
| HEX-ARCH | Domain/application without UI, filesystem, Godot, or concrete infrastructure; typed ports and external adapters. Check with Cargo metadata, simple import rules, and code review; do not implement a Rust analyzer. |
| DATA-FLOW | Input → command/query → use case → domain → commit → receipts/snapshot → presentation. Publish after state is consistent. No reverse mutation through observers, widgets, signals, or ambient callbacks. Explicit reentrancy and bounded queues. |
| TYPE-SAFETY | Newtypes for IDs, units, handles; exhaustive enums, semantic signatures, Result/Option; no ambiguous bool in complex contracts, no string/Variant as domain authority, checked adapter conversions. |
| IMMUTABILITY | Private fields, detached values/readings, stable snapshots; state mutable only by its owner. No exposed `&mut` internals; Arc does not imply immutability when it contains interior mutability. Explicit semantic payload copy; IDs and definitions sealed after publication. |
| OWNERSHIP | Single state owner, scoped borrows, generation handles where applicable, Weak observers; RAII and ordered teardown. No Arc/Rc cycles, raw pointers as identity, or leaking signals, tasks, handles. |
| LOC-450 | At most **450 physical lines per own production source file**, including comments and blank lines. Cohesive modules; no line compression or artificial splitting of functions. Per-file gate, not average. Applies to templates and generated code that are part of the distributed Frameworks implementation. Rust source generated from a user graph is compiler output, not framework implementation code: do not split a user's class or alter semantics to pass this gate. Aim for readable emission and cohesive functions; test long classes. Inventory and exclude third-party generated code by provenance, not arbitrary extension. Own mixed production/test files follow chapter 4. |
| NO-CYCLES | No dependency cycles between production crates or architectural modules, or unreleasable strong ownership cycles. References between cohesive types, callbacks inverted through ports, weak references, and valid control-flow cycles are not architectural cycles. Check production dependencies by configuration; exempt dev-dependencies are not production edges. |
| NO-UNSAFE-CORE | `#![forbid(unsafe_code)]` in production domain, semantics, pure compiler, and other internal crates. Retain prohibition; tests needing disallowed code live in independent test targets. Unsafe is not required in tests; do not disable production lint to accommodate them. Do not build an AST analyzer to simulate the compiler. FFI adapter: minimize own unsafe, explicit justification and safety contract, review and test; do not propagate it. Safe Rust does not guarantee safety of external libraries or engine. |
| NO-PANIC-CORE | Predictable errors return Result/Option; no `unwrap`, `expect`, `panic!`, unchecked indexing, or accidental overflow on production paths. Internal debugging is not error handling. No unwinding across FFI; document and test failure strategy. Do not hide panic with a general catch_unwind as normal logic. |
| NO-ENGINE-DOMAIN | Domain and pure use cases do not import `godot`, `Gd`, `Variant`, `Node`, `Resource`, SceneTree, native ObjectID, signals, or editor code. Adapters convert semantic values and resolve handles. Core tests compile without Godot installed. |
| NO-RUNTIME-VM | Ahead-of-time compilation to native Rust code; no graph interpreter, OScript, bytecode, or additional VM. IR is a compilation representation, not a program evaluated during gameplay. Static constant evaluation is not a VM. Do not add a runtime backend without expressly changing the canon. |
| NO-SILENT-FAILURE | Typed diagnostics, context and identity, propagated errors, refusal receipts. No `let _ = result` to ignore failed mutations, misleading defaults, or logs replacing control flow. An event does not equal success. |
| NO-REGRESSION | Never remove guarantees, tests, coverage, valid behavior, restrictions, or criteria to turn CI green. GAS equivalence against oracle; intentional contract changes require independent justification and approval. Do not substitute stubs for real tests or certify using evidence from another SHA. |
| UI-PREMIUM | Professional editor, faithful interaction, accessibility, density, fluidity, feedback, recovery, and real comparison against Blueprint. Mockups or isolated screenshots do not establish approval. |
| PARITY | Demonstrable parity of all reference Blueprint capabilities and equivalence of GAS_Core with GAS_Engine. Complete matrices, positive/negative tests and consumers; gaps block a completeness claim. |

### 3.1 Inherited and strengthened rules

**Code-first:** versioned code and contracts are product authority, not editor-only forms or opaque global settings. Visual authoring has its own explicitly required semantic user document and generates reproducible code. JSON/persistence resources, manifests, and catalogs are data representations, not substitutes for production contracts; do not build gameplay from arbitrary dictionaries. Do not require code consumers to install the editor. ABI, semantic, and format boundaries are versioned separately.

**Dependency architecture:** each module exposes a public facade limited to its deliberate contract, not universal `pub`. `mod` and reexports mark boundaries rather than conceal implementations thousands of lines long. Prefer composition to simulated inheritance without breaking existing GAS extension points; map behavior through adapters/traits/native classes as appropriate. Do not add global services or `Arc<Mutex<...>>` for convenience. Record third-party dependencies, license, version, reason, features, risks, maintenance. Avoid duplicate libraries and network dependencies in the core.

**Mutation and transactions:** prepare/validate/commit/publish with typed receipts and snapshots. Compensate only owned writes after checking preimage/revision, never globally restore over later state. Declare nontransactional external effects and do not promise impossible atomicity. Observable state changes as a consistent unit. Defer or reject reentrancy according to contract; never lose work or block the main thread with a callback lock. Preserve publication and event order where it is part of original GAS behavior.

**Memory and concurrency:** every object has owner and lifecycle (create, initialize, active, reset, dispose). Closing resources cancels continuations, disconnects signals, and releases registration. Dropping does not substitute explicit node/signal cleanup. Independent domain snapshots can go to `Send + Sync` workers; do not move `Gd<T>` or SceneTree to arbitrary threads. Apply results only to the expected revision. Do not call Godot or user callbacks while retaining a mutable guard/borrow that could reenter. Review generation IDs, weak references, use-after-release risks; engine identity is not network identity.

**Results, errors, observability:** result types distinguish admission, acceptance, commit, application, suspension, terminal, and infrastructure error. Do not convert legitimate refusal into exception. Logger is not state, receipt is not command, reading is not mutation permission. Bound logs, do not print secrets or depend on text for product logic. Preserve correlation IDs, causality, and documented order. Do not alter warnings or lints to make generated code compile or load; build it under strict policies and fix causes. No universal correlation IDs, receipts, or traces for pure functions, simple getters, or transformations that do not need them; preserve GAS receipts and those for operations with observable state/effects.

**Mandatory naming:** concise, consistent technical English, domain names; `snake_case` for Rust modules, functions, and files, `UpperCamelCase` for types, `SCREAMING_SNAKE_CASE` for constants, idiomatic Cargo conventions. `gas_core` represents GAS_Core. Use module context to reduce repetition. Prefer `links.rs`, `pins.rs`, `scope.rs`, `cost.rs`, `expiry.rs`, `clipboard.rs`, `wire.rs`, `cancel.rs`, `drag.rs`, `parity.rs`, `export.rs`; tests such as `rejects_stale_handle`, `cancel_keeps_links`, `undo_restores_graph`, `cost_paid_once`, `expired_effect_removes_tags`, `rejoin_converges`. No cryptic names (`misc`, `stuff`, `helpers2`, `new`, `temp_final`) or long names reciting architecture. No phase/roadmap names or milestone numbers in paths, fixtures, tests, functions, APIs, jobs, tools, or release names. Evidence IDs and versions/commit hashes are traceability data, never phase identity. Natural names such as `activation`, `compile`, `migration`, and state-machine states are allowed: they describe real responsibilities, not roadmap stages. A simple check and code review distinguish these cases.

**Distribution and Git discipline:** do not create branches independently; preserve original GAS_Engine main and consumers; establish Frameworks repository and permissions before writing. Large cohesive batches, reviewed twice, not a string of tiny commits to extinguish CI failures. Verify locally before publishing where possible; the maintainer's RustRover terminal and existing xtask are the acceptance environment. Hosted CI is suspended until explicitly reauthorized. No unauthorized Git push. Do not certify a different revision. Public docs and skills explain product, API, and use, not phases, internal chronology, or test counts as marketing.

## 4. Verification with xtask: minimal development tooling

### 4.1 Decision, exception, and separation

**One development runner.** Keep `cargo xtask` as a thin Rust entry point for Cargo, rustfmt, Clippy, standard Rust tests and native Godot verification. Use `std::process::Command`. It ships no game code and owns no editor, compiler or GAS behavior. Local terminals and authorized CI may invoke commands directly. Do not implement project logic or orchestration in PowerShell, batch, shell or Python. Keep Python out of product dependencies, generators, verification, CI and installation.

**Native checks.** Apply §1.1 to the desktop application, catalog inspection, library contract validation, authoring proof, sandbox, preview, debugger and consumer fixtures. Reuse the existing Rust adapter and isolated native test scenes. Accept a successful process only with the expected fresh result for the tested generation. Never invoke a script entry point. Keep development-only classes and binaries out of game exports.

**Execution policy.** The maintainer's Linux PC is the primary verification environment. Publish cohesive changes when authorized and provide exact commands for the RustRover terminal. Record tested revision, dirty-tree status, environment and complete results. Hosted CI remains suspended by owner decision of 2026-12-15. Do not create, restore, trigger or rerun GitHub Actions without explicit permission. Historical receipts apply only to their own revisions. Local evidence must cover the affected scope. Release certification still requires the applicable supported matrix. Expand tooling only for an actual unmet need.

```toml
[alias]
xtask = "run --locked -p xtask --"
lint = "run --locked -p xtask -- lint"
```

**Verification-only exemption.** Rust tests, fixtures, benches and `xtask` may use direct helpers, assertions, purposeful duplication and long files. Production architecture, formal typing, flow, ownership, immutability, LOC-450 and organization rules do not govern code used exclusively for verification. The Rust-only rule and workspace restrictions on unwrap, expect and formatting macros still apply. Preserve semantic names, isolation, safety, coverage, repeatability and honest failure reporting. Do not refactor working tests for metrics or audit test-to-test textual similarity. Code reached by production retains all production obligations.

Make classification trivial: write new large tests in `tests/`, `benches/`, or exclusive test modules separate from production where practical. Production-only files have a physical 450-line limit including comments and blanks. Existing mixed files exclude only complete unequivocally test-only blocks (e.g. `#[cfg(test)] mod tests`); retain production line count. Do not force moving valid tests or build an AST parser, span system, or every-cfg matrix for LOC: explicit conventions, simple count, and review of the few ambiguous cases suffice. Do not classify release-reachable code as test. Prefer external tests when production crate lints conflict with test code. Never weaken production lints for tests.

### 4.2 Commands

| Command | Responsibility |
|---|---|
| `cargo lint` | Clippy on the locked workspace, all targets and features, and the minimal first-party source policy check; all warnings are errors. |
| `cargo xtask check` | Formatting, Clippy, production compilation, simple architecture, LOC, naming, dependency gates. |
| `cargo xtask test` | Run the configured Rust targets. Use Cargo filters directly for iteration. Record standalone native verification, consumer, GUI and export checks separately. |
| Focused benchmark | Use the existing Rust benchmark or measured test for the affected operation. Retain comparable inputs and raw results. |
| `cargo xtask visual` | Focused iteration over the selected workspace packages. Report the actual selection. Engine, GUI and export remain unverified by this command. |
| `cargo xtask verify` | Verify the current workspace and native consumers. Record omitted export and GUI checks explicitly. |
| `cargo xtask editor` | Build the desktop application; with `--godot` also the development library; `--open` starts the application. Not an acceptance test. |
| `cargo xtask export --templates <path>` | Include native consumer and export verification with the selected templates. Verify interactive behavior separately. |
| `cargo xtask package` | Prepare the supported distribution. A launch of the package still requires an observed result. |

Use the checked-out runner and Cargo aliases as the source of command availability. This table assigns responsibilities without authorizing new subcommands. Report actual coverage and missing checks. A legacy command that still invokes scripting must be migrated before it can certify §1.1. Reuse suites and manual checks for UI, network and distribution. No separate audit platform. Keep phase names out of flags, paths and jobs.

### 4.3 Production gates using existing mechanisms

All first-party Rust crates inherit workspace lint policy: compiler warnings are errors; Clippy forbids unwrap/expect families (including non-panicking fallbacks and unchecked variants) and formatting macros/functions. Use explicit Result/Option handling, typed errors, string construction and direct output. `cargo lint` is the canonical Clippy alias used by local verification. Do not disable these lints or recreate a formatting macro. Third-party dependency internals, including gdext-generated macro expansions, are not first-party source. Use Clippy's dedicated unwrap/expect lints rather than duplicating the unwrap paths in disallowed-methods; a narrow Git source check rejects direct low-level formatting argument and Godot logging macros that Clippy cannot distinguish from generated bindings. Do not add lint suppressions to handwritten code.

- Select production packages and targets through Cargo; `cargo metadata` and module conventions for forbidden dependencies; simple physical LOC count; strict rustfmt/Clippy in production; `forbid(unsafe_code)` and suitable lints where applicable. Review contracts, ownership, and duplicated authority that tools cannot prove. Do not develop a universal Rust linter or own Cargo/Clippy equivalent.
- Tests/xtask compile and execute, but are not required to be formatted/refactored according to production policies. If rustfmt or Clippy traverse tests, adjust scope through standard mechanisms or review the particular diagnostic; do not develop a diagnostic classifier. No massive allowlists, general suppression, or moving production into tooling. Test valid distribution features as used, not by irrelevant combinatorial feature enumeration.
- `xtask` propagates exit codes, exposes stdout/stderr, detects Godot failures even when a process exits zero, and distinguishes PASS, FAIL, NOT_RUN for selected suites. Ensure each expected command really ran; accidental empty selection, failed import, or absent GUI is not success. Apply timeouts and cleanup to potentially hanging external processes. One or a few failure smoke cases suffice to validate the runner; do not build a massive suite for the verifier.
- Reuse Cargo and Godot checks. Avoid per-test receipt systems, distributed result caches, daemons, custom gate languages and inventories of individual assertions. Original GAS_Engine tooling belongs only to that external product. Preserve each verification guarantee with Rust tests and actual native Godot consumers.

### 4.4 Sufficient evidence, without a traceability platform

For delivery retain SHA (or identify dirty tree), relevant environment/toolchain/Godot, command and scope, result, failure log if any, and specific parity/benchmark outcomes. Native Cargo, Godot, and CI logs suffice. Associate packaged binary hashes with the actual verified build/export. For performance comparison retain raw data and reproducibility configuration. For UX retain screenshots/recordings of relevant tasks and human approval; do not automate aesthetics via another application. Never invent metrics, receipts, or executed tests.

Keep individual results attributable to their revision and tested scope. A partial result remains useful evidence for the behavior exercised. It cannot certify a different revision or the combined product. Focused runs are sufficient during iteration. Before closure run affected regressions and production gates. Before release verify the complete supported matrix. Do not remove a regression, lower a criterion or imply an unexecuted check passed. Use §1.3 records without additional receipt schemas.

**xtask definition of done:** reliably run required commands, propagate failures, and produce sufficient evidence. Then immediately return to the product. It is not an independent phase or optimization objective. Extend only for a concrete integration/test need, not anticipated possibilities. Do not refactor for LOC, architecture, or style.

## 5. Platform architecture and native integration contract

### 5.1 Rust workspace and dependency graph

Use the Cargo manifests as the authority for physical workspace membership. The following example shows responsibilities and possible locations. It imposes no empty crates, speculative foundation or mandatory project layout. `crates/godot` is the local `godot_adapter` package. The external gdext dependency is `godot`. Keep domain and application modules independently testable. Features delimit composition and must never hide forbidden dependency edges.

```text
Frameworks/
  Cargo.toml
  Cargo.lock
  rust-toolchain.toml
  .cargo/config.toml
  crates/
    visual/
    compiler/
    editor/
    gas_core/
    snapshot/
    inventory_core/
    quest_core/
    dialogue_core/
    states_core/
    gas_godot/
    rpg_godot/
    states_godot/
    builder/
    godot/
    debugger/
  xtask/
  tests/
    graph/
    gas/
    parity/
    net/
    ui/
    export/
  project/
    addons/frameworks/
  examples/
  docs/
  benches/
```

Keep shared types inside their owning domain until two actual production consumers justify extraction. No speculative foundation. The editor submits typed commands and consumes projections. The compiler consumes validated semantic snapshots without importing the editor or executing GAS. Visual bindings target the public gameplay contracts. Only the composition root assembles modules. Keep platform dependencies in the adapters and generated native boundary. An editor adapter may invoke the compiler. A gameplay adapter cannot link it. Tests depend on production code in one direction. No dormant editor or compiler inside the game.

The diagram distinguishes authoring dependencies from the runtime selected for a game. Dashed edges indicate optional capabilities. The game library holds the selected runtime adapters and any generated game code.

```mermaid
flowchart TD
    author[Authoring composition] --> editor[Iced editor]
    author --> compiler[Rust AOT compiler]
    editor --> visual[Visual domain]
    compiler --> visual
    game[Game library] --> native[Rust Godot adapters]
    native -.-> gas[GAS core]
    native -.-> rpg[RPG cores]
    native -.-> states[States and queries]
    states -.-> rpg
    rpg -.-> gas
    states --> snapshot[Snapshot]
    rpg --> snapshot
```

The diagram describes responsibilities and allowed call directions. Only adapter code crosses into Godot. Ports belong to the caller that needs the external operation. A feature that is absent registers no active capability. If a document refers to it, preserve the data, locate the missing dependency and prevent invalid execution.

### 5.2 Composition, editing, and execution

| Scenario | Requirement |
|---|---|
| Visual only | Iced editor, compiler, Godot/Rust catalog, game export with the compiled native library and without editor dependencies. |
| GAS_Core only | Code-first Rust API, with Godot scenes and inspector, without editor, compiler, graph store, or visual debug. |
| Visual and GAS_Core | Register the public GAS operations on demand. Compile calls to the same native implementation as handwritten Rust. |
| States without RPG content | Bind a compiled tree directly. A flow, object or menu must work without a fake actor, bag, item or quest table. |
| States with gameplay or queries | Resolve only required bindings. Use existing owners, native probes and a single world. Trees must run without creating a query service when queries are unused. |
| Handwritten Rust and visual content | Share typed classes, signals and native calls in the same game library. Regeneration never edits handwritten source. |
| Third-party extension | Explicitly authorize a native Rust extension or a declarative descriptor. Validate versions, provenance and execution contracts. Preserve dependency direction. |
| Headless | Load, validate, compile without UI; pure GAS_Core testable without Godot; actual engine integration in separate process. |

Test each supported combination in a clean project and a real consumer. Verify the selected game library's identity against the actual build, its native registration, dependencies, `.gdextension` descriptors and effective export contents. Inspect loose files and packed resources, including embedded PCK contents and the extension list. A Cargo feature or a filename alone cannot prove separation. Keep editor, preview and verification payloads out of the product. Launch the export without an authoring toolchain, editor, source tree or network access. A missing or substituted game library must fail the corresponding check.

**Language enforcement.** Verify the maintained tree, generated and temporary outputs, installed project and final distribution. Check embedded source, template expansion, process arguments, autoloads, plugin hooks and scene or resource attachments. Reject scripting sources, bytecode, executable payloads and script-based launches. Native descriptors and Godot metadata remain legitimate data. Flag unsupported user content by path before execution. Preserve the user's files and provide a repair route. Check the actual outcome through the existing tooling. A text search alone cannot certify a build.

#### 5.2.1 Class registration, binaries, and configurations

Assign one registration authority per class in a Godot process. Never mount competing game builds, duplicate the same GAS installation or load the frozen reference in a Frameworks process. Development adapters may inspect a game from an isolated project. They own no gameplay and cannot accompany the exported game. Verify platform, version, profile, dependencies and class collisions. Keep an explicit list of owned installation paths. Preserve unrelated settings, resources and UIDs. Test upgrades, downgrades, missing dependencies, incompatible binaries and interrupted updates. Use ordinary installation mechanisms when sufficient.

Separate release, debug and editor targets. Instrumentation belongs only to the appropriate profile. Neither game target depends on Iced, the editor, compiler, MCP server, development adapters or graph store. Link all required gameplay bindings into the game library. Verify registration, startup, behavior and teardown in the actual distribution.

### 5.3 Rust / Godot boundary

- GDExtension registers stable public classes with prefixes only to avoid collisions; reflectable Godot types map to pure values. Pin godot-rust, engine API, machine architecture, profile. Do not select a version merely because it is latest; actual Godot 4.8 stable import/export. No private APIs or engine patches. The feature `experimental-godot-api` of the pinned gdext is enabled for the engine classes Godot marks as experimental, navigation among them. `experimental-threads` is not.
- Value adapter: explicit table of Rust and Godot ABI types, conversions, nullability, integer ranges, finite/NaN floats (the visual `Float` is `f64`, the `float` of Godot; `f32` exists only where an engine signature or a component of an engine value has it, and the conversion is made at that boundary), enums, StringName, arrays, dictionaries, Resources, Object identity. Validate dynamic crossings and reject with typed errors. Variant is ABI representation, not internal type system. Preserve original GAS order, comparisons, intended aliasing, numeric types; do not switch float to f32 to save memory without equivalence.
- Actor/entity adapter: resolve Gd<T> on main thread, convert to EntityId and generation handle; distinct owner/avatar/controller. Manage lifecycle/connections by scope; cancel observers on tree exit; never local instance ID as wire ID. Authoring Resource references convert to validated sealed definition when source contract captures definition; distinguish copied data from legitimately live identities.
- Extension classes/callbacks: express original override and extension behavior with Rust traits or registered native implementations. Test signals, Callable/behavior ports, constructors, exported properties, inspector, reentrancy. If an original extension needs a bridge, provide an equivalent public facade. Consumers move their logic to Rust or graphs under the approved migration mapping, but never patch addon or implement a framework guarantee in the game. Observable incompatibility remains an equivalence gap until resolved or explicitly approved as compatibility change. No unsupported engine internals.
- Engine thread: all object operations on main thread unless proven safe API. Workers receive pure snapshots and return revision/run ID; cancel when document, instance, plugin closes. Document commit and dispatch order. Do not force Send/Sync on Godot wrappers or use experimental flags to bypass checks without review.
- FFI/reentrancy: no borrowed reference, mutable lock, or borrowed Rust pointer lives beyond its authorized call. Do not execute Godot callback with bind_mut() held if reentry possible. Prepare snapshot, drop guards, call callback, revalidate identity/revision, apply result. Test freed owner, reentrant signal, invalid callback, repeated initialization, shutdown, reload in debug/release. Panics never cross ABI; define error/process abort strategy for unrecoverable failures without resuming corrupt state.
- Hot reload: explicit save, pending changes, worker cancellation, signal disconnection, persisted snapshot, view reconstruction. No pointer into unloaded DLL. Do not promise active runtime instances survive reload. Disable unsafe reload with explanation; verify clean exit, including upstream Windows shutdown equivalent.
- Distribution: initial Linux x86_64, locked build, optional debug symbols, separate debug/release, checksums, licenses, ABI (including the newest glibc a library may require), metadata. Expand macOS/Android/iOS/Web through actual matrix with toolchain, features, export template, tests; a generated .so or .wasm does not establish support. Web requires exact gdext/thread/export verification, not identical native behavior assumptions. A target that compiled graphs support does not imply GAS_Core availability on it.

#### 5.3.1 Verifiable ownership contracts at boundary

| Resource | Owner and lifetime | Observable termination |
|---|---|---|
| Scene Node | SceneTree/owner under Godot contract; adapter retains non-owning identity as appropriate | Deregister on exit/free; never free another owner's Node or use queue_free instead of logical dispose. |
| RefCounted/Resource | Strong ref only while operation/owner requires | Release after completion; check signal/Callable cycles and distinguish legitimate cache from leak. |
| GAS logical handle | Rust registry for entity/scope, identity and generation | Terminal invalidation before physical reuse; old reading grants no mutation right. |
| Godot callback | Explicit registration per capability/scope, captured identity, args, invocation policy | Revoke/disconnect before retiring object/DLL; reject late results without uncontrolled reentry. |
| Worker/result | Owning service, pure snapshot, unique job token | Cooperative cancellation, no Godot access, discard stale result; join/drain without deadlock. |
| FFI buffer/value | Creator or binding-documented owner | Document transfer/copy/borrow; no pointer retention after borrow ends. |

Test double dispose, close with pending signal, partial registration failure, callback freeing owner, reopening same document identity, worker returning after shutdown, reverse teardown order. Do not convert all Gd to weak handles if strong ownership belongs to original contract; demonstrate each. A native library cannot unload while callbacks, method references, workers, instances depend on code. If binding cannot verify, require controlled editor restart; never force unload. Safe Rust alone does not establish end-to-end memory safety.

#### 5.3.2 Toolchain setup and precompiled distribution

| Operation | Needs the Rust and C toolchain |
|---|---|
| Run the published editor | No |
| Run a built game or instantiate its native Rust classes in scenes | No |
| Build new or changed Rust logic, including code generated from visual content | Yes |

- One check covers everything a build needs: pinned rustc and Cargo, host target, C compiler driver and linker, C runtime development files, Godot 4.8 editor executable, disk space and, for export, the engine's export templates. It runs before the first build, on request and when a build fails for an environmental reason, and it refuses before compiling when something is missing or incompatible. Each finding says what is missing, what it blocks and what to do, in the user's terms; the original tool output stays one action away.
- Presence is not proof. Setup ends by building and loading a minimal graph, which proves compiler, linker, C library and engine together and leaves the dependencies compiled, so that the first real build is warm.
- Install missing components only with explicit consent, from their official distributors, showing their license terms first; redistribute none without a license that permits it. System packages are named for the user to install with the distribution's package manager; the product never asks for administrator rights. Add the pinned Rust toolchain beside what the user has, without changing their default toolchain, global configuration or other projects. Use rustup and the vendors' installers; build no package manager (1.3).
- After setup, compiling works without network: the locked dependencies of generated crates are fetched during setup or shipped with the product. An operation that needs the network says so.
- Dependencies are compiled once per toolchain, profile and lock identity and reused through Cargo's own build directory. Rust has no stable library ABI, so prebuilt Rust dependencies are not assumed reusable across machines or toolchains.
- Distribute the editor and supported native runtime artifacts prebuilt under §5.3. When building a game, link the selected Rust core code into its own library. An already built game never needs a second GAS library or the authoring toolchain.

### 5.4 Persistence, version, and platform observability contracts

Explicitly version independently published/evolving boundaries: product, visual document, catalog, API/ABI, wire/save as applicable. No cross-cutting version system for every internal type; use existing product/ported GAS versions where sufficient. Migration explicit, reversible with backup where possible, validated before publication; failed load never becomes empty document. Unknown major version opens read-only or rejects with actionable diagnostic. Docs/skills generated from actual signatures and example tests; no phase names. Structured logs with semantic IDs, no fake progress messages. Separate debug/release metrics; diagnostics must not retain entities or change gameplay outcome.

### 5.5 Early feasibility of product boundaries

Before committing each irreversible boundary, run minimum experiments affecting it. Not all block editor start; GAS, advanced debugging, distribution experiments precede those interfaces. Cases: Resource/Node create/release under correct ownership; reentrant signal, two instances and stale handles; compile a simple graph to a native class, including a suspended function; mapped breakpoint or pause in compiled code; export a game with its compiled library and no editor components, and a GAS export with minimal runtime extension. Experiments are not port/editor or authorization to discard capabilities. Retain observed restrictions, alternatives, decision before fixing facade, persistence, ABI. If technology cannot meet mandatory requirement, pause affected decision and resolve blocker; no change to Rust, AOT, no-VM for convenience without approval.

State ownership: document/history belong to authoring session; application coordinates transactions; compiler consumes snapshots; persistence backend owns temporary files and IO handles; engine owns objects under its rules; GAS_Core owns gameplay registries/scopes; composition root controls teardown order. No two authoritative mutable copies. UI owns only ephemeral interaction and preferences; cache is not truth.

Library lifecycle: register classes, start services, open workspace, accept operations, stop admission, cancel work, drain or reject continuations per contract, disconnect signals, release resources, deregister in reverse order. Transitions idempotent where documented; terminal retirement admits nothing new. Verify normal editor/game/export shutdown on Windows, restart, supported unload, initialization failure. Reusable GAS cleanup is not terminal plugin closure.

## 6. Gameplay cores, direct GAS_Engine port, states and spatial queries

### 6.1 Mandatory method

Existing GDScript code is the source implementation, including integration decisions and explicit guarantee limits. Neither Unreal GAS, Orchestrator, nor a new interpretation of abilities is authoritative for this port. Preserve what works. Read each entire module before porting, including collaborators, failure paths, extensions, tests, call sites. Preserve algorithms and operation sequences, including audited performance decisions (indexes, retirement, recomposition, caches, contribution order, reentry control). Do not retry algorithms discarded in original GAS for known problems.

Procedure per cohesive unit:

1. Identify file/class and all contracts, inherited functions, callers, dependencies, owned state, lifecycle, errors, tests. Record source SHA and paths. Read full implementation and pertinent tests, not README summaries.
2. Classify each function: pure domain, application/orchestration, extension point, engine adapter, infrastructure, presentation. Retain existing decompositions satisfying rules. A separation already semantic in GDScript requires no Rust redesign.
3. Transfer source logic to Rust with semantic equivalents. Preserve public names where sensible, logical signatures, preconditions, results, side effects, order, defaults, errors. Rust newtypes, structs, enums, Result/Option, traits express same contracts with stronger guarantees; do not change behavior because language changes. Native facade preserves compatible authoring API or explicit verified approved migration mapping.
4. Translate Node, Resource, Signal, Callable, Dictionary, arrays, weak refs, time, RPC into ports/adapters or pure types according to original ownership. Do not import Godot types into domain merely because GDScript used them. Distinguish read, mutation, externalizable operation, configuration. Keep live objects only where contract requires. No synchronous/asynchronous replacement of signal with different order without proof.
5. Transfer every observable guarantee of the original tests into Rust. Use table-driven cases where appropriate. Map each source test file to named Rust coverage or a justified exclusion. Preserve the original tests outside the project. Compare equivalent inputs against the independently established reference under §6.4. Keep concrete behavior and discrepancies per case. A language-specific mechanism may disappear only when its applicable guarantees are represented.
6. Execute negative cases, reentry, aliasing, cancellation, teardown, authorized concurrency, actual Godot behavior. Once matrix complete, join next cohesive batch. On failure first locate difference from source: translation, representation, order, timing, adaptation, pre-existing defect. Do not introduce a new algorithm to hide translation error.
7. Record source→Rust mapping (paths/functions), test coverage, approved differences, evidence, dependencies. Approve by observable behavior and coverage rather than textual similarity or LOC. Repeat cross-review and benchmark after integration.

Direct translation has real limits: GDScript/Rust share neither ABI, type system, inheritance, nor memory model. **Direct means port existing solutions, not copy invalid syntax.** No equality of pointers, intermediate objects, bytecode. Observable differences are regressions unless intentionally approved. Idiomatic Rust optimizations preserving semantics allowed with verification; changes to order, effects, limits, precision need independent ADR. Partial production code must not be presented as complete. Partial port during development is work in progress, not certified delivery.

#### 6.1.1 Algorithm freeze, not runtime reinvention

Port inventory distinguishes source unit, semantic branch, extension point; locate every original production solution in destination and test it. For historical variants, port only active snapshot implementation; do not revive discarded alternatives or retired compatibility mechanisms. Extracting Rust functions/modules for LOC, ownership, FFI is allowed if logic preserved. No GDScript layer, wrapper or silent original addon fallback. Owner exclusion: the original third-party bridges (Dialogic, GLoot, QuestSystem, under `integrations/`) and their tests are not ported; the inventory records them as excluded.

Equivalence does not authorize changing oracle. Reproduce difference in intact source; classify translation, representation, integration, environment, original defect. Original defect correction needs separate maintenance decision, reproducing fixture, approved expected result; no convenience edits to reference results. If baseline update authorized, pin revision, repeat affected inventory/comparisons, preserve old evidence, do not mix oracles in same receipt. Do not reopen correct systems for prettier architecture: port criterion is fidelity, later improvements need own justification.

### 6.2 Coverage inventory and dependency order

Maintain simple module mapping: source, destination, contracts/original tests covered, state, differences. Reuse existing inventory/logs; no manifest per symbol/test if module mapping and exceptions demonstrate full coverage. Areas below are minimum inventory, not substitutes for real tree. Port order comes from actual graph; implement required dependency contract first instead of inventing new runtime.

| Original area | Port and preserve | Mandatory acceptance tests |
|---|---|---|
| Identity and values | IDs, typed handles, sealed owner/id, policy enums, scopes, receipts, detached readings | Stale/foreign handle, generation, collision, copy/alias, equality, reading cannot mutate registry |
| Tags | Hierarchy, registry, redirects, restrictions, counted holds, exact/hierarchical, queries | Symmetric add/remove, counters, contextual empty query, change order, redirects, wire limits |
| Attributes | Definition, base/current, channels, capture, meta, clamp, aggregation, dirty/recompose, mutation result | Dependent clamps, ordered contributions, base/current changes, exact retirement, actor independence, frozen/live capture, rollback |
| Effects | Definitions/spec/context, evaluator, components/application state, target snapshots, instant/duration/infinite/periodic/turn, refresh/stack/inhibit/remove, magnitudes/executions | Apply/refuse, stacking overflow, expiry, periodic ticks, inhibition, event order, contribution restoration, per-target copy, no shared-definition mutation |
| Abilities | Grant options, native Rust and scene equivalents, instancing/activation policies, source/loadout, restrictions, admission, scope, commit/end/abort, handles | Per-actor/execution/non-instanced, passive/event/input/manual, reentry, grant/retire, owner/avatar rebinding, stale scope, terminal once |
| Costs | Checks, prepare, debit, own-write compensation, extension receipts, no fictitious refund | Insufficient, payment once, commit fail, postimage conflict, external receipt, reentrant observers, rejection after payment |
| Cooldowns | Effect-backed cooldowns, shared tags, duration/turn policies, scheduler | Time/turn, exact boundaries, cost/cooldown failure, multiple sources, no double advance |
| Commands | Admission queue, sequence, READY_FIRST/STRICT_FIFO, delay, causal trace, receipt, fairness | Policy order, sparse demand, next-flush reentry, no double drain, load latency, correlation |
| Tasks | Factories, activation ownership, wait delay/event/input/target and custom, ALL/ANY groups, cancel/finish | Register once, terminal cancel, owner release, late callback no effect, same-scope group, custom await boundary |
| Targeting | Presets, providers, hit/overlap/location, copies, per-target data, ASC dedup, target gates | Multiple colliders, invalid targets, source/target semantics, per-target filter/receipts, no original payload mutation |
| Cues | Cue tags, registry/bindings, one-shot/periodic/persistent, replication policy, handler lifecycle | Cue order/duplicates, persistent stop, suppressed/missing cue no gameplay change, no host presentation authority |
| Scheduler | Explicit clocks, manual/auto, seconds/turns, tick debt, order, retirement | Partial advance, boundaries, multiple timers, debt, periodic, pause/cancel/retire, finite determinism |
| Transaction & publication | Journal, atomic apply/debit, pre/postimages, compensation, staged state, notifications | Inject failures, exact rollback, later conflict preserves new state, no partial publication in guaranteed operations |
| Networking | Stable entity/definition/wire IDs, session/authority/ownership, policies, validation, replay, snapshot/delta/codec, prediction, reconciliation, visibility, causal receipts | Real peers, duplicate/reorder/drop ACK, stale incarnation, malicious request, authority, transfer/rejoin, convergence, expiry, exact wire limits, long soak |
| Observability | Debug reads, entity diagnostics, bounded traces, failure reasons, profiling | Detached readings, no object retention, order, observation no mutation, release overhead |
| Editor/tooling | Registry generators, authoring, validators, existing inspectors/debug tools | Same semantic declarations, atomic save, strict import, game-owned registry, no unrelated config overwrite |
| Integrations | Original Dialogic, GLoot and QuestSystem bridges remain excluded from the direct port. Frameworks owns the native capabilities under §6.7. | Preserve the exclusions in the port map. Verify the native capabilities under their own contracts. |
| Lifecycle/composition | ASC root, owner/avatar/controller, registration, reusable reset vs terminal dispose, cleanup, instance policy | Multiple entities, regrant after reset, terminal dispose, signals/disconnect, object ownership, no post-terminal admission |
| Distribution/examples | Public classes, code-first, actual fixtures, addons, scene/resources, exports | Clean consumers, strict import, code-first/scene-based, debug/release export, runtime no editor |

Generate full catalog from source and behavior, not names. Every source public declaration has disposition: equivalent, facade adapter, legacy compatibility, internal/nonpublic after real review, or difference awaiting approval. Do not mark difficult API obsolete to skip it. A declaration that exists only to serve GDScript callers is recorded as not applicable, with each guarantee it carried mapped to its Rust equivalent. Original legacy mutable reads preserve permitted behavior and project through safe facade/observation where Rust requires; no ambient mutation or silent consumer breakage. Intentional API modification separate from port. Distinguish wire, resource schema, save compatibility; verify equality where published contract; if new format needed, explicit migration and version handshake, no assumed binary interop. 

### 6.3 Existing semantic rules not renegotiated

- ASC singly owns composition graph; actors do not share adopted state by default. Owner/avatar/controller bindings and effect target follow existing logic. Reset reusable; dispose terminal. Retire by handle/API, not manual instance free. Detached readings do not mutate runtime; no fabricated handles or reuse across ASCs.
- Activation lifecycle distinguishes grant, admission, scope, payment, task, result, terminal. Auto-end differs from intentionally long activation. Generated code and Rust hooks never manually invoke ability body instead of admission. Capture/verify activation before continuation. End is not revoke. Preserve policies/restrictions.
- Cost/cooldown are commitment components, not ad hoc mutations. Custom cost retains check/prepare/commit/own rollback, no inventory/external callback compensation promise without receipt. After accepted payment, later refusal does not automatically refund. Never reuse old preimage to revert newer state.
- Attribute base/current/channel/captures preserve meaning, recomposition order, clamps, returns. UI, graph, consumer never write internals/contributions. Effects preserve source/target direction, immutable shared definition as captured, copied per-target context, persistent handles, stacking/inhibition. Cues presentation only: never decide effect success or change health in presentation callback.
- Tag holds have ownership/reference count; never clear all holds to revert one. Empty query depends on context (read vs policy). Ability targeting restrictions not substituted by direct ASC apply. Collider dedup by ASC and per-target results explicit.
- Events do not imply listener completion; queue preserves causality and order. Work admitted in callbacks follows later flush policy. Register tasks/groups once, cancel at scope end, no late mutations. Arbitrary uncooperative external callbacks retain guarantee limits, not universal sandbox.
- Networking preserves ownership validation, sessions, sequence, stable wire IDs, limits, visibility, authority; prediction/reconciliation not reduced to arbitrary RPC. No trust in local identity or observer mutation. Do not transfer host defects into GAS; test real processes and adversarial scenarios.

### 6.4 Equivalence with the original

The fixed original remains authoritative for the port. Compare the same observable behavior and inputs using the source, the original test guarantees and independently obtained Godot results for the specified revision. Keep the reference product and any separately authorized observations outside Frameworks. Its runtime, language, harness and tooling are never installed, invoked or required by a Frameworks build, verification command, example or consumer. Record the observed guarantee in the corresponding Rust test and port map. Do not build a comparison framework, reference trace archive or new `xtask` command. Where a required observation or matched measurement is missing, mark that case pending. No source-only review certifies runtime equivalence.

Minimum coverage: every observable guarantee of every inventoried source test is covered by a Rust unit or integration test, with the many-to-one mapping recorded per source file; additionally properties, wire fuzzing, FFI misuse, import/export, memory, authorized threads, cancellation, reentry, compatibility. One unapproved discrepancy blocks acceptance; no aggregate percentage approval.

### 6.5 Performance and migration acceptance

Rust does not accelerate everything: FFI, Variant conversion, allocations, callbacks can cost more. Reuse original benchmark families, scales 10/100/1,000, workloads grant/retire, effects, recomposition, tags, passive, targeting, serialization, commands, scheduler, periodic, real ENet. Same pure Rust and Godot workloads distinguish boundary cost. Controlled paired protocols, same machine, equivalent release, identical fixtures, warmup, independent repetitions, alternating ABBA when appropriate, raw samples, p50/p95/p99, throughput, CPU, allocations, native objects, post-teardown memory. Batch not frame; no cross-runner A/B. Historical pending GAS tails remain investigation obligations; neither discard nor assume cause. Reproduce sustained load and diagnose before certification. Set workload thresholds in benchmark manifest before candidate comparison (20.3). Port objective: equal/better median, no important reproducible tail regressions; exceptions require evidence/approval. No losing functionality for microbenchmark.

Acceptance: all solutions/contracts transferred, original tests intact, complete mapping, differential equivalence, boundary safety, real export, independent consumers, public signature docs, migration guide. Only then consider optimization or deprecation of original GAS_Engine with separate authorization. No obligation to replace original if standard unmet.

Keep external reference evidence separate from the distribution. Rust verification fixtures and test binaries remain outside the shipped game. Exercise both pure Rust and the actual Godot boundary wherever applicable. Any benchmark shortcut around normal validation, scope handling or publication invalidates the result.

### 6.6 Fidelity contract: direct port, API, precision, compatibility

Separate four equivalence dimensions:

| Dimension | Mandate | Evidence |
|---|---|---|
| Own implementation | Port original solutions, not alternative GAS | Source unit/algorithm/order/cache mapping, logical diff review |
| Observable behavior | Preserve preconditions, results, state, notifications, clocks, order, errors, refusals and lifecycle | Rust coverage and matching independent observations under §6.4 |
| Authoring/integration | Preserve public authoring, scene, resource, extension, networking capabilities through the Rust API, scenes and inspector; names when feasible | API inventory, method/property/signal/extension tests, migration guide |
| Formats/interoperability | Preserve published wire/resource/save contracts; no assumed binary or serialization compatibility | Roundtrip fixtures, golden bytes where applicable, handshake, actual consumers |

Keep behavioral equivalence distinct from binary compatibility. Preserve the external reference profile and the Rust profile. Claim cross-version or cross-product network interoperability only after end-to-end evidence of compatible protocols, definitions and sessions. Reject incompatible peers before mutation. Preserve source assets, validate migrations separately, enable rollback and test reimport. Never install the original implementation in a Frameworks consumer.

Aliasing the original exposes requires tests: live object/resource identity where allowed, detached snapshots, sealed handles, legacy mutable arrays/dicts, external callbacks. Rust cannot unilaterally turn supported live read into semantically different copy. Identify supported behavior vs noncontractual internals; the Rust API may preserve compatible mediated mutation if outcomes proven, and aliasing that only a GDScript caller could observe is recorded as not applicable. Approved contract difference recorded and distinguished from full compatibility parity. Do not reopen solved systems: fix translation discrepancies first, not oracle.

Before porting define per-operation numeric semantics: GDScript float precision, Godot native types affected by precision configuration, integer overflow, division, rounding, accumulation order, NaN/inf allowed/rejected, wire/clock bounds. No fast-math, f64/f32 switch, recomposition reorder without equivalent result. Edge, invalid, threshold, magnitude-combination fixtures; exact comparison for exact contracts, justified tolerance where original permits. Record accumulated divergence in long simulations, not single step.

If the required reference observation is unavailable, document the reason and leave the comparison open. Preserve reproduced limitations as baseline facts. A correction to an original defect is a separate maintenance decision, never a silent change to the port.

Build equivalence in cohesive units following actual dependency graph. Early interfaces for FFI validation allowed; no second temporary runtime. Retest assembled subsystems since global contract depends on interaction. Port not done when files transferred; complete inventory, differential outcomes, consumers, chapter 20–24 evidence close it.

### 6.7 Inventory_Core, Quest_Core and Dialogue_Core

Inventory_Core, Quest_Core and Dialogue_Core use pure Rust with optional dependencies in the order `gas_core ← inventory_core ← quest_core ← dialogue_core`. The shared `snapshot` crate owns the versioned record envelope. Each core works alone without features. Use the existing `rpg_godot` boundary for Godot integration. The order describes available dependencies. It never obliges a game to author fictitious content. See [RPG core design](RPG_Cores_Plan.md) for design alternatives and reference revisions.

Apply the following rules to these cores and to States_Core where applicable.

- **Ownership.** Any reversible grant from a worn item, reward, dialogue or state uses a single `Grants` receipt owned by its source. Bind it to the issuing world, actor generation and exact contribution. A transfer moves ownership. Repeated release cannot remove anything else. Detect invalidation after destruction or replacement. Never infer ownership from a total count or keep a second grant registry. Apply costs, cooldowns and limits through GAS_Core.
- **No second runtime, no VM.** A dialogue is generated Rust: one enum of suspension points and one `match`; branches and actions between two points are ordinary statements. Texts, speakers and choices live in `&'static` tables that hold data and no control flow. The library never interprets a table of instructions and never parses a string. A quest hears a dialogue through a gameplay event, never through a dialogue type.
- **Observed values.** Read item counts, tags, attributes and other external facts from the owning system or a read-only binding. A derived level is recomputed from its owner after restore. A manually authored level has one explicit writer. Never persist an independent version of a derived fact.
- **Bounded work.** Check limits for objectives, stack depth, history, options, variables and action sequences. Bound inner generated control flow as well as public calls. Reject unconditional cycles of immediate actions and report capacity exhaustion before losing an action. Apply the warmed-path allocation rule in chapter 3.
- **Atomic actions.** Validate an entire turn-in, equip, trade or reward before commitment. A typed refusal leaves ownership, balances and observable state unchanged. Publish after commitment. An error delivering a notification must never pay or apply the action again. Suppress only the originating operation's feedback. Preserve unrelated events received while the operation is in progress.
- **Persistence.** Use versioned, checksummed, bounded records. Validate identity, content compatibility, field ranges and complete input before publication. Reject damaged, unsupported or incompatible data. Carry the semantic identity of each suspended dialogue and its callers. Resume the actual prompt and pending choices from the owning session without replaying committed actions. Reconcile inventory, worn items, grants and derived quest levels with their owners.
- **Authoring.** Use typed item and quest tables, compiled dialogue content and discoverable native operations through the existing editor. Core tests establish model behavior. Actual authoring and exported play establish integration. Chapter 21 governs sequence. World and sound cores remain outside this scope.

### 6.8 States_Core

States_Core provides hierarchical state trees for actors, game flow, enemies and world objects, plus spatial queries that generate, filter and score candidate points. Follow §6.7. Keep `states_core` free of Godot and independently testable. The optional dependency chain extends to `dialogue_core ← states_core`. The feature-free core works without GAS, RPG systems or Godot. Use `snapshot` for records and the thin `states_godot` adapter inside the same game library. State trees work independently of queries. A binding requires only the capability it actually consumes. Keep detailed implementation decisions in the single ADR at [States_Core_Design_ADR.md](States_Core_Design_ADR.md) when published. The reference revision for Unreal StateTree and EnvironmentQuery is pinned in §2.1.

**State ownership and transitions**

- **One authority.** The instance owns its active path, local slots, timers, task progress, event inbox, random progression and live grants. It reads external state from the owning cores. Use the installed game bindings. No parallel content slot, grant ledger, clock that advances GAS twice or independent decision logic in the adapter.
- **Compiled control flow.** Emit Rust enums, direct calls and `match` branches. Resolve common ancestors, exit and entry sequences, transition order and statically linked paths during compilation. Bound expansion and reject recursive linkage. Compile each query to resumable Rust stages. The library never interprets topology, transitions, predicates, instructions or test lists. Static data may contain values and diagnostic metadata.
- **Selection.** Higher priority wins anywhere on the active path. Break equal priorities from leaf to root, then by authored order. Preserve unaffected ancestors, running tasks, timers and their receipts. Reselect an active target only on explicit request. For weighted choices, validate weights before selection and advance the random state only with a committed choice. Exit the changed suffix leaf first and enter the new suffix parent first. Reject unconditional immediate cycles at compile time. Enforce a finite per-tick chain limit across the instance. Report exhaustion at the last committed state.
- **Atomic transition.** Validate and reserve the entire changed suffix, including its scoped tags and effects, before exposing any change. Only admit scoped contributions whose ownership and reversal can be demonstrated. A duration label alone cannot establish reversibility. Commit path, task ownership and scope together. A refused transition preserves the previous path, live receipts, pending work and preselection random state without transient publication. Committed earlier work and already admitted time remain committed. Cleanup covers interruption, failure, normal exit, stop, owner removal and reload. Execute irreversible actions only after commitment. A later failure must never repeat a committed action.
- **Time and events.** Use explicit finite nonnegative elapsed time and a seeded integer mixer. Admit elapsed time once per step. Keep one advancement authority per instance. Reject duplicate advancement of the same simulation step. The state runner must never advance a GAS clock already driven by its owner. Define event order, capacity, consumption, cancellation and callback visibility. Defer reentrant work to the next eligible boundary. Report full queues, stale identities and failed operations as typed outcomes. Ignore only feedback caused by the same guarded operation. Never silently drop an accepted event.
- **Read-only saves.** Capture at a safe boundary without stripping scope or triggering gameplay. Use a bounded versioned record with the stable tree ID, semantic content hash, compatible linked definitions, progress, continuations, local values, random state and pending events. Exclude runtime receipts, raw handles and copies of external facts. Keep a single persistent owner for each contribution. The world record excludes contributions reconstructed from the active path. If the save cannot isolate those contributions, refuse without touching the live world. Refuse a nonresumable boundary explicitly. Cover referenced definitions and behavior-affecting bindings in the hash. Exclude unrelated layout changes. Validate the complete record before replacing anything. Restore the saved scope exactly once using the same atomic transition contract. Rebuild derived values and resume without charging, rewarding or opening a session twice. On refusal leave the live destination intact.

**Queries, measurement and authoring**

- **Probe boundary.** Visibility, overlap, navigation projection and path cost cross a typed Rust trait. Implement it through native Rust adapters, GAS targeting where semantically appropriate and the Godot navigation servers. Distinguish no candidate, blocked, inaccessible, unavailable and stale results. Release borrows before engine calls and validate identity on return. Preserve both planar and spatial cases. Use deterministic mock answers for core tests and actual engine calls for integration.
- **Order and progress.** Order tests at compile time by dependency, explicit constraints and cost. Preserve the meaning of projection, filtering and scoring. Charge bounded work for generation through final selection. Freeze an integer work profile for the simulation and replay. No wall-clock budget, per-machine recalibration during play, starvation or unbounded scan. A recalibration changes the profile identity and cannot silently change an existing replay. Retain results until consumed or canceled. Reject a budget that cannot pay for the largest indivisible operation. Verify in-flight ownership and the generation on every result. Late answers cannot affect a reused slot. Candidate ranking confers no reservation or movement authority.
- **Replay.** For identical initial state, compiled content, ordered inputs, deltas, seed, work profile and external observations, reproduce decisions, selected candidates, outcome and completion tick across supported targets. Treat physics and navigation as external inputs under §12.3.1. Verify the same input with different render cadences, then change a relevant input as a negative control. Independent live simulations do not establish replay equivalence.
- **Bounded and warm.** Bound active depth, tasks, events, slots, expansion, points and requests in flight. Reserve on admission. Check zero warmed allocations for ticks, scoped transitions and query steps across Rust, adapters, FFI and real engine probes. Measure native allocation separately from Rust allocation. Missing evidence leaves the affected path open. The connected-signal exception in chapter 3 covers only that emission.
- **Visual contract.** Reuse outline, inspector and ordered-row controls from the existing editor. Keep stable IDs, typed bindings, transactional editing, a compatible schema migration, source maps and visible diagnostics. Preview the compiled implementation. Verify the same public operations in Rust, the real editor and an exported game. Chapter 21 governs delivery. Behavior trees, a navigation implementation, procedural generation and a separate scheduler are outside this scope.

## 7. Forensic research of the reference

### 7.1 Method and limits

Public screenshots of the Blueprint editor (workspace, hierarchy, graphs, pin context menu, node families, comments) and Epic documentation on actions, navigation, pins, classes, debugging, search, differences, specialized editors were consulted. Godot's public reference was consulted for possible infrastructure. Sources at end, reusable IDs:

- **R:** documented Unreal behavior.
- **P:** proposed Frameworks Visual requirement, not a claim UE implements it exactly this way.
- **V:** behavior requiring direct observation in UE 5.9 and video before design approval.

Unreal was not executed during this research; no editor latency, pixel dimensions, or animations measured. Screenshots are visual evidence, not proof of every input combination. The review does not certify exhaustive inventory of thousands of Unreal nodes. Complete inventory and interactive verification are prescribed gates, not claimed completed work.

### 7.2 Observed visual anatomy

| Area | Reference observation | Frameworks Visual decision |
|---|---|---|
| Workspace | Toolbar, side panels, graph tabs, central canvas; visible class context [R1,R2,R3] | Integrated, detachable, resizable editor; save layout per project/user, prioritize canvas. |
| Left tree | Components above, members/graphs/functions below [R3,R4] | Separate scene/component hierarchy and symbols; filters, categories, inheritance. |
| Inspector | Properties follow selection [R5] | Context inspector, multi-selection, inline validation, reset, safe batch edits. |
| Canvas | Subtle grid, curved wires, compact nodes, execution/data distinction [R2,R6,R7] | Neutral background, zoom-level grid, contrast and readability, clear selection. |
| Nodes | Family headers, labels/pins, compact data nodes [R6,R7] | Color/icon/shape families, inline widgets, not color alone. |
| Menus | Context and pin-type-sensitive search [R2,R7] | Instant action menu, keyboard, semantic ranking, explain incompatibility. |
| Organization | Comments frame logic, collapsible subgraphs [R6,R8] | Presentation groups separate from semantic scopes, navigate contents. |
| Debugging | Breakpoints, watches, stack, execution trace [R9] | Instance debugging/source maps, readable execution state, GAS causality. |

### 7.3 Visual references

- [Workspace and panels, illustrated Packt example](https://www.packtpub.com/en-us/product/blueprints-visual-scripting-for-unreal-engine-5-9781801811583?type=print).
- [Event graph screenshot, Epic forum](https://forums.unrealengine.com/t/how-to-make-an-if-statement/1581859).
- [Pin conversion menu screenshot, Epic forum](https://forums.unrealengine.com/t/cannot-multiply-a-vector-and-float/231790).
- [Creation, connection, conversion, reroute screenshots, Epic](https://dev.epicgames.com/documentation/en-us/unreal-engine/connecting-nodes-in-unreal-engine).
- [Debugging and watches screenshots, Epic](https://dev.epicgames.com/documentation/en-us/unreal-engine/blueprint-debugging-example-in-unreal-engine).
- [Animation state machine screenshots, Epic](https://dev.epicgames.com/documentation/en-us/unreal-engine/animation-blueprint-editor-in-unreal-engine).

Do not redistribute reference graphics with product. Record version, scale, device, editor state, task ID, provenance when generating own comparison dossier.

## 8. UX as the first priority: product definition

### 8.1 Experience principles

1. Fluidity: immediate local feedback even when validation/compilation takes longer.
2. Predictability: in-memory document changes only after structurally admissible transaction; disk persistence separate. An editable graph may be incomplete or semantically invalid for compilation. Esc cancels, undo restores exactly. No connection lost after failed drag.
3. Professional density: hours-long working tool, not giant presentation cards. Readable labels, useful spacing, frequent operations one or two gestures away.
4. Consistency: same command from mouse, keyboard, menu, semantic API. No duplicate business rules in editor.
5. Discoverability: names, icons, contextual help, visible shortcuts, actionable suggestions, explained search results.
6. Accessibility: contrast, state patterns, keyboard navigation, visible focus, remapping, reduced motion, color blindness support. Color reinforces semantics, not replaces it.
7. Recovery: save, external-change detection, session recovery, undo, conflict resolution without work destruction.
8. Trust: visually distinguish save, compile, validate, run, pause, warnings, errors, outdated source. Never display fictitious PASS.

### 8.2 Workspace, panels, windows

Proposed layout at 1920×1080, 100%; initial tokens, not measured UE dimensions:

```text
┌─────────────────────────────────────────────────────────────────────────────────────┐
│ Menus | document and base class | save status | workspace profile                   │
│ Save   Compile   Validate   Find   Diff   Run   Pause   Instance ▾                   │
├────────────────┬──────────────────────────────────────────────┬─────────────────────┤
│ COMPONENTS     │ Viewport | Event Graph | Function | Timeline │ DETAILS             │
│ tree / filter  │ ← → | breadcrumbs | zoom | local search      │ selection / filter  │
│ + / inheritance│                                             │ properties          │
├────────────────┤  EVENT ─────── CALL ─────── BRANCH           │ defaults / types    │
│ MY GRAPH       │                   ▲          ╲               │ contextual help     │
│ Event graphs   │   GET ────────────┘           CALL           │ documentation       │
│ Functions      │                                              │                     │
│ Macros         │      comment / group                minimap  │                     │
│ Variables      │                                              │                     │
│ Signals        │                                              │                     │
├────────────────┴──────────────────────────────────────────────┴─────────────────────┤
│ Diagnostics | Find results | Breakpoints | Watch | Call stack | Trace | Profiler     │
└─────────────────────────────────────────────────────────────────────────────────────┘
```

- Side panels approximately 240–320 and 260–360 dp, resizable/hideable; bottom tray 160–300 dp expanded. Canvas first, focus mode and shortcut to reopen panels. Adapt to 1280×720 without essential overlap.
- File/Edit/View/Graph/Refactor/Debug/Tools/Help with enabled/disabled actions and reasons; favorites, optional palette. Configurable toolbar, distinct compile/save and execution controls.
- Document/subgraph tabs, pin, split views, back/forward, close others, reopen, unsaved warning. Preserve viewport/selection across tabs; separate error/dirty indicators.
- My Graph: create function/macro/event/variable/signal, categories, search, drag reorder, overrides, interfaces, read-only inherited members; references, docs, types, visibility/access. Double-click opens symbol; transactional rename and use refactor.
- Components and preview: Node/scene hierarchy, type, visibility, resources, transform, legal add/remove, inherited instances; 2D/3D preview camera/selection; project contracts for edits, never bypass undo.
- Details: typed properties, mixed values in multiselection, reset default, inline enums/flags, vectors, resources, scene refs, arrays/dicts; read-only/override chips, field validation, help, definition links. Text focus takes priority over canvas shortcuts.
- Bottom tray: filter severity/document, adjustable columns, copy diagnostic, double-click centers node/pin, does not steal typing focus. Logs grouped per compile/session, no old messages as current.
- Preferences: Frameworks and host theme, accessible schemes, font size, grid, zoom, minimap, routing, highlight, shortcuts, layout, restore defaults. User preferences outside semantic document.

### 8.3 Design system

| Proposed token | Initial value / rule |
|---|---|
| Dark backgrounds | Canvas #171B22, panel #222730, node #252C36; light equivalents retain hierarchy. |
| Text | #E4E9F0 primary, #AAB5C4 secondary; minimum applicable WCAG 2.2 AA contrast, including icons/focus. |
| Typography | Host editor UI font, 12–14 dp; node names 13–14 semibold; monospace technical text where useful. |
| Spacing | 4/8/12/16 dp, outlines 1–2 dp, radius 4–6 dp; avoid excessive shadows/gradients. |
| Grid | Minor 16 graph units, major every 5; zoom LOD, antialiasing, configurable snap. |
| Node | Header 24–30 dp, pin row 20–24 dp, content-fit minimum; compact getters, operators, literals. |
| Pins | Visible 8–10 dp, hit area 16–22 dp; triangular execution, round data, additional ref/collection glyph. |
| Wires | Smooth cubic curves, 1.5–2.5 dp normal; zoom-tolerant hit testing; clear execution, data by type, highlight without obscuring labels. |
| State | Hover, selected, keyboard focus, valid/invalid target, warning, error, disabled, orphaned, breakpoint, paused, running, stale, inherited, read-only; defined visual priority. |
| Animation | Optional 80–150 ms transitions, no cursor/drag easing delay, nonintrusive error feedback. |
| Scale | 100/125/150/175/200% and multimonitor, no clipping, lost hit targets or unreadable text. |

Proposed families: wine-red events, blue functions, green reads/pure, graphite control flow, violet latent, amber macros, neutral comments, GAS subcategory icons. Stable pin palette per semantic type (bool, int, float, string, vector, object, enum, collection, tag, handle, receipt, scope), legend, exact name/type tooltip. Family/color does not confer permission or execution semantics.

### 8.4 Node anatomy and states

Header: icon, display name, class/library where ambiguous, pure/latent/authority/deprecated/editor-only badges and diagnostic. Body: input left, output right; execution above data; inline editors only for unconnected inputs or contract; explicit target/self; collapsible advanced pins; description/declaration link; width by labels, no silent truncation. Optional warning/breakpoint/execution footer. Selected node visible outline and focus handles; no layout shift. Compact pure nodes no artificial exec pin. Getter observing mutable state not automatically referentially transparent. Error/refusal pins semantic, not hidden behind icon.

| State | Representation and behavior |
|---|---|
| Normal / hover | Neutral border; hover emphasizes target and incident connections only. |
| Selected / focus | Visible outline/focus even high-contrast dark theme; selection is not execution. |
| Wire validation | Green/check + compatibility text; amber conversion/replace + explanation; red/cross rejection + reason. |
| Disabled | Dimmed and labeled; compiler defines omission or prohibition, no implicit bypass. |
| Deprecated | Warning and documented replacement; no destructive automatic migration. |
| Missing node/symbol | Placeholder preserves ID, pins, links, original payload; no execution/deletion. |
| Compile error | Outline and pin diagnostic; click details. |
| Breakpoint / active / paused | Stable symbol, per-instance execution highlight, pause arrow. |
| Debug stale | Different revision banner; do not attribute values to wrong revision. |

## 9. Forensic interaction catalog: operational specification

Rows marked R use documented UE actions [R2,R6,R7]; transactional behavior/tests are own requirements. Verify version, focus, keyboard, selection, context manually. LMB/RMB = left/right mouse button. Reference keymap UE 5.9; earlier versions differ (e.g. duplicate). User remapping supported.

### 9.1 Create and locate nodes

| ID | Action | Required behavior | Acceptance test |
|---|---|---|---|
| UX-C01 | RMB empty canvas (R) | Menu anchored to cursor, catalog valid for class/graph/mode, focused input, Esc closes without change. | Create Branch without viewport shift; cancel leaves same hash. |
| UX-C02 | Drag pin to empty (R) | Direction/type-filtered context menu, ghost wire; choice creates node and link in one transaction. | Compatible function; undo removes both; cancel leaves none. |
| UX-C03 | Context Sensitive | Enabled default; disabled shows expanded catalog with explained incompatibilities, never invalid connection. | Find latent function in sync function; explain rejection. |
| UX-C04 | Search | Match name, alias, category, class, type, keywords, description; arrows/Enter/Esc. | p95 and task ranking; independent of load order. |
| UX-C05 | Palette/favorites | Drag/drop or double-click; previous selection defines destination; recent, favorite, category, help. | Each path same semantics except position/ID. |
| UX-C06 | Creation shortcuts (R) | B/click branch, D delay, S sequence, G gate, F for-each, M multigate, N do-N, O do-once, P compatible initial event, C comment. | Configurable keymap, no text/system interception, valid context. |
| UX-C07 | My Graph variable (R) | Drag opens Get/Set; Ctrl drag read; Alt drag write; compatible pin drop infers and connects. | Typed Get/Set, integral undo, readonly write refusal. |
| UX-C08 | Asset/component/scene | Drag from panel/FileSystem, choose ref/call/instantiate by context; no silent scene mutation. | Valid, missing, inherited, editor-only resources; validate paths. |
| UX-C09 | Promote pin to variable (R) | Infer type, getter/setter, choose name, scope, visibility, default. | One undo removes member/node/wire; collision preserves references. |
| UX-C10 | Events/overrides | Create signal/lifecycle/override from valid list, detect duplicates. | Unique event duplicate opens existing or explains refusal. |
| UX-C11 | Dynamic pin | Add switch cases, Sequence outputs, valid operands; rename/reorder preserving semantic ID. | Connected case removal previews affected links; integral undo. |
| UX-C12 | Own templates | Create template/fragment, validate dependencies/license; no executable clipboard import. | Missing dependencies diagnosed/preserved, no side effects. |

### 9.2 Selection, movement, navigation

| ID | Action | Specification |
|---|---|---|
| UX-N01 | Click node | Exclusive selection; Shift adds, Ctrl toggles; empty click clears; inline widget click does not move node. |
| UX-N02 | Marquee (R) | Background LMB drag replaces; Shift adds; Ctrl removes per 5.9 sheet, manual also describes toggle: verify directly and offer option. Inclusion preview, Esc reverts. |
| UX-N03 | Drag node(s) | Preserve offsets, optional snap, edge autoscroll, drag threshold; one transaction on release, Esc restores positions. |
| UX-N04 | Arrows | Grid-step or fine nudge modifier; coherent history grouping. |
| UX-N05 | Pan (R) | RMB drag distinguished from click, MMB option, pointer capture and focus-loss cancel. |
| UX-N06 | Zoom (R) | Cursor-anchored wheel, optional pinch, 1:1, configurable bounds; Home frames selection/graph; no anchor/text jitter. |
| UX-N07 | Hierarchical navigation (R) | Double-click call/subgraph opens definition; PageDown/Up enter/leave; breadcrumbs/back-forward preserve zoom/selection. |
| UX-N08 | Search/references | Ctrl+F local, Ctrl+Shift+F global; ID/category/comment/pin/signature results; Enter/double-click centers/selects, closed-document indexing. |
| UX-N09 | Bookmarks (R) | Named document/region markers, jump list, rename/delete; personal separate from shared. |
| UX-N10 | Minimap | Simplified view, viewport rectangle, click/drag center, zoom/filter; efficient thousands of nodes. |
| UX-N11 | Focus/Hide unrelated | Dim/hide unrelated without semantic edit; branch/error/type/instance filters; restore all. |
| UX-N12 | Keyboard selection | Tab/Shift+Tab and accessible node/pin commands; select all, invert, upstream/downstream; stable focus after deletion. |

### 9.3 Connections: semantics before drawing

Wire identifies (output_node_id, output_pin_id, input_node_id, input_pin_id), stable ID. Pin type, not color, determines compatibility. Cardinality by schema. Default proposal: data output fan-out, data input one producer, control output one path except explicit branching; multiple control input producers only if graph defines ordered convergence. Specialized schemas differ. Pure data cycles rejected except explicit state operator; control cycles require structure/budget; typed recursion allowed with documented limits.

| ID | Gesture | Mandatory result |
|---|---|---|
| UX-W01 | LMB output→input drag (R) | Wire preview, pin snap, tooltip; direction/type/scope/cardinality/purity/domain check before mutation. |
| UX-W02 | LMB input→output drag | Same contract independent of gesture direction, canonical output→input endpoint. |
| UX-W03 | Incompatible pin | Explain type/direction/authority/domain/cycle/capability; release cancels, previous connection intact. |
| UX-W04 | Occupied input | Replacement preview identifying removed link; atomic undo restores original; never replace without showing consequence. |
| UX-W05 | Auto conversion (R) | Only registered safe conversions, visible converter; ambiguity/loss requires explicit choice; one undo removes converter/restores wires. |
| UX-W06 | Drag to empty (R) | Create and connect via menu; choose or unequivocally rank multiple compatible pins; cancel unchanged. |
| UX-W07 | Ctrl+LMB pin drag (R) | Transfer incident wires to new pin; prevalidate all, preview set; abort all if any incompatible; Esc/focus loss restores. |
| UX-W08 | Alt+click pin (R) | Break all pin links, not node/default; one transaction. Distinct from Alt variable drag. |
| UX-W09 | Pin menu | Break specific named endpoint/all, navigate opposite, promote, watch, reset, docs by type. |
| UX-W10 | Wire menu | Select/remove exact link, reroute, inspect endpoints; reliable hit test curves/crossings. |
| UX-W11 | Reroute (R) | Menu/double-click wire (verify shortcut); split preserving type/flow; move/branch; remove reconnecting only if semantic preservation. |
| UX-W12 | Insert node on wire | Candidate pin preview, atomic split/replace; rejection no loss, no execution reorder. |
| UX-W13 | Replace connected node | Map pins by contract/ID, explicit conversion, list incompatibles before apply; cancel preserves. |
| UX-W14 | Replace variable (R) | Drop on Get/Set, compatible links preserved; type conflict diagnosed and decided. |
| UX-W15 | Split/recombine struct | Typed field subpins, stable derived IDs; recombine preserving equivalent defaults/links or warn losses. |
| UX-W16 | Wildcard/generic | Infer on connect, resolve all pin constraints; reset wildcard with preflight/no silent loss. |
| UX-W17 | Pin hover (R) | Highlight incident links, type/direction/debug value tooltip, no selection/edit. |
| UX-W18 | Wire hover | Source/destination, path highlight, invalid/stale indication; click no gameplay. |
| UX-W19 | Duplicate connect | Idempotent or explicit refusal, no double execution edge. |
| UX-W20 | Break during drag/cancel | Esc, focus loss, tab change, device disconnect discard preview without committed changes or reverting external changes. No ghost wires. |
| UX-W21 | Signature change | Update refs by stable ID; removed pins identifiable orphan until repair; no index rewiring. |
| UX-W22 | Reorder inputs/outputs | Layout does not alter semantic identity/order; Sequence order only explicit undoable command. |

#### Wiring gesture state machine (P)

```mermaid
stateDiagram-v2
  [*] --> Idle
  Idle --> Dragging: pointer down + threshold on pin
  Dragging --> Preview: target hit
  Preview --> Dragging: target leave
  Dragging --> ContextMenu: drop on canvas
  Preview --> Validate: valid drop/replace/convert
  ContextMenu --> Validate: choose node
  Validate --> Commit: valid schema and revision
  Validate --> Rollback: conflict/refusal
  Dragging --> Rollback: Esc/focus lost
  Preview --> Rollback: Esc/invalid drop
  ContextMenu --> Rollback: cancel
  Commit --> Idle: publish single delta
  Rollback --> Idle: discard preview and read current revision
```

Preview never mutates document. Validate reevaluates current revision, not prior hover. Commit reversible delta; selection/viewport independent; diagnostics. External update between preview and commit requires revalidation or cancellation. Do not drag GAS runtime objects as editor connections.

### 9.4 Delete, cut, copy, paste, duplicate

| ID | Action | Semantics and test |
|---|---|---|
| UX-E01 | Delete selection (R) | Remove nodes and incident edges together, no implicit reconnect; list external refs when deleting member; protect essential nodes. Undo IDs, positions, defaults, links. |
| UX-E02 | Delete wire | Only selected edge, other links/nodes intact. |
| UX-E03 | Delete & reconnect | Separate command, only demonstrably equivalent connections; preview routes; reject ambiguous branches/implicit conversion. |
| UX-E04 | Cut Ctrl+X (R) | Serialize subgraph to clipboard first; delete only if write succeeds. Undo restores even if clipboard changed. |
| UX-E05 | Copy Ctrl+C (R) | Selected nodes, internal links, relative positions, defaults, dependent symbols by ref/version; no mutation. |
| UX-E06 | Paste Ctrl+V (R) | Ghost at cursor/center; new instance IDs, remap internal links, validate external refs; never execute payload. New selection, one transaction. |
| UX-E07 | Duplicate Ctrl+D (R) | Clone with visible offset, internal links/dependencies; no accidental duplicate IDs, unique symbols, external links. |
| UX-E08 | Cross graph/document paste | Resolve class/type/scope/resource/symbol by ID/path; preview import/map/rename/cancel. Explicit placeholders or refusal. |
| UX-E09 | Invalid/hostile clipboard | Size/version/schema limits, no eval/execution; actionable error, unchanged document. |
| UX-E10 | Undo Ctrl+Z / Redo Ctrl+Y (R) | Document/project history; indivisible composite edit, new edit invalidates redo branch, correct dirty status. |
| UX-E11 | Cross-reference undo | Rename/extract/delete symbols across graphs restores all or shows conflict before edits. |
| UX-E12 | Comment/subgraph cut/paste | Copy comment membership by selection/visible policy; collapsed graph by value/new IDs; shared function/macro definition ref unless explicit duplication. |
| UX-E13 | Delete variable/function/macro | Show incoming, inherited, open/closed uses; cancel/replace/retire with diagnostic; no hidden cascade. |
| UX-E14 | Copy property values | Typed value copy/paste to compatible selection; multiedit cannot write readonly. |
| UX-E15 | Rename F2 (R) | Validate scope/collision, retain ID, update refs/docs without logic change. |
| UX-E16 | Inline editing | Enter confirms, Esc reverts; field Ctrl+Z not graph undo; invalid numbers/paths not silently saved. |

Clipboard: versioned declarative format, bounded size, ID refs, canonical order, no embedded executable scripts. New instance IDs, explicit preservation of shared symbols. Defaults copied by type semantics (value, resource ref, weak ref), never arbitrary Node identity duplication. Test disconnected selections, allowed cycles, fan-out, dynamic pins, nested collapsed graphs, missing resources, third-party classes.

### 9.5 Organization, refactoring, maintenance

| ID | Requirement |
|---|---|
| UX-R01 | C creates editable comment around selection, color/padding/size, optional joint movement, nested groups; does not change variable scope. |
| UX-R02 | Align left/right/top/bottom/center, distribute horizontal/vertical, straighten wires, snap, preview/undo auto layout; no execution reorder. |
| UX-R03 | Collapse Nodes: encapsulate selection, calculate all crossing inputs/outputs, preserve semantics, tunnels; local subgraph not reusable by default [R6]. |
| UX-R04 | Expand collapsed: restore interior, ID/ref mapping, connections; resolve position/scope conflicts; semantic roundtrip. |
| UX-R05 | Extract Function: single entry/return, dependencies, locals, purity, no incompatible latency; signature/call/source map. |
| UX-R06 | Extract Macro: multiple exec pins, explicit expansion, detect macro recursion/context restrictions. |
| UX-R07 | Promote shared library, move graph, duplicate symbol/class, reparent with impact preview/override validation. |
| UX-R08 | Find references and jump to a declaration from pins, nodes and symbols. Navigate to the owning visual element or handwritten Rust declaration and expose mapped generated Rust for debugging. |
| UX-R09 | Semantic diff separates layout/behavior; nodes, pins, edges, types, defaults, signatures; revision compare and visible three-way merge conflicts. |
| UX-R10 | Dependency degradation: orphan pin, removed resource, deprecated API, version change; guided repair, no work deletion on import. |
| UX-R11 | Manual/configurable autosave, draft recovery, local checkpoints, external changes, permissions, disk full; autosave distinct from Git commit. |
| UX-R12 | Node documentation, examples, tooltips; human name distinct exact symbol, category/registry version, offline docs. |

### 9.6 Cross-cutting interaction and accessibility edge cases

Prior gesture specifications govern; table adds composition cases. Equivalent keyboard/menu path where reasonable, visible reason for contextual refusal.

| Case | Acceptance contract |
|---|---|
| Drag during tab/document/selection/zoom change | Translate coordinates with current transform; abort if identity/revision invalid; no accidental cross-document gesture. |
| Lost capture, Esc, focus loss, close, disconnect | Release capture/ghost/highlights; revert preview; no lost node/link or double command from late mouse-up. |
| Search during catalog update | Current catalog revision/filter/selection; discard stale response; revalidate symbol/pin on confirmation. |
| Ambiguous modifiers/remap | Modal restricts scope to its controls; within valid scope focused text/IME first, active canvas next, workspace last. Outside modal never receives shortcuts despite prior focus. Show keymap conflicts; no graph shortcuts during IME composition. |
| Multiselection with protected items | Preview movable/cuttable/deletable; all-or-nothing for admitted selection; explicit exclusions show resulting selection precommit. |
| Clipboard/external resources | Validate without executing, confined paths, missing dependencies diagnosed; cancelable. Partial paste needs new explicit plan confirmation. |
| Multiple-edge drag to occupied target | Preflight all replacements/conversions, impact list, single commit; do not remove originals first. |
| Crossed/overlapping/LOD-hidden wires | Stable picking/menu exact edge, keyboard cycle, endpoint highlight; hidden not deleted. |
| Reroute/comments/nested groups | Frame movement layout only, visual reroute no evaluation; nesting/multiple detach/collapse preserve identity/membership/edges. |
| Signature change during editing | Semantic pin identity, visible orphan pins; migration proposal without deleting links; compile blocked until resolved. |
| Multimonitor/high-contrast dark theme/contrast | Popups confined to useful screen, visible focus, keyboard navigation, distinguishable glyphs/contrast without color. |
| Undo/redo after save/paste/refactor/external edit/crash | Monotonic revisions, consistent local history, no overwrite others' work; save does not clear history by default. Recovery preserves source, discloses history limitations. |
| Late validation or IO error cancels | Memory transaction distinct disk save. Failed memory commit unchanged; failed subsequent save retains dirty accepted document and retry, no simulated rollback. |

Read-only/missing plugin/unknown schema UI allows navigate/search/export diagnostic/copy safe text without edits. No enabled nonfunctional menu options; unavailable reason and no parity credit. Regression includes rapid repeat, key sequences, dense hit testing, out-of-order events, close during task, keyboard/clipboard errors.

### 9.7 Gesture coordination, native history, external editing

Ephemeral interaction state, one active capture per document/device; gesture token prevents late mouse-up, double click, or menu callback repeating commit. Selection/hover/zoom/preview excluded from semantic history; persisted layout included. Store initial geometry, update ghost during drag, confirm single reversible transaction. One authoritative history across graph/inspector/semantic API; EditorUndoRedoManager integration is adapter, not second authority. Multiple views share same document/session, independent viewport and selection. On external changes, detect revision conflict; preserve valid changes, offer reload/merge/retry rather than overwrite unrelated work. No clipboard claim of physically atomic OS and document transaction: validate before external write, only delete when successful, report partial external side effect and leave document safe if revision changed. Any import event must resolve canonical document identity, deduplicate, and not overwrite another document.

Mandatory tests: group move undo then value edit, alternating inspector/graph undo, two windows same document, close modal mid-drag, focus loss/late mouse-up, reserved system key, context menu reentry, duplicate import event, catalog update while selecting converter, external change preview→commit. Accessibility: visible focus, keyboard-only navigation/selection/connection alternatives, labels not color-dependent, wire contrast, DPI, reduced motion. No screen-reader claim without actual engine integration measurement.

## 10. UI/UX: comparison and approval protocol

### 10.1 Before implementing the language

With future authorization, observe UE 5.9 on Windows and retain representative evidence per UX family: resolution/theme when relevant, input sequence, outcome, exceptions. Complete gesture catalog using docs/observation; one session can demonstrate multiple rows. Reproducible small/large graph project, functions, macros, variables, reroutes, conversions, animation, debugging. No single screenshot acceptance.

Define wireframes/states, test canvas primitives. Disposable prototype only if it resolves uncertainty impossible to resolve in small product vertical; no second demo UI. Synthetic nonexecutable data labeled. No fictional “Compile successful”. Production UI not coupled to temporary implementation.

### 10.2 Human evaluation scenarios

Paired UE/candidate tasks with equivalent outcome: event and five nodes; connect/convert; replace occupied input; move five wires; break one/all; copy/cut/paste/undo; rename variable with uses; extract/revert function; find error in large graph; navigate function and back; debug instance, inspect pin, continue. Measure median/p95 time, clicks/keys, errors, recoveries, data loss, subjective effort/readability. Counterbalanced order, users familiar with both, same machine/resolution. Proposed criterion: critical tasks no worse than reference outside preagreed tolerance, no lost work; improvement target for new refactor/diagnostic tasks. No superiority from isolated survey.

### 10.3 Visual exit criteria

- All applicable UX-C/N/W/E/R and 9.6–9.7 cases implemented/tested at final visual closure; documented states/exceptions, no critical-path placeholders. Intermediate fundamental editing/semantic authoring certify only explicit sets; revalidate refactor execution equivalence and debug on real backend.
- Screenshots/layout representative resolution/theme, video when needed, keyboard accessibility/contrast. No fixtures for combinations adding no coverage.
- Responsive 100/1,000 nodes and navigable 10,000; LOD/culling/virtualization if measurements require; CPU/GPU/memory profile with hardware recorded.
- Exact undo/redo, save, recovery, repeated closure evidence, no keyboard/focus regression.
- Product owner visual review. Image approval is not functional certification; revalidate when executable nodes/debugger connected.

## 11. Comprehensive visual system architecture

### 11.1 Design principles

UI adapter, not truth. Semantic graph editable, validatable, compilable without window. Gameplay runtime does not import editor; editor does not manipulate ASC, effect, attribute, handle internals. Verify dependency direction. Graph execution is authoring mode generating compatible classes/calls, not parallel GAS.

```mermaid
flowchart TD
    UI[Iced Workspace / Graph Canvas] --> APP[Graph Application Use Cases]
    MCP[Headless CLI / Agent API / MCP Adapter] --> APP
    APP --> CORE[Graph Domain / Types / Symbols / Schema]
    APP --> PORTS[Ports: Persistence / Registry / Diagnostics / Compiler]
    PORTS -. implemented by .-> GODOT[Godot Integration & File Adapters]
    APP --> IR[Compiler input / immutable semantic snapshot]
    IR --> BACKEND[Compiler / typed IR and CFG / Rust source generation]
    BACKEND --> GENERATED[Native GDExtension built by Cargo / Source Maps]
    GENERATED --> GAS[GAS_Core public contracts, when installed]
    GENERATED --> NATIVE[Godot native runtime]
    GENERATED -. debug-only instrumentation .-> DEBUG[Debug Transport / Source Map Adapter]
    DEBUG -. detached observations .-> UI
```

Flow arrows do not authorize reverse dependencies; infrastructure implements ports. Diagnostics/readings to UI are one-way projection, not widget mutation.

### 11.2 Proposed modules and responsibilities

| Module | Responsibility | Restriction |
|---|---|---|
| Graph Domain | Documents, nodes, pins, edges, symbols, types, scopes, invariants, IDs | Pure Rust, no Node/Control/persistence/runtime GAS calls. |
| Graph Application | Commands, queries, transactions, validation, revision, undo/redo | Common path UI/headless/import/agent. |
| Graph Schema & Catalog | Versioned definitions, signatures, pins, effects, availability, contracts | Explicit registry, no invented names. |
| Type & Symbol System | Type/class resolution, overload, inference, conversion, scope, access | No arbitrary Variant coercion to suppress errors. |
| Graph Persistence | Canonical serialization, migration, atomic save, references, fragment import/export | Behind ports, format decision requires test. |
| Graph Compiler | Structural/semantic validation, IR, CFG/def-use, lowering, optimization, emission | No UI dependency, reproducible offline. |
| Godot invocation | Headless operations started and ended by the application: project identity, import, scene and resource data, Resource Tools on a copy, run and debug | Adapter, no language rules. |
| Iced Workspace | Native windows, menus, panels, text controls, focus, command routing, theme | Editor only; no domain or runtime dependency. |
| Canvas Rendering & Interaction | Input routing, layout, rendering, picking, LOD, minimap, focus, states | Reads projections, typed commands. |
| Debug & Profiler | Source maps, sessions, breakpoints, trace, watches, correlation | Detached observations, release instrumentation optional/excluded. |
| GAS Node Bindings | Public GAS descriptors/adapters | No duplicated effect/cost/replication/lifecycle. |
| Standard Library | Flow, math, collections, objects, scene, signals, services | Semantic contracts/tests/docs per node. |
| Specialized Graphs | UI, scene/construction, animation, tooling, data/specialized domains | Own types/execution over shared infrastructure. |
| Tooling & Agent Integration | CLI, query/edit/compile API, validation, optional MCP installation, docs generator | No fictional MCP server; permissions, revision, dry-run, receipts. |

Package location follows workspace/composition. Pure Rust visual core, Iced workspace, gdext integration, native Rust AOT output (1.1). GAS optional. Avoid global class collisions with original addon or third parties.

### 11.3 Canvas and UI decision

Iced 0.14.0 is selected. Its upstream Cargo manifest specifies wgpu 27; use the compatible renderer, not standalone wgpu 31. Verify dependency graph, licensing, Linux build (Wayland and X11) and MSRV. Use Iced widgets and Canvas or a targeted custom widget. GraphEdit/GraphNode remain research references only. Recommended separate desktop process with its own Iced event loop; Godot adapter uses public APIs on the engine main thread and minimal authenticated local communication for necessary project actions. Prove launch/focus/close/reopen/disconnect and session identity. No unsafe embedding, generic RPC platform, duplicate graph authority or runtime Iced dependency.

Evaluate 100/1,000/10,000 nodes, actual gestures, focus, input latency, culling, cached geometry, LOD, dark high contrast and accessibility. Optimize Iced rendering paths only for measured bottlenecks; one production canvas. Godot EditorUndoRedoManager must not duplicate authoritative history. Native Rust debugging requires actual PDB/source mapping and debugger verification. A prior breakpoint in another language cannot establish native coverage. See [editor design](editor-design.md).

## 12. Graph Core, language, and persistence

### 12.1 Identity model

- GraphDocument: stable ID, schema version, revision, base class, imports, graphs, members, semantic metadata; logically separate layout.
- GraphNode: instance ID, definition ID/version, symbol ref, typed parameters, graph membership, semantic metadata.
- GraphPin: stable ID or signature-field derived ID, direction, control/data role, type, nullable, cardinality, default, deprecated/orphaned; dynamic pins retain identity when reordered.
- GraphEdge: ID, typed endpoints, strictly necessary metadata; never UI Control/Node reference.
- GraphSymbol: ID, display/canonical name, type, scope, visibility, class, signature, defaults, purity, permission; rename preserves identity.
- GraphLayout: position, applicable size, visual groups, paths, notes/comments, separate from IR; layout does not unnecessarily invalidate compile.
- UserWorkspace: tabs, zoom, selection, filters, preferences, personal bookmarks; no shared semantic diff pollution.
- NodeDefinition: stable versioned ID, category, contract, graph-type availability, docs, evaluation policy, lowering, side effects, tests. Unknown plugins cannot execute merely by loading document.

### 12.2 Editing contracts

Every semantic or persisted layout mutation passes through typed command (conceptual `EditCommand`) with document identity, session generation, expected revision, parameters. Returns accepted/refused/conflict/cancelled/invalid, before/after delta, diagnostics, resulting revision; save and compile have own receipts. Session owns state and publishes one revision per accepted transaction. Observers receive detached readings. Undo/redo are new commands on current revision restoring expected content, not rewinding counter. Prepare compound operations on copy/journal; failure before commit publishes none. No exposed mutable list or partial changes. Explicitly resolve external conflict; no reverting another user's work.

#### 12.2.1 Revisions, invariants, and state domains

| State | Owner and semantics |
|---|---|
| Personal workspace | UI session: zoom, selection, hover, filter, tabs, drag ghost; no compile or shared dirty. |
| Editable document | Use case: versioned identity/content/layout, monotonic commit revision, distinct canonical semantic/layout hashes. |
| Persisted version | Document repository: saved hash/revision, disk metadata, dependencies. Dirty compares content against saved version; undo to saved content may clear dirty without rewinding. |
| Compilation | Semantic snapshot plus catalog, dependencies, options; diagnostics/artifact tied to identity. Layout does not invalidate generation if no semantic source-map impact. |
| Runtime | Run ID and immutable compiled manifest; subsequent edits don't alter identity; debug marks stale and navigates correct snapshot. |

Distinguish structural integrity (unique IDs, endpoints except explicit orphans, ownership, resource limits) from program validity (types, symbols, control, return, context, availability). Editable graph may contain disconnected node, unresolved symbol, incomplete function; save and correct. Ordinary gesture cannot admit incompatible edge; preserve diagnostic legacy orphan after catalog change. No invented defaults to compile invalid program. Compilation errors never roll back valid editing.

Edit: preflight fixed revision/catalog → plan/delta → preview impact on connections/symbols → confirm/revalidate → atomic memory commit → receipt/history → UI projection. Cancel precommit leaves semantics/layout/history intact. Failed disk publication preserves prior file and dirty document. Automatic link and converter one transaction. Multi-document rename/move library requires full preflight, change journal, concurrent-write protection, partial-storage failure recovery; no multi-file atomicity promise without mechanism.

OS clipboard external effect: cut requires valid confirmed write before deleting nodes. If write cannot be verified, reject unchanged. If clipboard changes but commit fails, explain graph unchanged. No distributed OS clipboard transaction. Copy no revision change, paste new IDs, duplicate own plan no clipboard overwrite. Undo graph, not necessarily OS clipboard.

#### 12.2.2 Temporal identity, permissions, publication

Persistent document ID; new session ID every open, invalidated on close. Revision monotonic within its authority; after restart isolated counter cannot compare sessions. Distinguish overall document revision, semantic revision, layout revision, content hash, catalog generation. Layout-only edit neither invalidates semantics nor allows publishing another session's result. Undo returning identical bytes creates new revision, not resurrected old operation. Hash identifies content, not commit permission. Artifact reuse by key requires new current admission receipt/session and dependency checks; no stale callback acceptance by hash (ABA problem).

UI/CLI/MCP/import command uses same preflight/ownership. Privilege not from submitting client; use case checks workspace, document, catalog, session, revision, scope. IDs never silently reused after delete/undo; logical undo restoration does not revalidate temporary handle of previous session. Notify observers after commit; observer failure does not revert committed state or turn success receipt into refusal. Isolate/report notification failure, retain contractual order, avoid duplicate events on retry.

Compound edit defines exact write set (nodes, edges, symbols, layout, dependencies, other documents), preconditions/outcome. No incidental partial publication. Explicit paste/merge omissions require visible plan, user selection, each omission diagnosed, commit chosen plan, not unnoticed partial failure. Disk/clipboard guarantees limited to actual mechanisms. History ledger distinct persisted snapshot; save doesn't execute code, compile doesn't change graph, run doesn't edit live snapshot except authorized hot reload contract.

### 12.3 Type system and evaluation

| Capability | Language requirement |
|---|---|
| Primitives | bool, int, float, String, StringName, NodePath, enum/flags; explicit conversion/overflow/division. |
| Math | Vector2/2i/3/3i/4, Color, Rect, Transform, Quaternion, Basis, AABB, applicable native types. |
| References | Node, Object, Resource, PackedScene and registered native Rust game classes. Check nullability, identity, ownership and validity after free. Executable script resources are outside the supported type system. |
| Collections | Typed arrays/dicts within Godot capabilities, semantic sets, packed arrays; iteration, mutation policy, copies. |
| Own data | Struct/value object, enums, visual classes, output records, resources, semantic DTOs. |
| Generics/wildcards | Verified constraints/inference; monomorphization or explicit typed adapter if backend no native generics. |
| Variant | Controlled native boundary, explicit narrowing/check/cast; no suppressed warnings/dynamic call masking. |
| Callable/signals | Signatures, compatibility, lifecycle; checked adapters where a Godot Callable or signal cannot declare its full signature. |
| Purity | No-exec demand evaluation distinct referential purity. Descriptor state read, effects, determinism, evaluation frequency. No caching/duplication of mutable-state/RNG/clock/resource observer without contract. |
| Impurity | Explicit execution order, typed/record multiple results, identified side effects. |
| Scope | Local, parameter, instance, class, module, constant, export; diagnose shadowing; access/override checked. |
| Async | Continuations, cancellation, deadlines, terminal outcomes, freed owner; explicit task scopes. |

Godot's type, reference, interface and generic concepts differ from those of C++/Blueprint and of Rust. Capability parity requires verifiable interface contracts (base class/trait/adapter/static checks), not claiming nonexistent Godot native feature. No invented lossy auto conversion, scalar pass-by-ref, or undocumented recursion limits.

#### 12.3.1 Executable semantics and composition rules

- Define cardinality per pin: data output can feed multiple inputs when allowed, simple input one producer; exec fan-out not automatic concurrency. Sequence, events, dispatchers documented order. Joined paths require explicit per-arrival evaluation, not geometric merge. Valid control cycles distinct impossible data dependencies. Reject recursive macros lacking finite expansion; test valid function recursion with resource bounds and engine behavior.
- Data pins: evaluation timing, argument order, capture, defaults, absent/null, multiple outputs. Object edge not deep copy; nominal type/aliasing contract. Collection writes distinguish shared value, copy, mediated mutation. Graph cannot create borrowed Rust references to Godot memory. Out parameters/scalar pass-by-reference equivalents use structured return or explicit contracted cell; prove equivalence.
- Properties: static, instance, export, inherited, getter/setter, read/write, defaults/override. Identify permitted mutation; no set for readonly contract. User names under visual rules; deterministic escaping/mangling by identity avoids reserved/native class collision.
- Purity, latency, authority independent. No-exec may read state; async node doesn't make entire class task; RPC doesn't ensure authority; editor-only unreachable from runtime. Explicit return/error types. Reentrant callbacks preserve ordering without native locks held.
- Capture instance identity, revision and cancellation for every suspended operation. Disconnect signals and reject late results. An irreversible external action remains committed on cancellation. Use compiled continuations and existing Godot or GAS facilities. Do not add a general graph scheduler. Document limits when native work cannot be interrupted.
- Separate compiler determinism from gameplay replay. Identical semantic inputs and build settings produce deterministic source. Replay also depends on ordered clocks, random input, physics, navigation, I/O and network observations. Apply the controlled-input contract in §6.8. Compare real engine behavior separately. A changed external observation can legitimately change an outcome.

#### 12.3.2 Language contracts requiring explicit specification

Before compiler, publish observable semantics with positive/negative examples: argument order and no-exec evaluation, boolean short circuit, select/branch, definite assignment at joins, macro variable scope, per-instance Gate/DoOnce/MultiGate, member initialization/mutable defaults, return/error propagation, recursion, shadowing, virtual dispatch, overload resolution, authorized implicit conversion, overflow/NaN/invalid casts. Link rules to independent oracle tests. No-exec not purity/memoization.

The decisions taken for integer overflow, division and remainder, non-finite values and numeric conversion, short circuit and evaluation order, signal delivery, null and references, suspension and cancellation, and copying and map order are recorded with their alternatives and acceptance tests in [the compiler semantics decision record](Compiler_Semantics_ADR.md). The record refines this section for implementation and adds no authority of its own: where it and this canon disagree, the canon governs.

What a native class can expose through Godot differs from what Rust expresses: Callable signatures, generics, nested and typed collections, inner classes and visibility. Verified lowering via typed wrappers, static specialization, generated nominal types, explicit contracts when equivalent. Dynamic boundary conversion valid when type checked, result/refusal preserved/tested; generalized Variant or uncontracted call not equivalent. Resolve generics/wildcards or diagnostic before emission. Visual private members are compiler encapsulation, with no protection against a native caller that the engine permits. Do not claim access guarantee engine cannot enforce.

A visual class that derives from another contains what it inherits, and the generated classes are siblings under the engine class at the end of their lineage, because the pinned binding admits only engine classes as a base. The relation is known to the visual language and is invisible to the Godot class hierarchy. It is an expressly accepted difference, and never counts as verified.

Async suspended state captures values by contract, instance context, continuation token; own cancellation prevents further mutation, does not undo external IO. Distinguish sync, async, repeated signal; register wait before exposing emission possibility or prove no missed signal. Test immediate/duplicate emit, freed owner, timeout, reentry, nested call, cleanup error. Sync functions remain sync when called from manual code, not blanket await.

### 12.4 Persistence and maintenance

Evaluate deterministic declarative document format: Git-readable text, canonical order, persistent IDs, schema/migration, UID/path resource refs. Framework code-first does not require visual documents executable; no authorization to change existing runtime formats. No JSON/.tres requirement for existing core; choose representation for new subsystem with ADR and merge/import tests.

Requirements: exact semantic roundtrip, byte-identical repeat serialization for same document, versioned migrations backup/preview, unknown node preservation, temp save + atomic replacement where possible, interrupted recovery, encoding and newlines (files written elsewhere included), long/Unicode paths, external change detection, Git/layout vs semantic diff. Generated code derived; manual edits not automatic bidirectional authoring. For combined authoring, connect only through supported native classes and functions. Preserve incompatible legacy data without execution or implicit translation.

### 12.5 Document format, resources, merge

Test each supported schema with Unicode, key order, floats, refs, signature changes, diffs, import/export, migrations. Any extension schema includes stable document/symbol identity, version, catalog dependencies ID/version, UID/path resource validation. No screen coordinate semantic resolution. Shared layout separate from personal workspace and compilation hash. IDs not name/position derived. Preserve the oldest compatible schema for unchanged documents. New tree and query records require an explicitly versioned dialect, stable scoped IDs and a migration with recovery. Reject an incompatible record under an older header. Reordering and renaming preserve identity. Duplication remaps owned references. Test concurrent edits, conflicting order and delete-versus-reference. Never rewrite an older file merely because it was opened.

Untrusted external files parse within size/depth/node/edge/expansion/reference bounds. Deserialization never launches code, loads plugins or escapes the project root. Bounded opaque unknown payload preserved with diagnostic. Migration backup, preflight, plan, validation, safe write, failure retains original. Old version read need not overwrite on open.

Semantic ID diff/merge distinguishes add/remove, type/signature, rename, value, rewire, movement. Detect delete-vs-edit, conflicting rename, cardinality, missing dependency. No alphabetical resolution of execution order. Reviewable plan then validated apply. Multi-doc recoverable journal; crash cannot silently mix generated revisions. Git merge does not imply distributed collaboration; network collaboration needs separate concurrency model.

### 12.6 Verifiable trust, storage, recovery

Distinguish logical command atomicity, atomic single-file replacement, power-loss durability. Single-file staging same volume, verify write/close, revalidate base file, supported replacement, final identity/hash. Power-loss guarantee needs explicit durability mechanism/tests, not rename alone. Files held open or rewritten by other programs (file locks are advisory), permissions and read-only files, case-sensitive paths, symlinks and mount points, file systems without atomic exchange, Unicode collision. Canonicalize and confine at open and before publication; relative path not sufficient. No external symlink following without permission.

A Frameworks project has one root-level .fwks manifest. Its optional entry selects the initial authoring document and is required when admitted visual documents exist. It never selects runtime code, grants trust or supersedes project.godot. For a previously unknown external project, completing a normal GUI open through the explicit Trust and Open action authorizes builds and execution of that root’s native extensions. Show the resolved root and the execution consequence before that action. Open in Safe Mode permits inspection and editing without execution authority. File selection, shell activation, recent-list discovery, automatic reopen, recovery, parsing and opening a loose document never grant new execution authority. Remember the decision in local user preferences only. A verified first-party template created by the user may be trusted after successful publication and verification of the exact created files. A move to another root requires a fresh decision unless that destination already has its own valid grant.

The manifest holds only the format header and, when the project has visual documents, the entry. It carries no name, identifier, version, scene, machine setting, trust, inventory or window state; the engine's configuration stays in project.godot, the documents in `*.fwdoc` and the export options in export_presets.cfg. A project with no admitted visual documents has a header-only manifest. A trust decision is kept by the resolved root: it does not authenticate each Git revision or detect arbitrary substitution at the same path.

Creation of a new project or additive registration of an existing project publishes new files exclusively, with the project manifest last among required outputs. Partial creations remain unregistered and must be surfaced for recovery or explicit upgrade. An optional migration report is independent. This rule does not waive journal and recovery requirements for changes to existing sets of user files.

Multi-file: prepare write set, record preimages/hashes, recoverable transaction journal, controlled publication, detect third-party changes, commit only after checking all. On restart recover or show conflict before import/run can observe mixed generations. No physical filesystem/process atomicity claim; noncooperating process can see intermediate state. If Godot consumer cannot be isolated, design verifiable alternative. Preserve unknown/invalid user source without destroying content, recovery/read-only by integrity; no executable resource load or tool execution on parse. Explicit bounds bytes/depth/nodes/pins/refs/expansion/errors; large work via explicit budgets, not silent truncation.

Merge identity and base delta, not names/positions. Symbol/type/multiplicity/dependency/delete-edit conflicts semantic and validated before save. No automatically latest-file choice. Autosave source/base/session/checksum; no conflicting replacement without confirmation. Recovery gets new session and validation; old receipt not certification. Tests simulated interruption at protocol points, idempotent replay, moved file, external modification, disk full, Windows lock, subsequent reimport.

## 13. Compiler and execution

### 13.1 Compiler architecture

Explicit pipeline over snapshot, typed diagnostics, immutable input-specific artifacts. No visual editor state dependency. Normative logical order (steps may fuse if contracts preserved):

1. Load/normalize versioned snapshot and manifest; fix dependency/catalog/target/backend/options. Schema/ID validation without executing user code.
2. Validate structural integrity, cardinality, refs, context. Collect symbol declarations first, independent of visual/file order.
3. Resolve signatures, scopes, nominal/structural types, overrides, availability, nullability, effect constraints. Elaborate defaults, wildcard, conversion without document mutation. Identify macro/subgraph contracts and expansion cycles.
4. Expand macros/subgraphs with expansion identities and hygienic substitution; retain origin stack. Revalidate types, permissions, dependencies. No optimization before expanded flow. No extra passes, duplicate representations, incremental infrastructure without measured gain or required capability.
5. Lower to typed IR: CFG, blocks, control edges, temporaries, data dependencies, effects, suspension points. Distinguish arrival execution, argument order, demand evaluation. Generated code never consults canvas positions.
6. Verify definite assignment, dominance where relevant, reachability, returns, expansion limits, valid loops, terminal state, suspension, cleanup, refusal, calls. Identity/source diagnostic per violation. Resolve all required content by stable identity in the full compilation input. Reject ambiguous definitions or unavailable capabilities. Document order, a search through emitted text and a manually completed sample map cannot decide what gets linked. Validate tree reachability, slot types, scope eligibility, linked expansion, query dimensions, work progress and transition bounds before emission.
7. Optimize only valid IR: truly pure constant folding, effect-free dead code, specialization, semantics-preserving transformations. Preserve debug/source mapping; no elimination of observable time/RNG/mutable read/callback evaluation.
8. Emit Rust, resources, the dependency manifest and deterministic source maps into staging. Map state, transition, task and query-stage IDs to real emitted locations. Use typed compilation results to select bindings. Generate one registration path and reuse the authoritative table and installation for each gameplay context. Never overwrite handwritten files or evaluate external code during emission.
9. Build the staged crate with the pinned Cargo and rustc, locked dependencies and warnings as errors. Verify the exact resulting library in the pinned Godot through an isolated native Rust consumer. Check loading, classes, signatures, dependencies, refusals and actual results. Opening an untrusted document starts neither Cargo nor Godot. Compilation and trusted execution require their own authority (13.1.2).
10. Publish only if revision/dependencies current and all outputs valid. Manifest/checksum and recoverable staging; never mixed revisions. Result receipt, diagnostics, exact hash. Failure retains previous last-known-good marked stale, never default current-source run/export.

#### 13.1.1 Compilation key, cancellation, publication

Key includes document/transitive semantic hash, catalog/descriptor versions, compiler version, Rust toolchain, locked dependency graph including gdext, Godot API, debug profile, target, permissions/options. Dependencies include handwritten signatures/bodies affecting inference, inline, generation, validation; resources, UID, native manifest. Timestamp/root hash insufficient. Temporal admission (session/request) separate content key. Layout save no IR invalidation; separate debug navigation metadata. Initially explicit compilation, not on node move. Add dependency cache/incremental only to meet budgets; stale-result protection applies without cache. Cache failure not success; validate input/output identity before reuse. No distributed cache. Include behavioral order, transitive linked definitions, bound gameplay identities and any embedded mixer and work profile. Scope saved-content compatibility to the referenced content. An unrelated document edit must not invalidate an otherwise compatible save.

Worker returns document/snapshot/compile ID/key/staged artifacts/diagnostics. Use case checks live session, admitted compile ID, semantic revision, dependencies, catalog/profile before publish. Out-of-order old compilation discarded or retained as unpublished evidence even after undo same hash. Cache hit admitted through fresh request, never revive canceled work. Close invalidates tokens/cancels cooperatively. No main-thread wait for worker dependent on editor callback.

Each authored definition belongs to one visual document or one handwritten Rust source. Keep distinct identities and reject duplicate definitions. Invalid drafts may be saved while the last verified generation remains available for explicitly labeled recovery. Run and export require a current matching build. Preserve handwritten files, unsupported user content, UIDs and settings. Publish a coherent generation with staging and recovery. If replacement spans several files, block import, run and export until recovery establishes consistency.

Test name collisions, API/external changes, publication failure, cancellation/profile change. If cache/incremental exists test corruption/full-compile equivalence. Shared scenarios, no generalized failure laboratory. Manifest export only required runtime deps, not compiler.

#### 13.1.2 Coherent Godot publication, identity, validation without implicit execution

Generated code is owned by its source document and kept apart from handwritten sources. Stable reserved paths, crate and class names, UIDs, symbol/resource map. Avoid registered class name collisions with handwritten Rust, other graphs and registered engine classes. Class rename/file move/document removal explicitly preserves/migrates scene/Resource refs; no unregistering a referenced class or reusing a UID accidentally. Verify generation, build, registration, loading, inheritance, crossrefs, autoloads, clean import, class resolution after reopen. No hiding production cycles via dynamic load; legitimate reference dependencies distinct executable initialization cycles needing semantics/diagnostic.

Publication manifest inputs/outputs/dependencies/hashes/generation/owned paths; project build checks transitive closure, not only open doc. Prevent mixed generation reads via isolated staging, recoverable journal with actual import/run/export barrier, or demonstrated equivalent. Two generations of a library cannot register the same class at once. Recover before Godot loads the generated library where possible; if the engine cannot be reliably kept from loading a mixed generation, solve before certification, manifest alone doesn't stop engine. No directory rename breaking UID/refs. Remove only registered owned obsolete outputs after reference check. Unexpected manual generated-output edit detected and explicitly resolved, no silent overwrite.

Semantic validation executes no user code. Cargo build scripts written in Rust, procedural macros and native plugins can execute during trusted operations. Treat a build as a trust boundary. Verify in a scoped scratch project with identified dependencies. Do not automatically import or execute untrusted resources. No same-process sandbox guarantee. Apply chapter 19 permissions. Report validation, successful build, actual Godot loading and a real run as distinct results.

Project execution authority may be granted by the trusted GUI open defined in 12.6 and 13.2. An explicit operation is still required. Document parsing and semantic validation never exercise that grant.

Run/Export gate covers workspace and declared supported native Godot routes including CLI export. If engine permits stale artifact run outside plugin, document boundary rather than promise global prohibition; require current manifest in supported route, reject distributable stale build. Last-known-good aids recovery, not current revision certification.

#### 13.1.3 Iteration from edit to running game

The loop the developer waits for is one product contract: detect the semantic change, validate, invalidate, generate, build with Cargo, verify and publish the generation, load it in the engine and run.

- Layout, comment, selection and camera changes compile nothing (12.2.1). Without a semantic change the last verified artifact is reused, admitted through a fresh request (13.1.1). Instance values edited in the Godot Inspector compile nothing (13.3.1).
- Invalidate everything the dependency graph requires and nothing more. Build on Cargo's incremental compilation and the existing generation store; no second publication system. Finer caches need measured stage times that justify them and proof of equivalence with a full build (13.1.1).
- Every build records the duration of each stage, engine start included, and shows the user the current stage and the total. Cancel stays available in every stage.
- Reloading a library and keeping live instances are different promises. Keep state only where it has been verified; otherwise restart the scene or the editor and say which (5.3).

### 13.2 Backend evaluation and limits

Rust source built by Cargo and rustc is the only backend (1.1); no alternative or fallback backend is developed or kept. Arbitrary flow lowered to structured Rust control or an explicit function-specific generated state machine, not graph interpreter/VM. Static local dispatcher for irreducible CFG allowed with emitted blocks/compiled transitions; no general runtime loop reading instructions, node IDs, edges, descriptors, bytecode. Block selection independent of authoring graph. Measure overhead, dominance, loops, early exit, multiple returns, suspension/resume context. If capability cannot safely express, resolve lowering blocker without violating NO-RUNTIME-VM. No performance superiority claim vs UE different engines/languages/workloads.

Tests generated code, cross-process determinism, equivalence with handwritten Rust, equal observable results in debug and release profiles, compilation with warnings as errors, pin/node diagnostics, disk failure, cancellation, Linux release/debug export, last-known-good recovery. If incremental/concurrent, full equivalence and stale results; independent IR model only complex contracts not covered executable comparison. Debug instrumentation must not change logical order, duplicate evaluation, change GAS receipt under controlled clock. Real pause changes wall time and external interactions; distinguish unpaused, virtual clock, interactive comparison.

A trusted GUI open authorizes subsequent user-requested native builds, Cargo build scripts, procedural macros and project GDExtension loading for the admitted root. The same grant covers Build, Run, project Preview, Export, project catalog synchronization and Resource Tools, including necessary import continuations. These workflows must not request trust again while the grant remains valid. Opening alone never starts a build, imports the project, loads a project library or launches gameplay. Safe Mode and stale, missing or revoked grants prohibit execution. Trust does not waive source admission, containment, generation checks or the single Rust AOT backend.

### 13.3 General programming model

- Class graphs: inheritance, base class, compatible initialization/constructor, exported properties, class/instance defaults, composition, overrides.
- Events: Godot lifecycle/input/signals/custom/GAS, ordered execution, reentry and owner lifetime.
- Functions: typed parameters/returns, access, locals, static/instance, pure/impure, overrides, library, controlled recursion. Sync no latent node without changed call contract; explicit async [R10].
- Macros: control/data input/output, instance expansion, libraries, collision protection, defined local state, context/latency, recursive expansion error.
- Collapsed graph: local by-value encapsulation, not shared macro/function; explicit tunnels, expand equivalence [R6].
- Interfaces: contracts, implementation, validated dispatch, required methods, wrong target errors; Godot ports/adapters/base class as backend allows.
- Dispatchers: signals, connect/disconnect/unbind, multiple subscribers, callbacks, ordering, teardown; no implicit global bus.
- Native interoperability uses verified Godot and Rust signatures, typed calls, properties, signals, callbacks and native resource references. Handwritten Rust and generated Rust can call each other through the same public contracts. Exclude scripting resources, code loaders, arbitrary execution and private reflection. Enforce availability in discovery, semantic checking and lowering even for inputs constructed outside the editor. Preserve unsupported legacy references as repairable diagnostics. Never generate an execution fallback.
- Timelines: float/vector/color/event tracks, curves/tangents, scrub, playback rate, play/reverse/stop/loop, finished, jump/set time; AnimationPlayer/Tween adapters, no gameplay preview effects absent explicit editor action.
- Latent nodes: delay, await signal, timer, GAS tasks, continuations/cancel; lifecycle-bound, no post-retirement mutation.

#### 13.3.1 Exported properties

A visual class exposes properties to the Godot Inspector with the behavior of a `#[export]` property written with godot-rust, declared in the graph:

- Types: primitives, vectors, colors, enums and flags, node, scene and resource references, and typed collections of them, through the value adapter of 5.3.
- Presentation: ranges, limits, steps and other hints, categories, groups and documentation.
- Values: the class default lives in the visual document and the instance override in the Godot scene. Editing an instance value compiles nothing; changing a declaration, its default included, is a semantic change of the class.
- Persistence: save, reopen, duplicate and instantiate scenes; undo and redo through Godot's own Inspector history; values and references survive a rebuild that keeps the declaration. Godot stores an instance value only when it differs from the class default: verify what happens to an instance that chose the old default when the default changes, and document it.
- Evolution: each property has a stable identity independent of its name. Rename, retype and removal report the affected scenes and resources, then migrate them or stop for the user's decision; no stored value is lost silently.

Acceptance is observed in the pinned engine; emitted source is not evidence.

## 14. Capability parity matrix

All rows final requirements, not optional future features. Inventory exact classes, overloads, properties, nodes/plugins at UE 5.9 freeze; equivalents proven by outcome, not copying API.

| ID | Blueprint area | Required equivalent | Acceptance evidence |
|---|---|---|---|
| BP-01 | Blueprint Class, child class | Godot visual class, inheritance/composition/defaults | Base/derived, override, instance, native call. |
| BP-02 | EventGraph/custom events | Godot/GAS event graphs | Signal/input/custom/lifecycle/reentry/order. |
| BP-03 | Level Blueprint | AOT Rust scene or level logic | Scene refs, level change, teardown. |
| BP-04 | Construction Script | Isolated editor/preview construction/update | Instantiate, parameter edit, undo, no inadvertent runtime effects. |
| BP-05 | Variables/defaults/exposure | Members, locals, exports, constants, instance override | Types/defaults/serialization/refactor. |
| BP-06 | Functions/libraries | Pure/impure, library, type overload/dispatch | Recursion, return, error, native/visual calls. |
| BP-07 | Macros/libraries | Reusable typed multiple-exec expansion | Two instances, state/scope, expansion errors. |
| BP-08 | Collapsed graph | Local tunneled subgraph | Collapse/expand behavior/ref preservation. |
| BP-09 | Interfaces | Implementable contracts/polymorphic dispatch | Two implementations, wrong type, native call. |
| BP-10 | Dispatchers/delegates | Typed signals/callbacks | Connect/disconnect, multiple listeners, freed owner. |
| BP-11 | Flow controls | Branch, Sequence, Switch, For/ForEach/While, break/continue, Gate, MultiGate, DoOnce, DoN, FlipFlop | Independent order/reset/loop/per-instance state models. |
| BP-12 | Data/operators | Primitives, structs, enums, math, casts, comparison, Select | Operator table, conversions, bounds/null. |
| BP-13 | Collections | Arrays/maps/semantic sets, iteration/mutation | Empty, duplicates, limits, alias/copy, mutation during iteration. |
| BP-14 | Object/class/asset refs | Node/Resource/PackedScene/class, strong/weak/lazy where applicable | Instantiate/free/load/missing path/UID. |
| BP-15 | Components/viewport | Scene composition/hierarchy/inspector/preview | Add/remove/transforms/inheritance/scene save/undo. |
| BP-16 | Timeline/latent | Timeline editor, curves, wait/delay/cancel | Play/reverse/seek/finished/cancel/owner teardown. |
| BP-17 | Networking/RPC/replication | Godot/GAS contracts, authority/peer/ownership/prediction | Real peers, refusal, convergence/rejoin/reconcile. |
| BP-18 | Animation Blueprint/AnimGraph | Pose/state/transition/blend graph, AnimationTree/Player | State machines, blend/notifies/params/sync. |
| BP-19 | Widget Blueprint/UMG | UI editor and visual Control/scene logic, binding/events/preview | HUD, input/focus/navigation/adaptive layout/update. |
| BP-20 | Editor Utility Blueprint/Widget | Isolated editor tools/widgets/automation | Authorized asset operation, undo, export without editor. |
| BP-21 | Blueprint debugging | Breakpoints/steps/watches/stack/trace/instance filter | Sync/async/recursion/macro/peer/source map. |
| BP-22 | Search/Diff/Bookmarks | Index, refs, navigation, diff, bookmarks | Closed symbols, rename, merge conflict, layout-only diff. |
| BP-23 | Native exposure/extensibility | API catalog/custom nodes/metadata/lowering/docs | Example plugin, incompatible version, signature change. |
| BP-24 | Compile/deploy | Headless compile/export, diagnostics, editor-free runtime | Debug/release import/run, determinism, no editor dependency. |
| BP-25 | Data authoring | Typed resources/tables/data/defaults/validation | Authorized external data, schema evolution, refs. |
| BP-26 | Specialized extension graphs | Ecosystem schemas e.g. AI/tasks/abilities/tools | Reference inventory and verified domain equivalent; no arbitrary plugin claim. |

Scope: Animation/Widget Blueprints and editor tools explicit parity. Material Editor, Niagara, Control Rig, Behavior Tree not all Blueprint language: inventory relationship and APIs accessible from Blueprint. Accessible capabilities and specialized visual programming graphs mandatory. Recreating independent non-Blueprint editor is additional scope requiring explicit decision before reference freeze; classification never excludes actual Blueprint capacity. No “100% Blueprint” for ability-only catalog [R11–R15].

### 14.1 Inventory, frozen scope, parity states

Categories not exhaustive per-node/gesture inventory. Before reference design closure, versioned reproducible granular UE 5.9 inventory: editor/actions/node families/types/properties/language/APIs/graph classes/workflows. Record exact build/plugins/platform/sources. Engine/plugin wrappers count not parity. Every accessible reference capability functional Godot equivalent or explicit blocker, no nonexistent translated C++ names. Inventory non-Blueprint editors and accessible capabilities; full recreation requirements fixed before certification, not unilateral late exclusion.

One readable parity table: source/version, capability/observable variants, equivalent, scenario/evidence, state/discrepancy. No database/dashboard or per-row test when evidence covers variants. Separate function, experience, platform compatibility. Registered node without lowering, untested implementation, screenshot-only gesture, code-only API not visual parity. States pending, blocked, implemented without evidence, verified, expressly accepted difference. Only verified meets strict parity; accepted difference reduces claim if missing equivalent, no fake 100%.

For nonmatching engine APIs specify outcome: developer goal, data/feedback/control, limits, interaction cost. Native adapters valid if accessible equivalent. Equal/better experience requires reproducible tasks, no severe ergonomic/accessibility regression, comparable chapter 10 metrics; no aggregate score hiding blocking gesture. No pixel/shortcut identity requirement.

### 14.2 Reference completeness proof

Inventory workflow/operation coverage: types/containers, inputs/outputs/defaults, authoring modes, context variants, tools, accessible nodes, debugging, specialization. Cross official docs with pinned build observation and reproducible project catalog; record sources, actual reference-boundary exclusions, uninspected areas. Do not count aliases/overloads/categories as distinct capability without semantics, or merge distinct behaviors in one row. Uninspected areas block coverage.

Missing Godot API requires proven equivalent, not similar name/placeholder/manual coding instruction. Arbitrary third-party plugins require equivalent extension mechanism, not recreation of all conceivable plugins. Fixed Blueprint functional parity not Unreal internals or universal superiority. UX evidence same authoring tasks; no averaging away critical inferior flow. Product owner approves frozen reference before parity claim; future UE update separate analysis.

## 15. Standard node library and API exposure

Derive ordinary nodes from validated Godot and Rust signatures. Author specialized nodes where interaction or semantics require them. Every distinct supported public capability needs a discoverable typed visual operation with equivalent inputs, results, errors and lifecycle. An internal helper requires no public node. Never expose a raw native call as a substitute for a missing contract. Keep ID, version, category, name, signature, examples, compatibility, side effects, purity, authority, lowering, contract test, licensing and migration with the existing descriptor.

| Family | Required coverage |
|---|---|
| Control and logic | Branch/Sequence/Switch/Select, loops, break/continue, gate, once, multigate, state, assert, error/refusal. |
| Math | Arithmetic, ranges, min/max/clamp, interpolation, trig, noise/random with explicit RNG, vector/transform/quaternion, curves. |
| Data | Comparison, conversion, strings, StringName/NodePath, enum/flag, records, date/time where appropriate, default values. |
| Collections | Construct, get/set, append/remove, contains/find, map/filter/reduce/sort, iterators, copy/read/alias according to contract. |
| Objects and scenes | Validity, type test, cast, instantiate, node lookup, add/remove child, transform, lifecycle and ownership. |
| Resources | Load/reference, PackedScene, Resource properties, path/UID, export, lazy/async where supported. |
| Input and devices | Actions, events, keyboard, mouse, controller, focus, input routing; respect scene context. |
| Physics | Raycasts, overlaps, collisions, 2D/3D queries, filters and typed results, correct thread and frame. |
| Navigation | Agents, paths, regions and avoidance in 2D and 3D, asynchronous results. |
| Animation and time | AnimationPlayer/Tree, tween, signals, timers, timelines, transitions, curves, cancellation. |
| Audio | Play/stop/pause, buses, parameters, streams, cleanup. |
| UI | Control, layout, focus, events, values, theme, explicit bindings and efficient updates. |
| Networking | Peer/session, authorized RPCs, authority, typed messages, connect/disconnect, state and receipt observations. |
| IO | Persistence, authorized paths, loading, validation, errors; separate editor-only operations. |
| Debug | Logs, assertions, tracing, profiler, observation nodes without runtime mutation. |

Exposure is not automatic authorization of every ClassDB method. Filter private/internal access, editor-only APIs, filesystem/network effects, unsupported types, and functions requiring a specific thread/context. Include deprecated nodes with migration. The catalog must not be invented from AI knowledge: generate/validate against the installed version and extension manifests. A signature change fails diagnostically rather than silently rewiring. [R16]

### 15.1 Ergonomics and delivery order

Breadth comes from the catalog of real signatures; productivity from curated nodes for frequent operations. Both use the same descriptors, types, lowering and execution: a curated node is a better face on the same contract, never a second implementation of it or of the engine. Judge curated nodes by use: found by the words a game developer uses, offered from the type of a dragged pin, sensible defaults and target, conversions inserted visibly, readable titles and documentation, diagnostics that name node and pin.

Delivery follows playable scenarios, not the order of a class list. This table orders the work; it makes no family optional.

| Order | Families |
|---|---|
| First | Control and logic, math, data, collections, input, objects and scenes with instantiation, signals and events, physics, resources, timers, debug |
| Next | Animation, audio, UI, persistence, navigation |
| Last | Networking, editor-only operations |

A family is usable when a scenario that needs it can be built visually in a clean project without handwritten code: a character that moves and collides; a projectile that is spawned, hits and frees itself; a health bar that follows a value; a game saved and restored.

## 16. Comprehensive native integration with GAS_Core

### 16.1 Coverage by subsystem

| GAS domain | Visual operations |
|---|---|
| ASC and actors | Locate ASC, actor info, registered attributes, detached readings, cleanup/dispose with explicit ownership. |
| Grants | Grant an ability through a Rust definition, native scene or options. Support loadout, retirement, exact handle lookup, safe specification reads and input binding. |
| Activation | Validate, try activation, observe receipt, cancellation, scope and instancing; distinguish admission, payment and terminal result. |
| Costs | Configure cost, validation, commit, outcome, compensation/refusal; no fictitious refund. |
| Cooldowns | Query, seconds/turns, associated gates and tags, distinguish scheduler and turn advancement. |
| Attributes | Base/current, detached reading and revisions, public mutations with receipts, captures, aggregation, clamp and meta. |
| Effects | Definition/spec/context/result, instant/duration/infinite/periodic/turn, components, stacking, inhibition, remove/refresh/level and handle. |
| Magnitudes | Scalable, SetByCaller, attribute-based, custom calculation, purity and captured definitions. |
| Executions | Evaluation and typed outputs, captures and context, no mutation during evaluation. |
| Tags | Game-owned registry, redirects, restricted/comments, add/remove hold, exact/hierarchy, typed queries and diagnostics. |
| Events | Data, source/target snapshots, try_send, listeners and trigger, distinguish dispatch from listener completion. |
| Cues | Bindings, handlers, burst/persistent, handles and lifecycle-owned release; playback does not determine gameplay success. |
| Targeting | Hit/overlap/location, providers, presets, reticles, target-data mutators, copy and per-target result. |
| Tasks | Wait delay/event/input/target, groups, cancellation and terminal bool, activation scope and owner teardown. |
| Commands | Typed queue, causality, delay, policy, receipts, scope, no double drain. |
| GAS networking | Identities, grants, supported prediction, authority, replica, reconciliation, receipts and documented limits. |
| Integrations | Dialogue, inventory and quests: native Frameworks implementations in later work, not ports of the original bridges; GAS_Core does not require them. |
| Observability | Runtime debug overlay and snapshot/readings, bounded trace, failure tags, per-entity diagnostics. |

Classify every applicable public catalog capability as authoring, runtime call, event, reading, extension point or unsafe/not applicable. Historical lexical declaration count is not an approved node catalog. Audit exact signatures, permissions, pre/postconditions, failures, mutability, versioning, ownership and negative cases. Do not expose internal collaborators as shortcuts or replace existing composition.

### 16.2 Reference visual ability example (semantics)

```mermaid
flowchart LR
    A[Event Activate] --> B[Capture activation scope]
    B --> C[Resolve / validate target]
    C --> D{Target valid?}
    D -->|No| X[End scope with refusal]
    D -->|Yes| E[Commit via current scope]
    E --> F{Commit succeeded?}
    F -->|No| X
    F -->|Yes| G[Wait owned task]
    G --> H{Task completed AND scope open?}
    H -->|No| Y[Stop continuation]
    H -->|Yes| I[Apply effect via public API]
    I --> J[Inspect per-target result]
    J --> K[End current scope]
```

The diagram describes semantics; node names do not become new public signatures by decree. Commit result, effect result and terminal outcome are distinct. If a task or activation is canceled, do not apply late damage. Payment does not imply automatic refund after refusal. Each node emits or consumes actual framework contracts.

### 16.3 Code-first/visual-first equivalence test

Implement the same abilities in Rust/code-first and compiled graph: attack, healing, area, cost/cooldown, buff/debuff, latent task, cancellation, passive, events, target rejection, cues, turn-based and networked. Compare observable receipt/event sequence, base/current values, states and logical handles, tag changes, tick/turn, teardown and refusals. Physical instance identities may differ; compare semantic equivalence, not pointers. Deterministic fixtures and clocks, controlled random seed, negative tests, identical GAS_Core hash for manual/visual comparison and separate reference evidence under §6.4.

## 17. Debugger, profiler, and runtime experience

Official research shows Blueprint provides breakpoints, watches, call stacks and per-instance execution [R9,R17]. Design debugger alongside language even if its full implementation follows the core.

| ID | Capability | Acceptance |
|---|---|---|
| DBG-01 | Breakpoint toggle F9 and menu | Persistent by node ID, enabled/disabled/invalid, remove all and navigation. |
| DBG-02 | Conditional breakpoint/logpoint | Typed safe expression; no extra gameplay execution to evaluate condition; diagnostic. |
| DBG-03 | Pause/continue/step into/over/out | Safe point control, test calls, macros, recursion and async. Do not fake stepping when backend lacks support. |
| DBG-04 | Execution highlighting | Wires and nodes highlighted by real causal event, configurable fade, selected instance. Distinguish recent activity from current state. |
| DBG-05 | Watch pin / variable | Values when evaluated, type, timestamp/revision, out-of-scope/unavailable; do not reevaluate impure getters. |
| DBG-06 | Call stack | Frame, function, graph, node and source map; navigable, distinguish synchronous stack from continuation. |
| DBG-07 | Async trace | Await, resume, cancellation, terminal; retain causality across tasks without depicting a false continuous physical stack. |
| DBG-08 | Instance selection | Filter by document/class/entity/peer and runtime run ID; freed/missing/stale states. |
| DBG-09 | GAS inspector | Detached attribute, effect, grant, tag, cooldown, scope, receipt readings; no live row mutation from watch. |
| DBG-10 | Diagnostics | Import/compile/runtime with node/pin/graph IDs and generated source line; double click and filters; preserve real error. |
| DBG-11 | Remote/multiplayer debug | Authorized and separate peer sessions, exact revision, bounded messages, safe disconnect; no release access by default. |
| DBG-12 | Profiler | Duration, calls, allocations when measurable, per-node/function/graph, p50/p95/p99, sampling overhead and data export. |
| DBG-13 | Disable/debug-only nodes | Explicit compilation policy and semantics; banner if execution differs by configuration. |
| DBG-14 | Source mapping | Stable IR/generated line to node/pin mapping, macro expansion stack, later edits marked stale. |
| DBG-15 | Sessions and resources | Bounded trace ring buffers, backpressure, visible drop count, cleanup on close/reload, no retaining freed Nodes. |

Pausing editor/local game is not equivalent to pausing all clients in a network session. Define safe per-session and clock policy; do not alter authoritative outcomes without test consent. Do not promise time-travel debugging (requires snapshots/replay of state and side effects) as though trace provides it. It may be designed as improvement only with independent contract and tests.

### 17.1 Debugger implementation contract without a VM

Compiler retains revision/function/expansion/node/pin/emitted location mapping from the beginning. Breakpoint anchors survive layout changes and rename by identity; if operation disappears, mark invalid rather than reassign by proximity. Boundary experiments must establish actual control over compiled graph code running in Godot. Use native stepping through debug information where correctly mappable; explicit compiled instrumentation in debug profiles where needed, not a node interpreter VM. For a capability inaccessible through supported API, record blocker and design a specific alternative; do not emit a button that does not actually stop execution.

A session contains run ID, peer/instance, revision and source map, debug configuration, pause points and bounded trace. Step into stops at relevant call entry; step over at next operation of logical frame without entering call; step out returns to observable caller or ends session. Macros map actual expansion, not a nonexistent engine frame. Await/resume retains continuation token and causal link; remote pause does not guarantee authoritative peer stopped. Closing scope or instance invalidates watches and continuations. Evaluate conditions on captured values and permitted expressions; do not call impure getters for observation. Distinguish unevaluated, unavailable, stale and actual null.

Separate profiler from tracing: aggregate metrics and bounded samples, context tags, drop counts and measured overhead. Exclude unnecessary hooks and transport in release by verified generation/manifests; if a runtime capability truly requires native code declare dependency. Tests: debug/release without pauses, controlled-clock pause, actual external latency, two peers, recursion, macro expansion, later source edit, freed instance, disconnect and full buffers. Debugger not complete until real backend demonstrates these behaviors.

### 17.2 Real control, instrumentation and remote sessions

Distinguish real breakpoint from trace/logpoint: execution notification does not stop before effect. Pause identifies exactly which thread, instance, logical frame, process or peer stopped; UI must not promise all peers paused. Do not block Godot main thread awaiting response that same thread must process. Test available native mechanism, and where compiled instrumentation needed demonstrate suspension/resume preserving order, types, owner and continuations. If sync path cannot pause without changing contract, resolve integration blocker before claiming parity. Do not transform synchronous function into coroutine to enable debugger. Breakpoint condition can read snapshots and safe expressions; effectful getters require explicit execution outside automatic observation. Show when optimized, unevaluated, inaccessible or stale value cannot be inspected; do not reevaluate just for display.

Debug session has authorization, run/peer/instance ID, code hash, artifact generation and exact source map. Reopening same graph cannot associate previous session by name. Remote debug limits transport, exposure, authentication/authorized scope, messages, queues and retention; no shell, arbitrary evaluation or gameplay mutation through observation. Disconnect has explicit resume/terminate policy; never abandon suspended process without control. Do not distribute listeners/instrumentation in release unless justified product dependency. Tests: breakpoint before write, conditional true/false, step in sync function, loop, macro and await, instance close while paused, network loss, source map mismatch, multiple instances, effect order, release export and program comparison without pause. Debug profile that changes semantics without pauses is a regression.

## 18. Specialized graphs and consistent UX

### 18.1 Scene/Class/Construction Graphs

Base/derived class creation, 2D/3D scene preview, composition, instance defaults, editable references, safe editor construction, runtime lifecycle hooks. Preview effects limited to isolated preview scene/resources or explicitly authorized transactional editor operations. Do not promise rollback of arbitrary IO/callbacks; irreversible operations prevented in preview or independently confirmed. Test hot reload, instantiated scene, shared resources, override, owner and teardown.

### 18.2 Animation Graphs

Dedicated workspace with preview, state machine, blend graph, transitions, parameters, clips, notifies/events and curves. Use AnimationTree/AnimationPlayer adapters and applicable resources, do not rewrite Godot rendering/skeleton. Pose types, clocks and transition rules are specialized. Test blending, transitions, locomotion, state recovery, cancellation and performance. UE Animation Blueprints, state machines and blend spaces define semantic objective [R12,R13]. Inventory update/evaluation, state aliases, sync/transition rules, per-bone blending and pose layers, notifies, linked layers, root motion and parameter access according to pinned reference; do not declare equivalence merely by exposing AnimationTree. Adapters exploit Godot capability, and pose/animation gaps block affected equivalent.

### 18.3 Widget Graphs

Preview and Control tree, anchors, containers, properties, themes, focus, input and signals; layout separate from logic, typed bindings and explicit update. Test HUD, menu, keyboard/controller navigation, responsiveness, accessibility, release. Do not recreate UMG literally: reproduce capabilities with Godot UI systems. Include widget designer, reusable components, composition and properties, explicit bindings, lifecycle events, focus navigation, UI animations, clipping, responsive scaling, data previews and accessibility tests. Do not replace native layout editor if integration offers same verifiable experience.

### 18.4 Editor Utility Graphs

Editor-only tools, resource selection, inspector, batch operations, plugins and own widgets, with permissions and undo. Prevent accidental editor-only export. Examples: transactional asset rename, scene validation and reports. Never execute automation simply by opening a graph. [R14]

### 18.5 Libraries, data and domain extensions

Function/macro libraries, interfaces, data resources, node modules and custom schemas. Editors share viewport, actions, design and persistence but do not automatically mix control, pose, state and data graphs. Each new domain has schema, tests, plugin manifest and documentation.

### 18.6 Specialization contracts and generated resources

Control, pose, UI, construction and tool graphs have different execution semantics. Each schema defines edge types, clocks, evaluation order, state domain, input/output, lifecycle, side effect restrictions and lowering. Shared editor, commands, transactions, catalog and diagnostics do not require same CFG everywhere. Specialized lowering uses the same Rust backend and emits, where the capability requires them, native declarative Godot resources (e.g. AnimationTree or Control scene); not a second code generator and not a generic graph VM/interpreter during gameplay. Resources are derived artifacts subject to chapter 13 manifest/publication, not alternative program authority or parallel runtime. Preview reads isolated state and cannot replace real execution. Each schema has roundtrip, import, resource identity, execution, export and migration tests. Visually correct specialized editor producing only nonexecutable metadata fails requirement.

## 19. Developer Experience, AI, and MCP

- Query API: list documents/symbols/nodes/pins/edges, describe definitions, search references, read diagnostics, retrieve revision and hash.
- Edit API: batch plan, validate, dry-run, apply with expected revision, rollback/undo, semantic diff and compound operations. No mouse coordinates or UI dependency.
- Compilation API: compile/validate headless, select target, machine-readable diagnostics, source map, result and hash; explicit publication.
- CLI and adapters: documented commands/exit codes, payload limits, paths confined to project, no arbitrary system command execution. Separate authoring, compilation and execution.
- MCP is required product capability, optional installation/use for consumer. Develop server in Developer Experience block with defined transport and permissions, real tools, typed versioned schemas, authorized workspace, allowlisted commands, destructive confirmation; never write to addons/frameworks from consumer. Product implementation approval covers capability; do not activate tools or connect external projects without user authorization.
- Skills: llms.md and SKILL.md explain rules, schemas, catalog, verified examples. No internal phase names in public docs. Document graph/code differences, snapshots, receipts and limits. Do not publish node without lowering/contract.
- Git: semantic diff, review before commit, ID/signature conflicts, marked generated files, merge and migration without hidden changes. Preserve history and policies.
- Extensibility: custom node via manifest/descriptors, schema, pin definitions, validation and lowering backend; compatibility tests; isolated editor-only helpers; no implicit runtime permission or monkey-patching.

### 19.1 Single authoring API and trust boundaries

UI, CLI and MCP are adapters to same use cases. Query returns snapshot with identity/revision, not mutable memory references. Edit tools accept typed semantic operations, expected revision/session, verifiable write set. Dry-run returns plan/diagnostics, neither mutates nor executes; confirmation invalidates old plans if files, catalog, session or permissions change. MCP does not take implicit decisions from instructions inside file, comment, compiler output or node metadata: these are untrusted data. Separate permissions for read, edit, compile, artifact write and execution. Confirm destructive/external operations beyond granted permissions; do not execute third-party code, import untrusted projects or connect network merely by analyzing graph.

The GUI collects project execution consent once at the project boundary. Trust and Open, Trust Project and clearly labeled trusted adoption or upgrade actions use the same root-scoped grant. Safe Mode can be elevated only by an explicit user decision. Opening a project does not authorize unrelated projects, installation of new external tools, destructive changes, arbitrary network operations or execution requested by file contents. Non-interactive compile and export retain the existing remembered-root or per-invocation --trust policy. The flag never persists consent. Automation cannot simulate a trusted GUI open. Revalidate the effective grant at the execution boundary.

Node extensions declare provenance, version, compatibility, dependencies, types, effects and backend; descriptors do not authorize plugin code execution. Distinguish validated declarative extension from trusted native Rust extension installed with explicit authorization. Do not promise sandbox for same-process native plugins. Demonstrate the mechanism behind any isolation claim. Catalog cannot emit arbitrary code without validated symbols, effects, permissions and escaping. Test name/path injection, malformed catalog, missing plugin, duplicate request, stale revision, outside-workspace access, read-only addon files, confirmed operation followed by external change and command parity between UI and real client. Tools return failure receipts, not textual success for refusal.

## 20. Testing, quality, and performance

### 20.1 Product-oriented testing strategy

Chapter 4 governs verification. Preserve each original GAS guarantee using §6.4 evidence and Rust tests. Demonstrate new visual capabilities in positive, negative and combined cases. Use native Rust integration tests, Godot headless runs and interactive editor sessions. Use existing Rust property or fuzzing tools where justified. Assess coverage by observed behavior and risk. Additional infrastructure or test counts confer no coverage.

**Real application, no probes.** Behavior that a person can observe is tried in the running application on the product owner's computer, driven with computer control on a disposable project, and recorded with what the screen and the files showed. Do not write a probe to observe it instead: no throwaway program, instrumented build, harness or temporary test. A test that stays as a regression or contract check is not a probe, and it does not replace the trial. A trial that could not be made is `NOT_RUN`. The spatial probes of trees and queries are product behavior and are not what this rule names.

| Area | Evidence necessary to close capability |
|---|---|
| Domain and editing | ID/type/scope/connection invariants, transactions, clipboard, undo/redo, recovery; reproducible sequences and adverse cases. |
| Visual editor | Real creation, wiring, selection, focus, navigation and refactor tasks; Blueprint comparison, human review and visual evidence. Automate repetitive gestures when practical with existing tools; no universal UI robot. |
| Compiler and language | Positive/negative graph corpus, deterministic generated code, mapped diagnostics, strict compilation and loading in Godot, execution equivalent to manual code and async cases. |
| GAS and networking | Imported guarantees via §6.4 evidence, Rust regressions, transactional changes, lifecycle, isolation, real ENet peers, prediction and reconciliation. |
| RPG and state ownership | Verify release once, refused changes without partial publication, interrupted tasks, read-only saves, recovery with a fresh owner, compatibility and visual equivalence. |
| Spatial queries | Real 2D and 3D probes, deterministic mock inputs, bounded work and progress, ties, refusal, cancellation, stale results, controlled replay and native allocation evidence. |
| Debug, extensions and security | Actual breakpoints/stepping, watches without effects, missing/versioned plugins, malformed inputs, outside-workspace access, cancellation, public API. |
| Distribution | Real consumers with separate/combined modules, executed debug/release import/export, no maintenance tooling in game. |
| Performance and memory | Representative comparable workloads, same environment, scaling, p95/p99 and teardown; investigate reproducible regressions, not intuition-driven optimization. |
| Parity | Sufficient evidence for every Blueprint inventory capability and port guarantee. A parameterized test or real case can cover several rows; counting tests does not establish coverage. |

Sections 20.2 and 20.5 are catalogs of critical behaviors, not a list of programs, jobs, crates or testing subsystems to build. They may share simple fixtures/harnesses without losing coverage. Missing outcomes remain pending. Import, screenshot, log or test presence does not establish execution. Keep verifier small; when manual testing proves a visual contract not practically automatable, record scenario/result instead of building a graphical test platform.

### 20.2 Critical interaction test matrix

| Case | Fixture / operation | Invariant |
|---|---|---|
| `connect_undo` | Two nodes, output→input connection, undo/redo | Expected identity, type and hash; no duplicate edge. |
| `move_links` | Fan-out to five targets, Ctrl drag to compatible output | All move or none; cancel restores. |
| `replace_link` | Occupied input, replace then undo | Original recovered, no orphaned wires. |
| `cancel_drag` | Incompatible connection, focus loss mid-drag | Byte/semantic equality of document; gesture idle. |
| `insert_cast` | Conversion node insert | Two links and explicit converter, single transaction. |
| `break_links` | Break one of five links then Alt+click | Expected cardinality; rest intact; exact undo. |
| `clipboard_roundtrip` | Copy, duplicate, cut/paste multiselection with macro and collapsed graph | Unique IDs, internal links, scope, correct shared references. |
| `reject_clipboard` | Invalid clipboard, missing type, graph revision conflict | Refusal without mutation or explicitly preserved placeholder. |
| `rename_symbol` | F2 rename member used in three graphs, undo | Stable identity and coherent references. |
| `collapse_expand` | Collapse/expand selection with multiple boundaries | Semantic equivalence and control order. |
| `split_pin` | Split struct, reconnect, recombine | Fields/defaults/IDs retain meaning; diagnostic if impossible. |
| `remove_case` | Delete connected Switch case | Impact preview, confirmation and exact undo. |
| `text_focus` | Type text and use Ctrl+C/Z/F2 | Correct focus, no accidental graph edit. |
| `large_graph` | 10,000 nodes, navigate/select/search | Usable UX and bounded memory; no unnecessary invisible controls. |
| `close_documents` | Open/close 100 documents/sessions | No sustained instance/signal connection growth; recovery saved. |
| `save_failure` | Save failure/disk full/external change | Original intact, dirty flag/recovery, actionable message. |
| `migrate_pin` | Node signature changes across revisions | Valid mapping only; orphan pins preserved and diagnosed. |
| `debug_instances` | Breakpoint in function, macro, async task and two instances | Correct step/trace, watches not reevaluated, correct owner. |
| `cancel_ability` | Ability graph canceled before apply | No late mutation; terminal result equivalent to manual. |

### 20.3 Proposed performance targets

Design budgets, not actual measurements. Adjust values only with justification and reproducible evidence, not after failure to claim victory. Base hardware: developer Linux workstation; record CPU/GPU/RAM, Godot version, resolution, DPI, renderer, power profile and clocks. UE and candidate comparison on same machine, equivalent tasks, warmup, identical data where possible.

| Metric | Initial acceptance target |
|---|---|
| Canvas with 100 nodes | Stable 60 FPS during pan/zoom/drag; p95 frame ≤ 16.7 ms in target profile. |
| Canvas with 1,000 nodes | Same goal in representative viewport; measured culling/LOD/fan-out; no freezing. |
| 10,000-node document | Usable navigation/selection, initial p95 frame ≤ 33.3 ms in stressed view; target 60 FPS where feasible. |
| Selection/drag feedback | Next frame where possible; input-to-feedback p95 ≤ 50 ms. |
| Context menu and warm search | First result p95 ≤ 100 ms with complete catalog; cold indexing visible and cancelable. |
| Edit commands | Small edit p95 ≤ 50 ms; large batches provide progress/cancellation; no blocking without feedback. |
| Save/compile | Measure full and, when available, incremental compilation by size, cold/warm as applicable; iteration targets below; determinism mandatory. |
| Generated runtime | Paired comparison with equivalent handwritten Rust in the same build profile, median target no worse than +5%, p95 no worse than +10% on defined workloads; investigate divergence and disclose unavoidable overhead. |
| GAS_Core code-first runtime | No reproducible regressions from optional subsystem; controlled suite and consumer comparison. |
| Trees and queries | Measure idle, active, refused and interrupted paths. Require the warmed allocation contract of §§3 and 6.8. Measure probe distributions on the target. Calibration cannot alter the current replay profile. |
| Memory | After finite teardown, zero improperly retained session objects and no sustained growth slope; distinguish bounded shared caches and legitimate resource warmup. Measure native/Rust counts, RSS and attributable memory; RSS alone does not establish leaks. |
| Trace/debug | Bounded buffers, measured overhead; demonstrate no cost of disabled instrumentation in release according to backend. |

Measure at least three sizes, different densities, node types, connection profiles, mass selection, large-catalog menu, layouts, undo, compilation and multiple documents. Keep raw samples, outliers and protocol; don't compare different CPU runners as A/B. p95/p99 and dropped frames matter more than average FPS for editor.

**Edit to running game.** Provisional design targets, measured from the Run request until graph code runs in the engine, in the debug profile. *Warm* means dependencies already compiled and a previous successful build of the same project; *cold* means an empty build directory with dependencies already fetched.

| Change before Run | Provisional target |
|---|---|
| None, or layout, comments or camera only | No Cargo build |
| Inspector instance values only | No Cargo build |
| Logic inside one function, warm | p95 ≤ 5 s |
| New or changed function, variable, signal or property, warm | p95 ≤ 15 s |
| Cold | Measured and reported by size; target set from the baseline |

Report p50 and p95 for the total and for each stage, and release builds separately. First record a baseline on fixed fixtures and hardware; the numbers above become budgets only once confirmed or revised with that evidence, before a candidate is measured (20.4).

### 20.4 Reproducible budgets and non-regression

Values in 20.3 are initial targets, not executed measurements. Fix fixture, size/density, hardware, version, profile, resolution/DPI if relevant, warmup and sufficient samples. Retain raw data, p50/p95/p99 and memory when relevant. For GAS reuse original workloads and A/B in same environment; different CPUs do not establish regression. Exploratory benchmark needs no elaborate lab protocol or new infrastructure. Closing capability requires budgets set before candidate measurement, never lowered to convert failure to success. Distinguish noise, reproducible differences and correctness defects. Investigate measured bottleneck before optimization. For state and query work, report the work profile, agent and candidate counts, actual inputs, per-probe cost and completion ticks. Isolate Rust and native allocation evidence. Rust counters alone do not measure Godot allocations. Missing measurements remain pending. Do not invent a frame-time threshold for an uncalibrated workload.

Compare equivalent Blueprint UX tasks, time/steps/errors/recovery, readability, accessibility and feedback. Simple screenshots/video, human inspection and basic metrics suffice; automated golden images only if useful for reproducible regression. No capture platform, user telemetry or Cartesian matrix of resolutions/colors/DPI/every gesture. Test representative combinations and actual edge cases; fix product. No averaging away blocking gesture.

Separate functional failure, performance, ownership, coverage and compatibility. Pending target not approved; simulation cannot replace actual engine, network or export when contract requires them. No separate oracle for every trivial helper: preserve GAS original, compare equivalent programs for compilation, use independent expectations/models for critical invariants when needed. Methodological improvement must solve a real evidence problem, not create another project.

### 20.5 Concurrency, failure and traceability coverage

Cover transition/failure cases with available or new tests where missing, no milestone names. Each case need not be a file; short names reused within contextual modules. This table supplements tests and points to normative authority, not new implementation of rules.

| Case | Contract and evidence |
|---|---|
| `stale_compile` | Edit A→B→A and close/reopen during compilation; old result rejected despite same hash; new request may reuse validated cache (12.2.2, 13.1.1). |
| `publish_recover` | Interrupt after each write and recover; no supported Run/Export uses mixed generations (12.6, 13.1.2). |
| `rename_class` | Rename/move generated class with scenes/crossrefs, UID and clean import/export compatibility (13.1.2). |
| `undo_context` | Inspector, canvas, modal, two windows and external edit; coherent history without reverting others (9.7). |
| `callback_reenter` | Callback frees owner or attempts reentry; no invalid borrow, late result rejected (5.3.1). |
| `cancel_worker` | If background work exists, cancel/close extension during work; teardown without callback after unload (5.3.1). |
| `scope_resume` | Emission before/during await, cancel and double signal; sync/async contract preserved (12.3.2). |
| `pause_before_write` | Stop before mutation, inspect without reevaluation and continue once (17.2). |
| `deny_external` | Unknown external input, passive open, Safe Mode and revoked grants cannot trigger builds, native loading, tool execution or unauthorized writes. Reject path escape and unauthorized add-on access even for trusted roots. Verify that explicit Trust and Open authorizes only the selected root, launches nothing by itself and permits the next requested native operation without another prompt. Verify moved roots, cancellation, stale requests and CLI scope (12.6, 13.1.2, 13.2, 19.1). |
| `native_package` | Visual-only, GAS-only, standalone state and combined consumers. Verify unique registration, debug and release, package contents, launch and absence of tooling or scripting under §5.2. |
| `oracle_change` | Expectations come from the exact source revision, never mixed across revisions; direct port preserves implementation (6.1.1). |
| `empty_suite` | Runner receives empty selection, ignored mandatory test or failed import; cannot certify (4.3). |
| `setup_missing` | Remove each build component in turn; the check names it before compiling and nothing is published (5.3.2). |
| `property_change` | Rename, retype and remove an exported property with saved scenes; values migrate or the user decides, never a silent loss (13.3.1). |

Review coverage against capabilities and GAS mapping, not directory names or second test database. Retain every guarantee of the original GAS tests and supplemental cases; tests that hold different guarantees of the same operation through Rust, UI or network are not duplicates merely because text resembles. Do not refactor tests for aesthetic duplication. For production review duplicated authorities (state, algorithm, validator, registry, pipeline) and truly redundant code; no pair detector or disposition register as objective. Consolidate only same contract, ownership and lifecycle, not different behaviors that look similar. Any production architecture exception requires correction or explicit owner decision, not automatic allowlist.

## 21. Normative execution and acceptance roadmap

Only place where phases sequence Frameworks delivery. Titles/numbers never enter filenames, tests, fixtures, functions, crates, jobs, commands, branches, commits, resources or public documentation. Phases are not product flags or CI labels. No implementation without authorization. No closure with outstanding in-scope obligations. Minimum traceability in 1.3 and evidence in chapter 4 apply to all deliveries; technical obligations are not redefined here.

Visual priority dictates product sequence, not inversion of technical dependencies. Deliver cohesive batches of usable capability with necessary tests in same change, not tooling microdeliveries. No cross-cutting infrastructure until concrete consumer. First actual edit experience (create, connect, move, delete, undo, feedback) is first product result. Advanced capabilities remain mandatory in their deliveries, not prematurely implemented. Prove minimum boundary and investigate experience, then implement editing model/UI in one vertical batch. Minimum semantic core exists before its corresponding gesture, no full language before editor. Design advanced type/symbol/refactor gestures from start; integral acceptance when contracts complete, not via stubs. Design compiler and debugger together; early viability prevents irreversible backend blocking parity. Direct GAS port uses original; inventory/oracle preparation may start early without replacing visual priority.

### Phase 1. Constitution, sources, and minimum boundary

**Entry:** approved canon and repository authorization. **Authority:** chapters 1–6.

- Fix repository/license, GAS snapshot, Rust/gdext/Godot/Linux x86_64 ABI. Preserve Blueprint and Orchestrator references without copying upstream. Do not reinvent inventory of thousands of GAS contracts before UI; reuse existing inventory and complete mapping during port.
- Create only workspace/minimum adapter needed to load Rust extension in Godot, show actual surface and test native call. Initial xtask runs check/test; basic production gates via Cargo/simple rules. No empty crates, receipt system, test framework, empty catalogs, full differential harness or premature multiplatform pipeline. Verify other capabilities when they exist.
- Resolve design-critical boundary blockers with small native Rust examples covering Control, class registration, callbacks, clean exit, loading AOT code in Godot, source mapping and export. Verify limitations before depending on them. Experiments alone do not close production contracts.

**Exit:** minimum working native tool, verified fundamental boundaries, active production policies and reliable basic runner. Add remaining infrastructure alongside consuming capability. Move immediately to visual design, not autonomous foundation project.

### Phase 2. Visual research and professional design

**Entry:** minimum boundary demonstrated. **Authority:** chapters 2, 7–10 and 14.1.

- Observe exact Blueprint 5.9 build and compatible Orchestrator; record original captures/gestures, error scenarios, menus, nodes, wires, keyboard, clipboard, refactor, debugging, specialized graphs, accessibility. Build granular parity inventory and resolve scope of related editors before final criteria. Design screenshots are not functional evidence.
- Define design system, visual grammar, panels, workspace, states, typography, colors, original icons, hit targets, navigation, accessibility, keymap, feedback, gesture criteria. Include 9.6 edge cases.
- Test selected Iced workspace/canvas and Godot integration with representative corpus, gestures, focus and density. Optimize within Iced for measured deficiencies. No GraphEdit production candidate or second renderer. Canvas does not own semantics. Set initial budgets/methodology (20.4) before implementation evaluation.
- Design document/identity/edit/history/symbol/minimal type/catalog/persistence/source mapping contracts alongside UX. Choose format using roundtrip/merge and chapter 12 requirements before production data. Document unavailable compile/runtime states, no fabricated PASS.

**Exit:** real research dossier, approved design, reference inventory/equivalence criteria, justified canvas/format, gesture spec/minimum model. No screenshot parity claim.

### Phase 3. Professional editor and transactional editing core

**Entry:** approved design and minimum contracts. **Authority:** chapters 8–12, 20.2–20.5.

- Implement real Rust editing verticals: document, nodes, edges, pins, identity, monotonic revision, commands, structural validation, initial type compatibility, history, snapshots, layout and save. First connect gesture uses same contract as headless/API. No temporary UI model requiring migration later.
- Implement available fundamental creation, selection, movement, pan/zoom, context search, wire connection/disconnection/replacement, cancellation, clipboard, duplication, deletion, undo/redo, comments/reroutes, inspector, navigation, focus/keymap, feedback and recovery. Preflight and atomic commit for compound actions; gestures never mutate preview. Advanced symbol/type/refactor interactions retain explicit requirements and no deceptive buttons.
- Exercise actual GUI with minimum-contract real nodes, 100/1,000/10,000 nodes, dark and high-contrast dark themes and teardown; verify stable snapshots and command API in headless tests.

**Exit:** operational fundamental UX, definitive minimum model, verified available gesture transactions, real initial persistence and visual performance for scope. Advanced refactor/semantic actions completed/tested in next delivery, still final obligations. No claim of full editor parity.

### Phase 4. Semantic core and visual authoring completion

**Entry:** verified fundamental editor/transactions. **Authority:** chapters 9, 11–12, 15.

- Consolidate types, IDs, dynamic pins, symbols, visibility, classes, signatures, scopes, categories, dependencies, catalog and restrictions. Distinguish editable document from compilable program, diagnostics, missing refs, migration and orphan preservation.
- Complete gestures requiring advanced semantics: global rename, find references, promote, split/recombine, collapse/expand, macros as declarative structures, replacement/conversion, signature changes, cross-document refactor, conflicts, diff/merge, undo/redo and recovery. Function/macro gestures may represent complete program; no language execution claim without compiler. Verify representation/transaction equivalence; repeat runtime equivalence after compile.
- Verify edit invariants, roundtrip, invalid input, rollback, stale revision, disk failures and migration. Use parameterized/property/fuzz tests from existing tools where state space warrants; no complete independent editor model per gesture. Verify UI/headless/API use same use cases. Complete chapter 9 gesture matrix with representative docs and review design against measurements.

**Exit:** pure Rust semantic core, professional complete authoring editor for supported catalog/types, verified persistence/diff/refactor/recovery. Run/debug explicitly pending until delivery; no functional run UI without backend. Do not redesign editor when compiler arrives.

### Phase 5. Compiler, AOT backend, and basic debugging

**Entry:** semantic model and editor contract established. **Authority:** chapters 12–13, 17.1–17.2, 20.5.

- Implement normative pipeline: resolution, hygienic expansion, typed IR/CFG, flow/type/effect validation, lowering, Rust source generation (safe optimization when justified), Cargo/rustc build of the GDExtension, source maps, diagnostics, verified loading in Godot. Complete instruction corpus for supported nodes; remaining catalog next delivery without breaking contracts.
- Implement compile identity, dependencies, cancellation, logical atomic publication. Incremental only when full compilation misses budget, not requirement for first AOT execution. Validate generated source without overwriting manual, save separate from compile, stale last-known-good not current. Export general programs as their compiled library, without editor, compiler or workspace components.
- Integrate real minimal debugger: diagnostic navigation, mapped breakpoint, instance selection and stepping through basic function. Demonstrate instrumentation and exact source without VM. Design observation points for advanced set, avoid backend rewrite. Test equivalent code sequences, type/scope errors, basic async.
- Deliver guided toolchain setup (5.3.2) and the iteration loop (13.1.3), with the baseline of 20.3.

**Exit:** deterministic executable pipeline, real compilation/export, equivalent supported corpus, viable minimal debugging/stable mapping, iteration baseline recorded, failed compilation never publishes corrupted artifacts. General language/advanced debugger parity have own criteria.

### Phase 6. General visual language and catalog

**Entry:** verified AOT compiler/minimal debugger. **Authority:** chapters 12–15 and 18.1.

- Complete general Blueprint inventory capabilities: classes/scenes, composition, inheritance, defaults, functions, macros, interfaces, events, signals, parameters/returns, properties, own types, collections, casts, flow, async, timelines, RPC and authority. Test arbitrary flow without VM against idiomatic handwritten Rust equivalents; no unexecuted features promised.
- Implement an actual-signature catalog for Godot and native Rust extensions with availability, contextual filtering, documentation and migrations. Cover the standard library and physics, input, I/O, animation, UI, audio, scene and resource APIs. Separate editor-only operations. Verify class and scene construction and native preview. Full specialized editors follow their own delivery.
- Deliver exported properties (13.3.1) and order the standard library and its curated nodes as in 15.1.
- Revalidate editing, refactoring and persistence with real graphs. Compare expand, collapse, macros and emission with handwritten Rust. Run general, handwritten and combined exports, including negative cases and native debugging. Verify §5.2 from source through the exported package. Close general language parity rows only.

**Exit:** general visual product without GAS_Core, code-first/visual/hybrid, exact catalog and exported program; verified general rows, the 15.1 scenarios built without handwritten code, no mandatory general capability hidden behind placeholders. Platform gaps explicit, no total parity claim.

### Phase 7. Direct GAS_Engine port to GAS_Core

**Entry.** Verified native boundary, pinned GAS revision and prior visual prerequisites. **Authority.** §§2.3, 5, 6.1–6.6, 20 and 22.

- Port original units/solutions in actual dependency order; preserve values, tags/attributes, effects/magnitudes, grants/abilities, costs/cooldowns, targeting/tasks/cues, scopes/scheduler/commands, transactions, networking, lifecycle, observability, authoring, distribution. List does not replace source inventory; transfer each with tests and real dependencies. No new algorithms for solved problems.
- Complete source-to-Rust mapping, transfer the original test guarantees and compare with independent observations under §§6.4–6.6. Verify FFI, reentry, Rust extension points, scenes, precision and order. Preserve the original and resolve or explicitly authorize differences.
- Validate Rust code-first, standalone consumer, real ENet, runtime library export without editor, adversarial tests, teardown and paired performance. Resolve discrepancies/reproducible tails; document format limits. Port examples, API docs and project registries without editor dependency.

**Exit:** complete inventory, equivalence of all guarantees, integrated runtime and real consumers, distribution and measurements. No file percentage or single successful attack as port closure. GAS_Engine independent and frozen.

### Phase 8. Visual integration of GAS_Core, RPG cores, states and queries

**Entry.** Verified general language and direct GAS port. **Authority.** §§5.2, 6.7–6.8, 15–16, 20 and 22.

- Extend the existing visual catalog with applicable public GAS capabilities, including authoring, runtime operations, reads, events, hooks, errors, receipts and diagnostics. Follow §15. Keep internal setters private. No UI-owned gameplay rules.
- Expose the §6.7 cores through typed item and quest tables, AOT dialogue content and discoverable nodes for each distinct public operation. Exercise both native Rust and graph authoring. Verify the real editor and exported game.
- Deliver §6.8 trees as a usable path from authoring to exported execution before expanding the query UI. Verify atomic scope and recovery first. Prove real probe semantics and native allocation behavior early. Then complete query authoring, compilation, typed operations, preview and integration. Preserve separate evidence for tree behavior and spatial work.
- Verify creation of GAS classes, callbacks, resources from compiled graphs through the native facade and tested bridges. Nodes respect owner, scope, result, authority, source/target, lifecycle and refusal. Every supported public capability has verified visual representation/equivalent; generic manual-code node is not coverage for inaccessible operation.
- Execute equivalent scenarios in handwritten and generated Rust on the same GAS_Core. Use §6.4 for applicable port comparisons. Cover positive, negative, network, cancellation, multi-actor and export cases. Test a tree that requires no RPG content and a combined game. Preserve editor independence and code-first gameplay.

**Exit.** The applicable matrix covers each public operation, both authoring modes and separate and combined installation. Verify §§6.7–6.8 through real editing, native execution and export without consumer patches. A pending obligation keeps the combined exit open. Retain evidence for unaffected capabilities at its verified revision. Revalidate affected dependencies whenever they change.

### Phase 9. Advanced debugger, profiler, and specialized graphs

**Entry:** general language and actual source maps; GAS available for specialized inspector. **Authority:** chapters 17–18, 14.1–14.2, 20.5.

- Complete conditional breakpoints, logpoints, stepping, watches, stack, async trace, instance/peer filtering, authorized remote debug, profiler, overhead, buffers and lifecycle. Test real pause limits and equivalence without pause. Integrate detached GAS readings and causality.
- Build equivalent Animation, Widget, Scene/Class/Construction and Editor Utility editors with own schema, types, safe preview, native contracts and complete workflows. Cover frozen related-editor scope; no subset parity claim. Do not duplicate render/UI/animation engine when native adapter meets outcome.
- Revalidate dense graph UX, debug/release, accessibility, export and specialized scenarios. Debug/preview does not change production state by observation or implicit execution.

**Exit:** debugger/specialized rows verified, known performance, release without editor-only tools, product interface reapproved through actual use.

### Phase 10. Developer Experience, MCP, and extensibility

**Entry:** stable visual and GAS contracts. **Authority:** chapters 15, 19, 4, 20.5.

- Complete semantic query/edit/validate/compile API, product CLI, versioned contracts, batch/dry-run, permissions, diagnostics, receipts. API not bypass or coordinate dependent; xtask remains exempt internal infrastructure, not public authoring API.
- Complete optional-install MCP with real tools, schema, authorized workspace, limits, transport, destructive operation review and client tests. Protect consumer addons, no arbitrary shell/implicit document execution. Skills do not substitute MCP.
- Docs/skills derived from verified signatures, compiled examples. Extensions with manifests, versions, catalog, migration, validation/distribution. Test conflicts, missing plugins, compatibility, APIs, third-party extensions. Product APIs respect all policies.

**Exit:** real API/CLI/MCP, docs without internal milestones, extensibility and UI-equivalent editing, real client/security tests. No extension support claim if installed framework must be modified.

### Phase 11. Comprehensive certification and distribution

**Entry:** all prior deliveries closed within scope. **Authority:** chapters 4, 10, 14.1, 20, 22–24.

- Full exact-revision verification, gates/tests all modules, configurations, supported targets. Architecture, API, security, ownership, provenance, licenses, LOC, naming, memory, parity, performance, packaging audit. Runner limitation does not excuse GUI/actual tests.
- Compare real Blueprint with frozen inventory/reproducible tasks: UX, language, specialized, debugging, navigation/refactor. Every mandatory requirement verified for integral certification. Authorized difference without equivalent may allow explicit limited-scope documentation/distribution, not full parity/canon closure. No 100% label with gaps. Repeat GAS original/port/visual, integrations, networking, independent consumers and OpenRPG victory/defeat, editor, soak and export.
- Distribute reproducible editor/runtime/both packages, features, manifests, checksums, licenses, ABI, supported targets, migration/rollback. Published binaries do not require Rust; no maintenance tools/tests/oracle in game. Inspect contents and execute exports to prove modular independence.
- Publish product/API docs without phase names/internal chronology; retain separate internal evidence. Approve release only exact evidence and matrix without blocking obligations.

**Exit:** chapter 24 comprehensive done definition. No completeness claim while mandatory capability unverified. Real limitations require reproductions and resolution; expressly authorized limited release is not full closure or fake PASS.

### 21.1 Dependencies and progress control

| Responsibility-based delivery | Essential prerequisite | Main exit evidence |
|---|---|---|
| Boundary and constitution | Authorized canon | Toolchain, minimum extension, basic gates/xtask |
| Product design | Viable boundary | Frozen reference, UX catalog and decisions |
| Fundamental editing | Design and minimum model | Gestures/transactions, actual viewport |
| Semantic authoring | Fundamental editing | Model, types, refactor, persistence |
| Compilation | Semantic authoring | IR, Rust source, native build, export and minimal debug |
| General language | Compilation | Executed general catalog |
| GAS port | Pinned original revision/boundary; visual product order respected | Direct port, API, original test guarantees, equivalence |
| GAS integration | General language and direct GAS port | Equivalent Rust and graph authoring through one native implementation |
| RPG integration | Applicable gameplay contracts and general language | Inventory, quest and dialogue ownership and recovery under §6.7 |
| Trees | General language and the bindings each tree needs | Standalone and integrated trees, interruption, atomic scope and restore under §6.8 |
| Spatial queries | Tree task and available native probes | Bounded progress, controlled replay, measured native calls and export under §6.8 |
| Combined integration exit | All four integration rows above and the chapter 21 entry requirements | Existing evidence linked by capability and revision, with unresolved dependent checks left open |
| Debug/specialized | Compiler/source maps/language, GAS inspector availability | Specialized workflows/debugger |
| Developer tools | Stable contracts | API/CLI/MCP, extensibility |
| Full distribution | All above | Complete matrix, consumers and packages |

These are evidence rows within the existing roadmap. They introduce no new phase or tracking system. Delivery order and Cargo dependencies serve different purposes. Prove each capability on its tested revision. A pending query measurement blocks queries and the combined exit. It does not erase valid earlier observations for unrelated tree, inventory or GAS behavior. Rerun the cases whose inputs or dependencies changed. Review cohesive batches twice. Record technical requirements once in the authoritative chapter. No partial implementation or prototype counts as complete.

## 22. Independent product and use-case validation

- **General visual game:** clean project without GAS_Core. Visual class derived from engine class, events, signals, macros, functions, timeline, physics, UI, scene transition, animation state machine and editor tool. Complementary manual code, adverse cases, diagnostics, debug/release export. Confirm that the exported game contains its compiled library and no editor, compiler or workspace component.
- **Code-first GAS_Core game:** clean project with only native runtime. Code/scene config, grants, effects, attributes, scopes, tags, tasks, targeting, cues, networking, lifecycle, custom extensions and receipts. With/without visual editor equivalent result. Clean exit, no sustained growth or visual toolkit dependency.
- **Combined game.** Handwritten Rust and compiled graphs share one implementation, one world and one registration path. Compare results and receipts. Inspect the generated source, debug the correct instances and verify the actual release contents under §5.2.
- **States.** Exercise an actor interrupted during a paid action, a flow tree opening a dialogue, a boss changing behavior and a persistent object. Include an actor-free object without RPG tables. Verify priority, reselection, timer preservation, stale owner rejection, failed entry, every teardown path and a nonmutating save. Reload without duplicated cost, grant, reward or dialogue.
- **Queries.** Exercise multiple agents in real 2D and 3D scenes. Cover line of sight against non-actor obstacles, overlaps, navigation projection, unreachable destinations, unavailable maps, cancellation and late responses. Reproduce outcomes under the controlled replay contract and launch the real exported consumer.
- **OpenRPG.** Preserve the independent reference and its original branches. Use a separate native Rust consumer with the same observable scenarios, maps, dialogue, assets, balance and orchestration. Migrate all executable game logic, including integration and dialogue behavior, to Rust or graphs compiled to Rust. Keep only compatible data. Preserve the gameplay guarantees previously illustrated by external plugins without incorporating their runtime. Exercise victory, defeat, turns, selection, costs, cooldowns, buffs, debuffs, cues, overlays, dialogue, cleanup and reload. Verify import, real editing, gameplay, export and performance. Historical results are reference evidence only.
- **Network:** separate consumers with actual authority/clients, sessions, ownership transfer, reconnection, replay, packet validation, prediction/reconciliation, visibility/faults; verify values/receipts. Single-instance test cannot replace multiprocess.
- **Adversarial:** invalid clipboard/resource, reload, disk failure, stale revision, malformed graph, freed object, incompatible API, invalid wire, canceled task, repeated cleanup, high load, memory leak, missing extension. Executable scenarios, not named after phases.

## 23. Risks, pending decisions, and treatment

| Risk | Decision or gate |
|---|---|
| FFI/native inheritance | Test hook, override, signals, reentry and lifecycle with pinned gdext; Rust language alone not guarantee. |
| Open-ended visual scope | Freeze reference and complete inventory; no convenience parity reduction. |
| Visual priority without model | Minimum command/ID/transaction with UI, not disposable prototype requiring rewrite. |
| Copying Orchestrator | Provenance separation, change review, original behavior specs, no vendoring. |
| Rewriting GAS instead of porting | Source→Rust mapping, exact source revision, original algorithms and test guarantees; deviation blocks. |
| Rust not always faster | Paired benchmarks, separate FFI/core, tails/teardown, raw data. |
| Graph semantics do not map one to one onto Rust or Godot | Specific analysis/lowering, type/contract adapters, no interpreter/VM. |
| Combined package drags editor | Separate artifacts/features and test contents/registration/export/clean execution. |
| Phase naming pollution | Semantic naming check and review of paths/tests/docs/CLI/jobs. |
| Test tooling becomes another product | Chapters 1.3 and 4: thin xtask, standard tools, no testing platform or aesthetic test audits; expand only for actual need. |
| Repeated small verification-fix commits | Cohesive batches, double review, local execution using the same xtask; no weakened policies or concealed failures. |
| Arbitrary external resource/hook | Document atomicity/copy/cancellation/ownership limits, contract tests, no universal isolation promise. |
| Misleading graph performance | Input-to-frame, p95/p99, viewport/density, 100/1,000/10,000 nodes; comparative human tasks, not average FPS alone. |
| Unsafe external graphs/data | Validate before materialize, expansion/size limits, no implicit execution, transactions/trust/permission. |
| Toolchain setup defeats visual authoring | Guided setup (5.3.2). System packages differ between distributions: name what is missing and verify it by use, not by package name. |
| Rust build time makes iteration slow | Record stage times early (13.1.3, 20.3) and act on the slowest measured stage through build structure and caching; never through a second backend or a VM (1.1). |
| Spatial queries diverge on replay | Apply §6.8. Freeze work and ordered external inputs, vary render cadence and compare decisions, candidate IDs, outcomes and completion ticks. Include a changed-input control. |
| Licenses | Preserve applicable own GAS/third-party licenses; no Orchestrator code copying or Epic marks/art; dependency/notice inventory with existing tools and distribution review. |

The selected Rust, gdext and Godot baseline is in §1.1. New targets, revised toolchains, runtime packaging, UI lifecycle, catalog completeness, debugger transport, format compatibility, public facade details and final workload budgets require evidence for the affected scope. The repository is Malinicity/Frameworks. The owner selected Mozilla Public License 2.0 for Frameworks on 2026-12-18. See the root LICENSE. That decision does not relicense third-party material or GAS_Engine. Open questions never waive Rust exclusivity, the direct port, no-copy reference modeling, visual priority, the no-VM rule, engineering policies, naming, GAS equivalence or Blueprint parity.

## 24. Comprehensive definition of done

Product not closed because a window appears, many nodes exist, Rust compiles, an attack works, or CI is green. Required:

- World-class professional UI/UX compared with Blueprint on actual tasks; all critical gestures validated with transactions, errors, cancellation/recovery. Own visual identity, no copied assets.
- General visual programming, typed semantics, deterministic native Rust AOT generation, functions, macros, interfaces, classes, signals, async work, catalogs, persistence, refactoring and specialized graphs satisfy their verified parity requirements. All maintained and generated execution paths meet §§1.1 and 5.2.
- GAS_Core preserves the original source contracts, algorithms, solutions and test guarantees. Verify compatibility and independent equivalence under §§6.4–6.6. Keep unverified differences open and protect the external reference.
- Prove modular independence through the editor without GAS, GAS without the editor, native game authoring, graph-only and combined builds, optional modules and clean distribution. Adapt consumers through public contracts.
- Verify §§6.7–6.8 through the existing chapter 21 integration evidence and chapter 22 consumers. Confirm single ownership, atomic changes, resumable saves, compiled trees and queries, bounded execution, controlled replay and native allocation evidence. A missing capability blocks combined closure.
- All fifteen production policies gated using standard tools/review, thin xtask, practical tests exempt from structural refactor, short semantic names, no phase names in code/artifacts, no weakening tests, reproducible evidence. No production tooling dependency or infrastructure without actual consumer.
- FFI/lifecycle/memory stability, real networks, export, packages, docs, exact catalog, agent API, debugger/profiler. Platform claims only for verified targets.
- Authoring experience proven: iteration budgets met on their fixtures, exported properties persisting in the engine and the 15.1 scenarios built without handwritten code. Coverage by this canon is not evidence of implementation.
- Zero concealed blocking obligations, no partial functionality presented as complete, no universal safety/stability claim beyond tested conditions. Total parity requires verified equivalent for every frozen reference capability; approved difference without equivalent limits public claim. Real blocker documented with reproductions/evidence; cosmetic approval never substitutes result.

## 25. Reference sources

Visual research sources retained from previous plan. Section 2 includes Orchestrator/GAS_Engine commits, Rust/gdext sources and evidence limits. Mutable pages must be checked against pinned version before implementation.

| ID | Reference |
|---|---|
| R1 | Epic, [Blueprint Editor Reference](https://dev.epicgames.com/documentation/en-us/unreal-engine/user-interface-reference-for-the-blueprints-visual-scripting-editor-in-unreal-engine). |
| R2 | Epic, [Blueprint Editor Cheat Sheet](https://dev.epicgames.com/documentation/en-us/unreal-engine/blueprint-editor-cheat-sheet-in-unreal-engine). |
| R3 | Epic, [Graph Editor](https://dev.epicgames.com/documentation/en-us/unreal-engine/graph-editor-for-the-blueprints-visual-scripting-editor-in-unreal-engine). |
| R4 | Epic, [My Blueprint Panel](https://dev.epicgames.com/documentation/en-us/unreal-engine/my-blueprint-panel-in-the-blueprints-visual-scripting-editor-for-unreal-engine). |
| R5 | Epic, [Details Panel](https://dev.epicgames.com/documentation/en-us/unreal-engine/details-panel-in-the-blueprints-visual-scriting-editor-for-unreal-engine). |
| R6 | Epic, [Nodes](https://dev.epicgames.com/documentation/en-us/unreal-engine/nodes-in-unreal-engine). |
| R7 | Epic, [Connecting Nodes](https://dev.epicgames.com/documentation/en-us/unreal-engine/connecting-nodes-in-unreal-engine). |
| R8 | Epic, [Blueprint Best Practices](https://dev.epicgames.com/documentation/en-us/unreal-engine/blueprint-best-practices-in-unreal-engine). |
| R9 | Epic, [Blueprint Debugging Example](https://dev.epicgames.com/documentation/en-us/unreal-engine/blueprint-debugging-example-in-unreal-engine). |
| R10 | Epic, [Functions](https://dev.epicgames.com/documentation/en-us/unreal-engine/functions-in-unreal-engine). |
| R11 | Epic, [Overview of Blueprints Visual Scripting](https://dev.epicgames.com/documentation/en-us/unreal-engine/overview-of-blueprints-visual-scripting-in-unreal-engine). |
| R12 | Epic, [Animation Blueprints](https://dev.epicgames.com/documentation/en-us/unreal-engine/animation-blueprints-in-unreal-engine). |
| R13 | Epic, [Animation State Machines](https://dev.epicgames.com/documentation/en-us/unreal-engine/state-machines-in-unreal-engine) and [Blend Spaces in Animation Blueprints](https://dev.epicgames.com/documentation/en-us/unreal-engine/blend-spaces-in-animation-blueprints-in-unreal-engine). |
| R14 | Epic, [Scripting the Unreal Editor using Blueprints](https://dev.epicgames.com/documentation/en-us/unreal-engine/scripting-the-unreal-editor-using-blueprints). |
| R15 | Epic, [Blueprint Foundations](https://dev.epicgames.com/documentation/en-us/unreal-engine/blueprint-foundations) and [Introduction to Blueprints](https://dev.epicgames.com/documentation/en-us/unreal-engine/introduction-to-blueprints-visual-scripting-in-unreal-engine). |
| R16 | Epic, [Exposing Gameplay Elements to Blueprints](https://dev.epicgames.com/documentation/en-us/unreal-engine/exposing-gameplay-elements-to-blueprints-in-unreal-engine). |
| R17 | Epic, [Blueprint Debugger](https://dev.epicgames.com/documentation/en-us/unreal-engine/blueprint-debugger-in-unreal-engine). |
| R18 | Epic, [Blueprint Graph Bookmarks](https://dev.epicgames.com/documentation/en-us/unreal-engine/working-with-bookmarks-for-blueprint-graphs-in-unreal-engine). |
| R19 | Epic, [UE Diff Tool](https://dev.epicgames.com/documentation/en-us/unreal-engine/ue-diff-tool-in-unreal-engine). |
| R20 | Epic, [Blueprint Editor Menu](https://dev.epicgames.com/documentation/en-us/unreal-engine/menu-for-the-blueprints-visual-scripting-editor-in-unreal-engine). |
| G1 | Godot, [GraphEdit](https://docs.godotengine.org/en/stable/classes/class_graphedit.html). |
| G2 | Godot, [GraphNode](https://docs.godotengine.org/en/latest/classes/class_graphnode.html) (latest reference; verify exact installed version). |
| G3 | Godot, [EditorUndoRedoManager](https://docs.godotengine.org/en/latest/classes/class_editorundoredomanager.html) (latest reference; verify exact version). |
| G4 | Godot, [EditorDebuggerPlugin](https://docs.godotengine.org/en/stable/classes/class_editordebuggerplugin.html). |
| GAS1 | [GAS_Engine repository](https://github.com/Malinicity/Godot_GAS_Engine), [AI contract](https://github.com/Malinicity/Godot_GAS_Engine/blob/main/llms.md) and [verification status](https://github.com/Malinicity/Godot_GAS_Engine/blob/main/documentation/docs/verification-status.md). |
| GAS2 | [OpenRPG consumer](https://github.com/Malinicity/Godot_GAS_Engine/tree/godot-open-rpg_GAS_Engine) and [automated receipt](https://github.com/Malinicity/Godot_GAS_Engine/actions/runs/49363645930). |
| O1 | [Orchestrator, modeling source without copying](https://github.com/CraterCrash/godot-orchestrator/tree/92d72754989e5367a470b29718b46c2d6ed12033). |
| RUST | [gdext](https://github.com/godot-rust/gdext), [book](https://godot-rust.github.io/book/), [Rust Reference](https://doc.rust-lang.org/reference/). |
| XT | [cargo-xtask](https://github.com/matklad/cargo-xtask), [Cargo aliases](https://doc.rust-lang.org/cargo/reference/config.html#alias). |

---

**Scope of this revision.** Canon 5.19 defines the product contract. Its publication certifies no build, port, benchmark or interactive review. Historical observations apply to the cited revisions. Performance targets require the evidence in chapter 20. All unresolved obligations in chapters 21–24 remain in force.
