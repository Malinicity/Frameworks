# Frameworks editor design

Owner decision, 2026-12-15. Iced 0.14.0 selected. Rust-first visual, code-first and hybrid game development in Godot 4.8. This is a design and executable acceptance specification, not a claim of working menus or implemented UI.

## Integration and Rust workflows

One pure Rust graph/application authority. Iced is an editor-only native desktop workspace. Recommended separate executable launched/focused by a thin Godot EditorPlugin, since Iced owns its event loop. Godot remains engine, scene/assets, physics and runtime authority. Iced owns graph session/history; narrow project-scoped Godot services for scene/resource inspection, import, navigation and run/debug. Validate startup, session identity, restart, disconnect, stale requests and clean exit. Godot object access stays on its main thread; no foreign-window embedding, serialized engine pointers, generic RPC platform or second graph authority. Transport chosen after minimal local authenticated integration experiment. Use Iced's wgpu 27 renderer; no independently forced wgpu 31. Iced dependency isolated from exported game. No extra dependency until actual GUI implementation.

Visual authoring uses typed Rust operations and Godot/GAS contracts. Code-first uses ordinary handwritten Rust modules, gdext and GAS_Core. Hybrid uses identical public contracts from generated and manual modules; no overwrite of manual code. Rust has no universal reflection for arbitrary functions/generics: explicitly exposed metadata/signatures and compile-time validation, no arbitrary code-to-graph roundtrip. Native class registration, composition, traits and verified virtual callbacks, not invented Rust inheritance.

Recommended native AOT: typed graph IR -> deterministic Rust -> Cargo/rustc -> game GDExtension with one registration authority. Native game DLL is necessary; Iced, compiler and editor are never distributed with it. Map node/pin to Rust source and PDB; verify native breakpoints, cross-calls, cancellation, exports and error mapping. Previously verified typed GDScript output and no-DLL exports remain intact; old output scope not explicitly retired by owner. Resolve whether to keep standalone GDScript support or retire that requirement before changing compiler; no two compilers by default. Existing GDScript tests are retained, not evidence of native Rust graph compilation.

## Visual system

Apple-level craftsmanship is hierarchy, typography, alignment and precision, not copying Apple's assets. Dark only, graphite/carbon, no blue corporate chrome, gratuitous glass or gradient, gamer styling, giant cards or decorative buttons. Graph is the main work surface. Dark high contrast; semantic pin colors distinct from brand. Tokens proposed, verify contrast on real display.

| Token | Color | Purpose |
|---|---|---|
| Canvas | #151515 | Neutral charcoal |
| Shell | #1C1C1D | Window |
| Panel | #232324 | Docks |
| Raised | #2B2B2C | Menus/inputs |
| Border | #3B3B3D | Thin separators |
| Text | #F2F0EC | Primary |
| Muted | #B5B2AD | Secondary |
| Accent | #D4A86A | Warm champagne, focus |
| Success | #8AB99A | Status |
| Warning | #E1B06F | Warning |
| Danger | #D78480 | Error |

Licensed system-compatible sans, Segoe UI Variable where available, fallback; 12–14 logical px body, 13–15 node title, 16–18 section headings; monospace signatures/code. 4/8 px spacing; 36–44 toolbar, 32–36 tabs, 26–30 tree rows, 28–32 menus/inputs, 4–8 corner radius; accessible 24+ px hit targets. Original consistent line icons, tooltips, keyboard labels, 100–200% DPI. Contrast >=4.5:1 normal text, >=3:1 meaningful nontext; actual tests. No animations delaying actions. Screen-reader support is unverified (Iced issue 552); evaluate real assistive technology, not only keyboard.

## Workspace

At 1920x1080: compact title/project and menu, toolbar, tabs/breadcrumbs; resizable left project/symbol browser ~240–280 px, central flexible canvas, right details inspector ~300–340 px, collapsible bottom diagnostics/source/debug ~180–240 px, thin status bar. Sizes starting values only. Focus mode, layout restore, recent documents, dirty/conflict/stale statuses independent. Toolbar save, undo/redo, validate/compile, profile, run/stop, search, diagnostics and layout. All statuses from actual receipts. Code-first opens manual Rust in configured editor; generated source read-only with navigation, no duplicate Rust IDE.

Canvas: fine major/minor grid; neutral nodes with category glyph and subtle semantic accent, exec chevrons vs data circles, typed labels/defaults, clear spacing and wires, selected path, overlap picker, nested comment frames, reroutes, minimap, zoom LOD, keyboard focus/error/orphan/breakpoint/disabled states. Use cached geometry and viewport culling; preserve offscreen-crossing edges, hit testing and focus. Pointer preview is ephemeral, one commit on valid release; Esc cancels. Iced native text widgets handle IME/clipboard/numeric input. Context menu filters current type/scope. Native accessibility or accessible outline/action list.

## Functional menus

All actions are target contracts, not claimed implementation. One typed command authority for menu, toolbar, shortcut, context and agent. Availability follows session, revision, selected entities, permissions, engine connection, current artifact and actual implementation. Hide or explicitly disable unavailable commands; no active no-op. Text/IME takes priority, editable keymap.

| Menu | Actions | Actual behavior |
|---|---|---|
| File | New, Open, Recent, Save, Save All, Save As, Close, Export, Settings | Validate documents; atomic save, conflict/cancel unchanged; unsaved close prompts; export current artifact only |
| Edit | Undo/Redo, Cut/Copy/Paste, Duplicate, Delete, Select All, Find, Command Palette, Keymap | Revisioned history, clipboard write before cut, dependency preflight/new IDs, protected item refusal |
| Graph | Add Node, Variable/Function/Macro/Signal, Connect/Disconnect, Reroute, Comment, Collapse/Expand, Align/Distribute, Frame Selection/All, Snap, Validate | Contextual typed search, atomic replacement/conversion, layout transaction; camera/snap preferences not semantic edits |
| Refactor | Rename, Find References, Go to Definition, Promote, Change Signature, Replace Node, Extract/Inline | Stable symbols, impact preview, atomic commit, orphan preservation, stale/refused plan unchanged |
| Build | Check, Compile, Debug/Release build, Cancel, Generated Source, Build Settings | Actual approved compiler/Cargo, snapshot/profile identity, mapped diagnostics, late result rejection, no fake success |
| Debug | Run/Stop, Pause/Continue, Step Into/Over/Out, Breakpoints, Watches, Instances, Call Stack, Profiler | Actual current artifact and attached run, real debugger invocation, source map and instance identity |
| View | Project, Inspector, Diagnostics, Search, Source, Debugger, Minimap, Focus Mode, Zoom, Reset Layout, Dark High Contrast | Toggle real panels, persist preferences, focus restoration; no light mode |
| Tools | Godot Scene/Resource Picker, Open in Godot, Catalog Sync, Dependency Inspector, Validate Project, GAS_Core Browser | Narrow real engine service, versioned catalog, disabled on disconnect or missing GAS |
| Help | Documentation, Shortcuts, Report Issue, About, Environment | Real version, commit, API and documentation |

Context menus: empty canvas search/paste/comment; node rename/copy/delete/duplicate/ref/reference/collapse/breakpoint; pin connect/disconnect/promote/split/reset/type docs; wire inspect/disconnect/reroute; frame attach/detach selection/rename/color/select contents. Each command uses same preflight and history. Default shortcuts: Ctrl+N/O/S/W, Ctrl+Z/Shift+Z, Ctrl+X/C/V/D, Delete, Ctrl+F, Ctrl+Shift+P, F2 rename, F12 definition, Shift+F12 references, F frame selection, Home frame all, Esc cancel. Validate OS/IME conflicts, user remaps.

## First functional delivery and acceptance

After design and feasibility, build real create/open, context search/add typed nodes, selection/move, connect/refuse/replace/disconnect, delete, clipboard, undo/redo, save/reopen, inspector and feedback in one vertical. Implemented menus work; unavailable compile/debug actions show why. No demo-only model or placeholder enabled buttons. No GAS port before roadmap; no VM/test platform. Record actual Iced/Godot integration and GUI interaction, screen reader, DPI, contrast and teardown. Use existing canon budgets: 100/1,000 nodes p95 <=16.7ms, 10,000 <=33.3ms, input <=50ms, warm search <=100ms. Preserve strict lint, 450 LOC, architecture and all existing tests. No production implementation or benchmark claim in this document.


## Interactive HTML reference

[Frameworks_Mockup.html](Frameworks_Mockup.html) is the interactive visual reference for the approved graphite/champagne desktop workspace. Download the raw file and open it in a local desktop browser. It is self-contained and needs no server, installation, external font, CDN or JavaScript dependency. This is a design artifact under docs, not production Frameworks code or a new runtime/backend. The native Rust/Iced implementation must reproduce its approved visual hierarchy, proportions, color tokens, control states and interactions; any required deviation needs explicit review. The previous generated image is the aesthetic direction, not a pixel-level implementation or executable evidence.

The reference contains nine main menus, four nested menu groups, 103 unique top-level command IDs, contextual node/pin/wire/frame/canvas actions, actual sample graph edits, history, selection, typed connections, search, inspector, resizable docks, minimap, settings and local document import/export. Compile/build/run/debug, external Godot services and future GAS_Core are explicitly marked prototype previews/simulations or unavailable; no native build or engine execution is claimed. The Rust source preview is illustrative, not a complete semantic lowering. Browser document JSON is prototype data only, not an approved production persistence format. No Iced or Godot dependency is introduced by the HTML.

Visual translation to Iced 0.14.0:

| HTML reference primitive | Native Iced counterpart |
|---|---|
| Solid color surfaces, rounded borders, subtle shadows | Container/Button/TextInput styles, Border, Shadow |
| Resizable column and row panels | PaneGrid, Row, Column, Container |
| Text, icons, inputs, selects, checkboxes, scroll | Text, SVG or vector path icons, TextInput, PickList, Checkbox, Scrollable |
| Popup menus, submenus, contextual dialogs | Custom Widget/Overlay, Stack, keyboard and mouse events |
| Graph grid, curves, nodes, pins, comment frames, minimap | Canvas Path, Frame, Fill, Stroke, Text, explicit transforms and clipping |
| Focus/hover/selection/disabled/breakpoint states | Style catalog and explicit message-driven interaction state |
| Source preview and diagnostics | TextEditor / Scrollable, typed read-only text and rows |

No backdrop blur, unsupported CSS shader/filter, external renderer or browser-only visual effect is required. SVG is a reference drawing mechanism; reproduce its geometry with Iced Canvas or supported SVG widgets. The reference uses regular alpha compositing, flat fills, borders and simple shadows; its Iced reproduction is still subject to actual native implementation and visual comparison. References: [Iced widgets](https://docs.rs/iced/0.14.0/iced/widget/index.html), [Canvas](https://docs.rs/iced/0.14.0/iced/widget/canvas/index.html), [PaneGrid](https://docs.rs/iced/0.14.0/iced/widget/pane_grid/index.html), [container style](https://docs.rs/iced/0.14.0/iced/widget/container/struct.Style.html).

Browser evidence, 2026-12-15: JavaScript syntax check and Chromium interaction checks at 1920x1080 and 1648x928 passed. Opened every main menu and nested group; created nodes; dragged and canceled; replaced/rejected typed links; undo/redo; edited inspector defaults/names; clipboard duplicate/delete; collapse/expand; mock build/debugger; document download and re-open; context menu; pane resize and dark high contrast. No uncaught JavaScript errors in those exercised cases. The test environment disallowed local URL navigation, so the exact file was loaded as page content and browser storage was substituted in the harness; actual native Iced behavior and every possible command sequence remain unverified. This does not change production verification or the required interactive reference acceptance.

## Native editing implementation

The owner approved the interactive HTML reference on 2026-12-15 and imposed the hard hot-path allocation, typed identity and non-duplication mandates in canon chapter 3. The first native workspace is an Iced 0.14 executable with a pure Rust graph, typed node/edge/pin identities and a reversible delta history. Graph links are stored once in their target input slots; data-cycle admission uses reserved scratch storage. Move, connect, disconnect and history do not clone the graph. The reserved session has an explicit node identity/history limit, reported rather than silently evicting state. Structural creation/deletion and rename have explicit resource preparation. A test-only allocator counter measures the public warmed graph edit sequence; it is not a production dependency. Iced's custom graph widget retains per-node and per-edge geometry, rebuilds changed shapes on document revisions, transforms the existing cache for pan/zoom, culls offscreen geometry and uses fixed quad previews during gestures. No text construction or new graph snapshot on pointer motion. Actual driver/framework allocation behavior, large-graph latency and accessibility are not certified; measure on the real workstation. Current implementation is limited to the first editing vertical; persistent documents, multiselection, full menu parity, Godot process bridge, compilation and GAS are not complete. The approved HTML remains the 1:1 visual authority; this code is not claimed visually equivalent until compared. No runtime game dependency on Iced. The previous GDScript and native consumer tests remain mandatory. Dependency resolution and exact lock capture must pass before acceptance. The audit and actual UI comparison obligations remain open.

The first editor CI (49629207481) resolved Iced dependencies successfully but stopped at Rustfmt before Clippy or tests. The exact Cargo-generated lock is now committed; the formatting changes are applied, and studio presentation is split from application state to preserve the 450-line production limit. Neither GUI nor allocation behavior is certified by the failed run.

The corrected revision 48410defccd377d8da697a23685c8d0472153613 passed [the final hosted verification run 49632317613](https://github.com/Malinicity/Frameworks/actions/runs/49632317613): strict lint, eight Rust tests including warmed_edits_do_not_allocate, Godot 4.8 native and emission checks, mapped breakpoint and four independent Windows exports. GUI NOT_RUN. The maintainer's local log for earlier revision 1c91646be4da2d9306de6f44e4ffc9b98b3ace2d independently passed the eight visual tests but failed formatting and large_enum_variant, both addressed in 48410de. This is evidence only for those revisions. Hosted CI is now suspended by owner decision. Validate each subsequent revision locally from RustRover; retain the same checks and interactive acceptance requirements.

## Rejected presentation and replacement work

Local clean revision 31bb306 passed the full verify command on Windows MSVC, Rust 1.100.1 and Godot 4.8 Steam. Eight Rust tests passed, native attach/detach, emission, runtime and mapped breakpoint passed; GUI/export NOT_RUN in that command. The maintainer opened the Iced executable and explicitly rejected the previous presentation: generic buttons, incorrect chrome/panel layout, missing dock tabs and minimap, node geometry unlike the approved HTML. Do not mark editor visual acceptance or 1:1 parity. The HTML remains the sole design reference, including its 39/46/35/38/28px bars, 258/310px sidebars, 250px bottom dock, 20px grid, 150x90 minimap, type colors and content-dependent node bounds. Replacement work uses those metrics, menu/submenu structure, selection and navigation, retained native graph geometry and real inspector/dock projections. Unimplemented commands are explicitly disabled; do not fake generated source, symbols, engine connection, save or debugging to imitate the HTML preview. Missing behaviors (including document persistence, full symbol model, comment frames, resize, shortcuts, complete actions and exact iconography) remain blocking visual acceptance; validate screenshots and real interactions before any claim of equivalence. No independent web renderer or new dependency. No hosted CI.

Local timings for that run: Clippy 26.40s, Cargo test 56.28s, Godot Debug build 38.57s, Godot Release build 64s. New `cargo xtask visual` selects only visual/editor/xtask lint and test plus shared source/format checks, does not initialize Godot or compile its debug/release libraries, and reports NOT_RUN for Godot, GUI and exports. Full verify/export remain unchanged. Measure actual warm timing; no promised duration. The user has not yet verified this replacement revision or its allocation behavior.

The replacement also uses original native vector icons with Iced geometry caches (no SVG dependency or web renderer) and the reference font family Segoe UI on Windows. The new view is not yet locally formatted, compiled or visually compared. All new commands are implementation work pending maintainer verification; no claim of completed visual parity.

## Literal reference alignment

The owner rejected approximation and supplied Frameworks_Mockup(1).html. Its CRLF line endings are the only byte difference from docs/Frameworks_Mockup.html; the normalized HTML is identical. Browser layout measured at 1648×928: title 39, toolbar 46, left 258, right 310, tabs 35, breadcrumbs 38, graph 1070×487, lower splitter 5, dock 250, footer 28. The native replacement aligns those regions, the seven-node/eight-link initial graph, three independent sample documents, 17 typed catalog descriptors, collapsible symbol groups, inspector properties and a clearly marked, uncompiled Rust reference preview. The sample frame is a read-only visual annotation for now, not an editable graph frame. Runtime compilation, native binding, default editing, full menu/context/keyboard/persistence behavior, drag/resize, exact rendering and end-to-end allocation compliance are not certified. The source preview shows the reference example only at the original revision; edited documents show their actual node topology rather than a fabricated compilation. No hosted CI or dependencies were added. Local format, compile, scoped checks and screenshot comparison are required. The user's local 6647805 log demonstrated an editor launch in 8.57 seconds, not a new complete verification receipt.

Rendering cache reconciliation now derives connection occupancy in the existing edge pass, rather than repeatedly scanning the graph per node. Both pin detail levels are warmed at document changes. The zoom readout uses a shared presentation cell and prewarmed digit geometry instead of rebuilding the UI on every wheel event. Inspector target, enabled and breakpoint fields use a single reversible graph property delta; breakpoints are visual authoring metadata, not a functioning debugger. Tests exercise property history and allocation counts and sample document independence. Actual Iced/driver behavior and formatting/Clippy remain unverified until the maintainer runs the scoped local checks. No new dependency, CI or verifier was introduced.

## Owner visual acceptance

On 2026-12-15 the owner explicitly approved the native UI after launching revision `c7f356584fb4716af10bd4082e151c184fc29d50` on Windows with Rust 1.100.1 MSVC, following local Rustfmt. The editor compiled and launched (5.40s reported incremental build). This is owner acceptance of the presentation; the approved UI is now the visual baseline and must not be redesigned without approval. No measured pixel-identical rendering or complete functional parity is claimed. The scoped local verification passed Rustfmt but stopped at Clippy's `map_or_identity` diagnostic in the minimap border helper. The correction uses explicit conditional border color assignment, preserving all rendered values without prohibited unwrap methods or lint exemptions. The same local verification must pass before functional development proceeds; tests and later checks were not reached in the supplied run. The remaining interaction, persistence, compiler, engine integration and performance obligations remain open. Hosted CI remains suspended.

## Local visual verification and contextual authoring

Owner local receipt for e50aba33b5a25e20047056cc26aef199f1b055cd (2026-12-15): Rust 1.100.1 x86_64-pc-windows-msvc, locally formatted working tree, strict scoped Clippy PASS (0.64s), test compilation 1.54s, 11 tests passed, zero failures, including both allocation assertions, and FRAMEWORKS_VISUAL_VERIFY_PASS (Godot, GUI and export NOT_RUN). The approved presentation remains the baseline. This is scoped evidence, not a clean-tree or end-to-end renderer allocation certification.

The contextual authoring change introduces a typed owned single-node clipboard (copy/cut/paste between open graphs), fresh destination identity, duplicate through the same template contract, bidirectional pin dragging with same-node refusal, node/output bulk disconnection with a single reversible delta, and contextual canvas/node/pin/wire actions using the existing menu styling and typed commands. Wire hit testing derives its curve from the renderer's control points, with bounded segment approximation. Right-click opens a context menu; middle or right drag pans. Canvas Add Node selects a location and opens the existing palette. No change to the default approved layout, no dependencies or hosted CI. Clipboard copies only one selected node and does not preserve external incident edges. Explicit clipboard and bulk disconnection commands prepare owned data; pointer motion does not create these deltas. Tests cover cross-document copy, refusal, bulk undo/redo and warmed history allocation counts. Local compilation, lint, GUI interactions and these new tests remain unverified. Multi-selection, group clipboard, keyboard focus/shortcuts, frame editing, persistence, panel resizing, semantic compilation and complete mockup functional parity remain open.
