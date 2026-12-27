# Frameworks editor design

Owner decision, 2026-12-15. Iced 0.14.0 selected. Rust-first visual, code-first and hybrid game development in Godot 4.8. This is a design and executable acceptance specification, not a claim of working menus or implemented UI.

## Current status (2026-12-23)

The dated sections below are kept as written. Changes on top of them, read from the code; what was and was not checked is recorded in [Editor_Retest.md](Editor_Retest.md).

- A start opens the Project Browser (the welcome hub, drawn as [Windows, dialogs and forms](#windows-dialogs-and-forms) says since 2026-12-25). It goes on to a project by itself when a project file was named at launch (asking for trust if the folder has none) or reopening the last project is on (in Safe Mode without a grant). Home offers New Project (2D or 3D), Open Project, Import Godot Project, recent projects (filter, Open, Pin, Remove, and Locate for a missing one), Resume Workspace when there is something to return to, Open Startup Project when a startup project is known and not reopened, the reopen preference and the authoring environment check. Preferences is a gear button. The hub has no menu bar, contrast button, tagline, Open Document, Open Folder or Blank Document; the last three stay in the File menu of the Workspace (Open Document, Open Folder, New Document), and Dark High Contrast in Preferences and View.
- An existing Godot project is taken in without changing its original files. With documents and no `.fwks`, Upgrade writes the project file. With neither, the project is reviewed first and Adopt writes the project file, a first document and a migration report; generated Rust skeletons carry no migrated behavior. A project is run only once trusted, and Safe Mode opens it without that.
- State trees and spatial queries are authored in the document, created from the Explorer and edited in the State Tree and Query tabs of the dock, and compiled to Rust ([States ADR](States_Core_Design_ADR.md)). Document schemas now go up to 14; 11 to 13 add the dialogue trade act and this content on top of the schemas the ADRs below describe, and 14 the dialogue branch and the tag condition.
- A dialogue is authored in the Dialogue tab, one card per beat. A new beat is led into by the one before it when that one ended the conversation; answers and branches name their own ways out. What is written in a field of a panel is applied when its author goes on to something else, without Enter; Escape takes it back. `+  Branch` adds a beat that goes to its `True` or `False` beat (or `end`) by one condition picked under `If` (item, quest, attribute or tag held), and asks the player nothing. An answer's `Shown if` and `Usable if` take the same conditions. A condition reads the game as it stood when the turn began: actions of a turn run after it, so a line must lie between an action and a condition that depends on it. Branches and actions that lead back to themselves without a line, an answer or a wait are refused.
- While a game runs, the wires and nodes it has passed through stay lit until the run ends, brighter where it has just passed and held while it is stopped. The fade preference (Off, 1, 3 or 10 s) sets how long the brighter part lasts; Off shows nothing.
- Wires are drawn as right-angle routes with rounded corners, not as the curves of the first canvas.
- Rust only: the engine's scripting and expression classes are not offered, and a document that takes one is refused (FC0034). "Overridable by scripts" is retired (FC0024); only the toggle that turns it off remains. Old documents still open.
- The project catalog is read only on an explicit refresh. A build checks extension members against the stored catalog and does not start Godot for that.
- Resource Tools keep a private intent record and a per-project write lock, and recover when the project is admitted. A pending or conflicting batch blocks Apply, Undo, Redo, migration, install, import, Run and Export, and is shown in Output. An unrecognised addon folder can be set aside to a backup after its inventory is shown.
- A preview is bound to the bytes it read. Results are reopened and checked.
- Moves rewrite no reference. A move is refused when another file names the file, or when a file that could name it cannot be checked (binary `.res`/`.scn`, and containers as described in the [README](../README.md)).
- There is no spatial or 2D scene editor; scenes are authored in Godot.

## Integration and Rust workflows

One pure Rust graph/application authority. Iced is an editor-only native desktop workspace. A standalone executable that owns its event loop and starts Godot headless for each operation; there is no EditorPlugin. Godot remains engine, scene/assets, physics and runtime authority. Iced owns graph session/history; narrow project-scoped Godot services for scene/resource inspection, import, navigation and run/debug. Validate startup, session identity, restart, disconnect, stale requests and clean exit. Godot object access stays on its main thread; no foreign-window embedding, serialized engine pointers, generic RPC platform or second graph authority. Transport chosen after minimal local authenticated integration experiment. Use Iced's wgpu 27 renderer; no independently forced wgpu 31. Iced dependency isolated from exported game. No extra dependency until actual GUI implementation.

Visual authoring uses typed Rust operations and Godot/GAS contracts. Code-first uses ordinary handwritten Rust modules, gdext and GAS_Core. Hybrid uses identical public contracts from generated and manual modules; no overwrite of manual code. In a game with documents the manual modules are the project's `rust_modules` folder, built into the game library ([native-boundary.md](native-boundary.md#handwritten-modules-of-a-game)); the Explorer lists them under Rust Modules and the editor does not edit them. Rust has no universal reflection for arbitrary functions/generics: explicitly exposed metadata/signatures and compile-time validation, no arbitrary code-to-graph roundtrip. Native class registration, composition, traits and verified virtual callbacks, not invented Rust inheritance.

The AOT compiler has one backend, native Rust (canon 1.1): typed graph IR -> deterministic Rust -> Cargo/rustc -> game GDExtension with one registration authority. Native game DLL is necessary; Iced, compiler and editor are never distributed with it. Map node/pin to Rust source and PDB; verify native breakpoints, cross-calls, cancellation, exports and error mapping. The GDScript emission and the no-DLL export checks of the earlier native boundary experiments were removed from the repository under the Rust-only ruling; their record in [native-boundary.md](native-boundary.md) is history. Semantic decisions for the compiler are recorded in [Compiler_Semantics_ADR.md](Compiler_Semantics_ADR.md).

## Visual system

Apple-level craftsmanship is hierarchy, typography, alignment and precision, not copying Apple's assets. Dark only, graphite/carbon, no blue corporate chrome, gratuitous glass or gradient, gamer styling, giant cards or decorative buttons. Graph is the main work surface. Dark high contrast; semantic pin colors distinct from brand. Tokens proposed, verify contrast on real display.

| Token | Color | Purpose |
|---|---|---|
| Canvas | #111111 | Neutral charcoal |
| Shell | #1C1C1D | Window |
| Panel | #242425 | Docks |
| Raised | #343436 | What can be pressed |
| Control | #2C2C2E | Menus and inputs |
| Border | #4E4E51 | Thin separators |
| Selected | #48484E | What is chosen lies on it |
| Text | #D6D4D0 | Primary, a soft white |
| Muted | #B8B5B0 | Secondary |
| Accent | #E4E4E9 | Silver: focus and what is chosen |
| Success | #8AB99A | Status |
| Warning | #E0B270 | Warning, and nothing else |
| Danger | #D78480 | Error |
| Text pins | #D670C4 | String values |

The sans serif and monospace families the system offers; 12–14 logical px body, 13–15 node title, 16–18 section headings; monospace signatures/code. 4/8 px spacing; 36–44 toolbar, 32–36 tabs, 26–30 tree rows, 28–32 menus/inputs, 4–8 corner radius; accessible 24+ px hit targets. Original consistent line icons, tooltips, keyboard labels, 100–200% DPI. Contrast >=4.5:1 normal text, >=3:1 meaningful nontext; actual tests. No animations delaying actions. Iced publishes no accessibility tree (Iced issue 552), so the editor attaches AccessKit itself; evaluate real assistive technology, not only keyboard.

## Windows, dialogs and forms

Owner decision, 2026-12-25. This is the identity of every Frameworks window and popup, and of new ones; [Frameworks_Dialogs_Mockup.html](Frameworks_Dialogs_Mockup.html) is its approved picture. The shapes follow Unreal's Project Browser, Convert Project, Asset Report, Restore Packages and Editor Preferences. Colors and labels stay Frameworks'.

One frame draws every dialog ([`view/frame.rs`](../crates/editor/src/studio/view/frame.rs)); no window builds its own.

- A title bar with the centered title and, on the right, a close button that does what Cancel or Close does. There is none where leaving discards something or no answer exists.
- The content, then one bar at the foot. Links and what discards or removes stand on its left. On the right the safe answer comes first and is the accented one, then the others, then Cancel, Close or Back last.
- The keyboard never starts on an answer that discards or overwrites when the other choice is to do nothing.
- Three widths: 640 for a question or a short form, 900 for a report, a tree or two columns, the whole window for two graphs side by side.
- A dialog stands over a veil, and what is behind it takes no pointer or key.
- A form groups its fields under category bars, each field a name on the left and its value on the right. Preferences has its sections listed on the left and keeps its size from one section to another.

The visual editor follows the same identity (owner, 2026-12-25). Inspector and panel sections are category bars; the groups of the Explorer are category bars that open and close. The button that takes a panel forward (Apply, Compile) is the accented one. Menus, context menus, the node search and the list a dragged wire offers stay dark lists, as Unreal draws them; the list is headed by a category bar. The layout of the workspace does not change, and the bottom tabs stay docked below.

What can be pressed shows it before the pointer is over it (owner, 2026-12-26): words that are a tab, a list row or a small button have a body, with a border and a shadow (`theme::raised`, and `theme::tab` for the tabs of the dock, the inspector and the graphs); the chosen one is accented, and what cannot be pressed has no body. The scene tree is a sunken list under a category bar, with an icon on each node. The bottom tabs stay on one line that scrolls sideways (owner, 2026-12-26): the wheel moves it whichever way it is turned and the tab of the open panel is brought into view (`strip`). Menus, icon-only toolbar buttons and the lists of the dialogs stay as they were.

What stands together is one size (owner, 2026-12-26), everywhere in Frameworks: a group of buttons takes equal cells (`uniform`, as Unreal's `SUniformWrapPanel`: the widest sets the cell and the rows are kept even), the rows of a list or a tree start and end together with the indentation inside the row (what acts on the chosen row lies over it, so no room is kept for it beside the others), and parallel columns share the width or keep a fixed proportion. The names of the menu bar take the width of the longest. The toolbar buttons that carry words, and the buttons at the foot of any dialog, are at least 96 wide.

The standard palette sets its layers further apart (owner, 2026-12-26), after Unreal's `FStyleColors`: the canvas, the wells and the lines between panels are darker than the panels; what can be pressed, its outline and what is chosen are lighter, and a button lightens under the pointer.

Silver replaces amber everywhere (owner, 2026-12-26; blue was tried and refused): the accent is `#E4E4E9`, white in Dark High Contrast, and what is chosen lies on neutral grey. The text is a soft white, `#D6D4D0`, short of pure white and lighter than Unreal's `Foreground` `#C0C0C0`; High Contrast keeps pure white. Amber remains only where it says warning, as Unreal's `Warning` does and the canon's amber wire validation asks; String pins are magenta, as Blueprint's. Words on a light fill (the bands of a node) take a dark ink, and the selected text of a field lies on the color of what is chosen. Where the accent no longer says something by its hue, size, weight or a rim says it: the chosen timeline key, the values that differ in a comparison, the dots on a running wire. The row of a menu or popup under the pointer lights.

Every node of every graph (owner, 2026-12-26) casts a soft shadow, has a header that fades from light to dark with a gloss above, and a body that lets 7% of what is behind through, so a wire under it only hints at itself; High Contrast bodies are opaque. Pins stay astride the border. Under the pointer a node lights its edge; the selected one takes a brighter 2 px edge and a glow, as Unreal's `ShadowSelected` does. The edge under the pointer is ours: it was not confirmed in Unreal.

The header (owner, 2026-12-25): the cube is the window's icon in the system title bar, followed by the name `Frameworks`. The menu bar starts with the menus at its left edge, with no brand, project name or label on it. The toolbar names the engine `Engine: Off` or `Engine: On`, with `Engine: Starting` while a run is built and `Engine: Paused` while the debugger holds it. The status bar names neither the target engine nor the toolkit; Help › About Frameworks… keeps the version line.

On Linux the window has no frame of the desktop's, which not every desktop draws: the application draws this title bar itself, with the cube, the name `Frameworks` and the buttons that minimize, maximize and close the window, and the bar and the window's edges move and resize it (owner, 2026-12-27). The installer and uninstaller windows have the same bar.

The start window is the Project Browser. A sidebar holds Recent Projects, New Project, Import Godot Project, the startup project and the authoring environment. Recent projects are tiles: the project's initial, its state and its details. A click selects a tile, a double click or Open opens it, and Open, Pin or Unpin, Remove and Locate are in the menu of the tile (right click, or its `⋯` button, which the keyboard reaches). New Project is a page: template cards, what the chosen one is, then location, name, Create and Cancel along the bottom. Every other step (Inspecting, Trust, Upgrade, Review, Repair, recovery) is a dialog over the browser.

## Workspace

At 1920x1080: the menu bar, toolbar, tabs/breadcrumbs; resizable left project/symbol browser ~240–280 px, central flexible canvas, right details inspector ~300–340 px, collapsible bottom diagnostics/source/debug ~180–240 px, thin status bar. Sizes starting values only. Focus mode, layout restore, recent documents, dirty/conflict/stale statuses independent. Toolbar save, undo/redo, validate/compile, profile, run/stop, search, diagnostics and layout. All statuses from actual receipts. Code-first opens manual Rust in configured editor; generated source read-only with navigation, no duplicate Rust IDE.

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
| Tools | Godot Scene/Resource Picker, Run Tool, Tool History, Catalog Sync, Dependency Inspector, Validate Project, GAS_Core Browser | Narrow real engine service, versioned catalog, disabled with its reason when the engine, trust or a build is missing |
| Help | Documentation, Shortcuts, Report Issue, About, Environment | Real version, commit, API and documentation |

Context menus: empty canvas search/paste/comment; node rename/copy/delete/duplicate/ref/reference/collapse/breakpoint; pin connect/disconnect/promote/split/reset/type docs; wire inspect/disconnect/reroute; frame attach/detach selection/rename/color/select contents. Each command uses same preflight and history. Default shortcuts: Ctrl+N/O/S/W, Ctrl+Z/Shift+Z, Ctrl+X/C/V/D, Delete, Ctrl+F, Ctrl+Shift+P, F2 rename, F12 definition, Shift+F12 references, F frame selection, Home frame all, Esc cancel. Validate OS/IME conflicts, user remaps.

## First functional delivery and acceptance

After design and feasibility, build real create/open, context search/add typed nodes, selection/move, connect/refuse/replace/disconnect, delete, clipboard, undo/redo, save/reopen, inspector and feedback in one vertical. Implemented menus work; unavailable compile/debug actions show why. No demo-only model or placeholder enabled buttons. No GAS port before roadmap; no VM/test platform. Record actual Iced/Godot integration and GUI interaction, screen reader, DPI, contrast and teardown. Use existing canon budgets: 100/1,000 nodes p95 <=16.7ms, 10,000 <=33.3ms, input <=50ms, warm search <=100ms. Preserve strict lint, 450 LOC, architecture and all existing tests. No production implementation or benchmark claim in this document.


## Interactive HTML reference

[Frameworks_Mockup.html](Frameworks_Mockup.html) is the interactive visual reference for the approved graphite desktop workspace; its champagne accent has since given way to silver (owner, 2026-12-26). Download the raw file and open it in a local desktop browser. It is self-contained and needs no server, installation, external font, CDN or JavaScript dependency. This is a design artifact under docs, not production Frameworks code or a new runtime/backend. The native Rust/Iced implementation must reproduce its approved visual hierarchy, proportions, color tokens, control states and interactions; any required deviation needs explicit review. The previous generated image is the aesthetic direction, not a pixel-level implementation or executable evidence.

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

The owner approved the interactive HTML reference on 2026-12-15 and imposed the hard hot-path allocation, typed identity and non-duplication mandates in canon chapter 3. The first native workspace is an Iced 0.14 executable with a pure Rust graph, typed node/edge/pin identities and a reversible delta history. Graph links are stored once in their target input slots; data-cycle admission uses reserved scratch storage. Move, connect, disconnect and history do not clone the graph. The reserved session has an explicit node identity/history limit, reported rather than silently evicting state. Structural creation/deletion and rename have explicit resource preparation. A test-only allocator counter measures the public warmed graph edit sequence; it is not a production dependency. Iced's custom graph widget retains per-node and per-edge geometry, rebuilds changed shapes on document revisions, transforms the existing cache for pan/zoom, culls offscreen geometry and uses fixed quad previews during gestures. No text construction or new graph snapshot on pointer motion. Actual driver/framework allocation behavior, large-graph latency and accessibility are not certified; measure on the real workstation. Current implementation is limited to the first editing vertical; persistent documents, multiselection, full menu parity, Godot process bridge, compilation and GAS are not complete. The approved HTML remains the 1:1 visual authority; this code is not claimed visually equivalent until compared. No runtime game dependency on Iced. The guarantees of the earlier consumer tests are now held by Rust cases and the exported sample game (canon 1.1); no script consumer remains. Dependency resolution and exact lock capture must pass before acceptance. The audit and actual UI comparison obligations remain open.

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

## Grouped editing

Local receipt 11702b350b5f6e9d366a6fead5d4c3b97ebe4df3: Windows MSVC Rust 1.100.1, formatted working tree, full workspace Clippy PASS, scoped Clippy PASS (0.23s), incremental test compilation 1.64s, 15 tests PASS and FRAMEWORKS_VISUAL_VERIFY_PASS. Native runtime, GUI interaction and export checks were NOT_RUN in this receipt.

The new implementation uses one reserved, sorted selection of node identities, Ctrl/Shift click and marquee selection, group frame/drag, copy/cut/paste/duplicate across documents, group delete/disconnect and alignment/distribution using actual node bounds. The clipboard captures the induced subgraph of an admitted graph, preserving internal links and relative positions while excluding external edges. Paste checks capacity and coordinate/edge-ID overflow before publication, remaps fresh node/edge identities, and records one reversible presence delta. Group movement preflights unique live IDs and records one owned position delta; single-node movement retains the existing allocation-free admission path. Undo/redo shares the same delta application helpers for individual and grouped operations. Pointer movement performs no intentional allocation for selection, position deltas or previews; explicit group commit and clipboard capture prepare owned storage at the discrete command boundary. New tests cover induced subgraph copy, refusal atomicity, group deletion/disconnection, warmed group history allocations and alignment/distribution. End-to-end Iced/wgpu allocations remain uncertified. The approved initial UI and HTML reference remain unchanged except the selection count now reflects actual selected nodes. No hosted CI, dependency or verifier changes. New code requires local format, lint, tests and GUI acceptance. Keyboard shortcut routing and focus, editable frames, resize, persistence, full authoring semantics and remaining menu actions are still open.

## Keyboard navigation and editable comment frames

Local receipt a9db716fb264777b4d12dc4a4f63359acabab204: Rustfmt PASS, strict scoped Clippy PASS (0.65s), incremental test compilation 1.90s, 20 tests PASS, FRAMEWORKS_VISUAL_VERIFY_PASS. Godot, GUI and export NOT_RUN. The new change introduces focus-aware canvas shortcuts, native focus traversal, graph tab cycling, keyboard movement, and document-owned comment frames with stable identity, validated geometry, member identities and reversible add, rename, delete, movement and resize. Moving a frame moves its live member nodes in one transaction; resizing does not move members; deleting a frame preserves nodes. The reference frame is now model-backed and retains its original bounds and title. Comment is a layout catalog entry, not an executable node kind. New tests cover shortcut routing and frame history, atomic refusal and warmed undo/redo allocation measurements. New code still requires local formatting, compilation, lint, tests and interactive validation. Frame clipboard, nesting, complete keyboard menu traversal, panel resizing, persistence, semantic compilation and renderer allocation certification remain open. No hosted CI or dependency changes.

## Local verification and IDE environment

Owner receipt 48fa5d24014bc3af75ce8b3ba3f6e22e3dd5b3af (2026-12-16): scoped Rustfmt and Clippy PASS, 24 tests PASS (including shortcut routing and three frame tests), FRAMEWORKS_VISUAL_VERIFY_PASS, native editor launch (4.67s incremental compilation), full workspace Clippy PASS (22.66s), Godot 4.8.stable.steam.6b1d9928d detected by xtask. Direct RustRover Rebuild failed in gdext api-custom build scripts because GDRUST_GODOT_BIN was absent from the IDE environment. Configure the user environment as documented in README; the native runner now honors the same absolute variable without rewriting its spelling. No version, dependency, CI, or UI changes. IDE rebuild and new runner resolution require local confirmation; native runtime and exports were not rerun.

## Explicit frame membership

The owner confirmed that the RustRover Rebuild completed with exit code 0 after configuring GDRUST_GODOT_BIN. This is an IDE build receipt, not a new runtime/export or GUI certification.

Frame context actions now explicitly attach or detach the existing node selection, select live contents, or target the frame itself for rename, framing and deletion. Right-click a frame header while nodes are selected to edit membership without losing selection. Membership is independent of geometry; a node may belong to multiple frames under the existing frame model. Changes use one reversible membership delta, validate ordered live IDs and revision, and preserve temporarily absent member identities for history. No allocation is intended during warmed membership undo/redo; a regression test covers this and stale/duplicate/no-change refusals and movement after detachment. New code requires local Rustfmt, strict lint, tests and actual interaction validation. Frame clipboard, nesting, dock resizing, full keyboard menus, persistence, compilation and renderer allocation certification remain open.

## Popup dismissal and window title

Owner receipt for 3cfa242efc21681bfecc5e1493518777e6ef79ee: locally formatted tree, scoped verification PASS (25 tests), workspace strict Clippy PASS, native Iced editor launch. Godot runtime and export NOT_RUN. Owner reported menus remaining open after outside clicks in the native editor.

The popup layer now has an explicit transparent dismissal surface over the workspace and footer, with actual menu panels made opaque to mouse presses. The titlebar dismisses on unused space without disabling main menu switching; window focus loss also dismisses the popup. The native operating system window title text is empty while the window decorations, inner project header and original menu geometry remain unchanged. Outside presses are dismissal-only, not simultaneous underlying graph edits. Added a state-level regression test for menu switching, nested dismissal, context dismissal and unchanged document revision. Real mouse routing, disabled entries, keyboard, layout and focus behavior require native GUI regression testing; no new dependency or CI.

## Forensic remediation after the native editor audit

Baseline: 9acc5b58837995045291262e120a09083af47b87, audit in docs/Editor_Audit.md, original evidence preserved. Reference-first rule added to the canon by owner instruction. Orchestrator reference inspected at 311b31080523172f09e7e12b0a2957a994cfe9a0: src/editor/graph/graph_panel.cpp (model-first clipboard, graph-space paste coordinates, frame attachments), src/editor/script_editor_view.cpp (error panel), src/editor/editor.cpp (bounded text and ellipsis), src/editor/script_components_container.h (scrollable components), src/editor/graph/graph_connection_line_style.h (one geometry contract). Unreal public reference: SNodePanel (graph/panel coordinates, paste location, zoom-dependent LOD), SGraphPanel::OnPaint (culling), SGraphNodeComment and Slate clipping/invalidation. These are behavior/architecture references, not copied implementations. The inspected Orchestrator revision is a comparative research snapshot, not a change to the canon's pinned parity baseline. Neither engine uses Iced's staging belt; their architecture cannot prove the native GPU fault.

Remediation candidate: remove redundant opaque conversion (Q01); clamp frame size minima (F01); scroll references (U01); explicit typed name error and persistent status display (U02); measured display-only title ellipsis (U03); one text paragraph per readout instead of submitting the same glyph cache twice at different transforms (Z01); checked cascading keyboard paste while preserving explicit context position (C01). For R01–R03, keep stable canvas child slots on panel changes, share Iced cache group/atlas, remove eager offscreen and dual-LOD generation during sync, and eliminate duplicate zoom cache submission. Iced 0.14.0 wgpu/src/text.rs keys uploads by cache identity and updates transformation, while wgpu/src/lib.rs owns staging-belt finish/submit/recall. This establishes an invalid visual cache reuse pattern and a memory risk; it does not establish the root cause of the native staging-buffer panic. No validation flags, backend or dependencies changed. Native replay with the original Vulkan backend, 100 explorer toggles, 100 zoom sequences and three 10k mixed runs with clean teardown is mandatory. All new code remains unverified until local formatting, strict gates and native retests. Acceptance remains HOLD; persistence, residual matrix, measured performance and recovery remain open.

## Native remediation continuation

Owner-provided verification of e52c5de7058f8f929620921eec90a18828b867d4: Rustfmt, scoped visual gate, all 36 tests, workspace Clippy with warnings denied and locked editor build PASS; native Godot tests and export NOT_RUN. See [Editor_Retest.md](Editor_Retest.md) for recovered evidence and the current acceptance ledger.

The follow-up fixes a presentation/input mismatch rather than changing domain semantics. Node and pin targeting now resolves a single reverse-painter-order hit; within that node the closest pin wins. Context wire targeting chooses the closest sampled curve with stable reverse EdgeId tie-breaking. Coincident draw-order groups retain their suppressed member identities for selection outlines; the graph, selection, transaction history and editable identities are not deduplicated. The dock's scroll callback carries the current dock and graph identity, and a context switch resets both widget scroll and the virtual window. Reference columns share available width. These changes retain the preceding cache and viewport optimizations.

Reference-first research: Orchestrator at 311b31080523172f09e7e12b0a2957a994cfe9a0, src/editor/graph/graph_panel.h (GraphEdit subclass and input/output hot zones), src/editor/graph/graph_connection_line_style.h (one line geometry contract), src/editor/script_components_container.h (scrollable presentation); Godot GraphEdit public get_closest_connection_at_point; Unreal public SNodePanel/SGraphPanel, FGraphSplineOverlapResult (squared distance), SListView and STableViewBase (row generation and clipping). Iced 0.14 widget scrollable and runtime widget operation source confirms explicit IDs, viewport callbacks and scroll_to. Public Unreal API documentation observed for 5.8/5.9 is not a claim of direct source inspection or 5.9 interaction parity. Original Rust implementation; no third-party code reused, no dependency, backend, UI identity or CI changes.

Decisions: exact-distance wire ties resolve to the last painted identity; a stack outline means at least one selected member, not that every identity in the stack is selected. Clicking still resolves the top identity. A dedicated overlap picker remains a future parity obligation. Dock/graph switches intentionally start at the top, rather than restoring a stale offset. Native replay of overlapping nodes/wires, reference scroll, long titles and stress remains mandatory on the amended tree; no claim of pixel-identical alpha compositing or GPU root-cause closure.

## ADR: visual document persistence

Status: accepted 2026-12-16, before the first production save. Scope: authoring documents of the visual editor. It does not define generated code, runtime formats or GAS_Core data.

### Context

Canon 12.4–12.6 requires a declarative, Git-readable format with canonical order, persistent identities, explicit versioning, bounded parsing, safe single-file replacement and recovery. No serialization crate is admitted in the workspace and dependencies are frozen.

### References

- Godot persists graphs as text resources with a format number in the header and saves through a temporary file followed by a rename. Orchestrator (`92d7275`) stores scripts as Godot resources with its own format version and keeps node positions on the nodes.
- Unreal Blueprint stores a binary `.uasset` per asset (one asset owns several graphs), tracks dirty state per package, autosaves outside the asset path and offers restore after an abnormal exit. Source-level behavior was not inspected (repository inaccessible from this host); only the public product behavior is used.
- Applied principles: one asset owns its graphs; dirty is per asset; recovery copies never replace the asset by themselves. Not adopted: binary storage (not reviewable in Git) and Godot resource syntax (couples authoring data to the engine, against NO-ENGINE-DOMAIN).

### Candidates

| Candidate | Outcome |
|---|---|
| JSON | Needs a general parser (new dependency or a large hand-written one); nested diffs are noisier. Rejected. |
| `.tres` | Couples the domain to Godot syntax and loader semantics. Rejected. |
| Binary | Not Git-readable. Rejected. |
| One record per line, fixed grammar | Stable diffs, bounded single-pass parsing, no nesting, no dependency. Accepted. |

### Decision

- **Unit:** one `.fwdoc` file is one document. A document owns its persistent identity and an ordered list of named graphs. One file means one atomic replacement; no multi-file transaction is introduced.
- **Encoding:** UTF-8, LF on write, LF or CRLF on read. Text values are double-quoted with `\"`, `\\`, `\n`, `\r`, `\t` and `\u{hex}` escapes.
- **Versions:** the first line is `frameworks-document <schema>` and the second `catalog core <version>`. Schema and catalog versions evolve independently. Catalog 1 exists, with schemas 1, 2 and 3. Schema 2 adds exactly one line after `document`: `graphs next=<N>`, the graph identity counter. A document whose counter equals its highest graph identity plus one is written as schema 1, byte for byte as before; schema 2 is used only when a deleted graph would otherwise let its identity be issued again. Schema 3 adds the symbol counter, the declarations and the typed node kinds; it is used only when the document holds or has held a declaration, or contains a node kind that schemas 1 and 2 do not know.
- **Identity:** `document` carries a random 128-bit identity created once. Graph, node, edge and frame identities are integers that are never derived from names or coordinates and never reused: each graph stores its allocation counters, so holes left by deletions survive a round trip.
- **Order:** graphs in document order; nodes, edges, placements and frames by ascending identity. The same content always serializes to the same bytes.
- **Semantic and layout data are separate sections** of each graph. Moving a node changes one `place` line and no semantic line.
- **Personal state is not stored:** selection, camera, open tabs, panel layout and clipboard never reach the file and never make a document dirty.
- **History is not stored.** Each open document owns one ordered history that covers node edits of all its graphs and graph creation, renaming, duplication and deletion; Undo takes the newest step and brings the affected graph forward. Save and Save As keep the in-memory history; Open, Recover and Revert to Saved start an empty one. Frame members that only history can restore are written without those members.
- **Catalog dependency:** kinds, pins and targets are written as stable lowercase names mapped explicitly to domain enums.

```text
frameworks-document 1
catalog core 1
document 5e0c2a9b7d1f43e8a6b4c3d2e1f00917
graph 0 "Event Graph"
counters nodes=4 edges=2 frames=1
node 0 damage character
node 1 health character
node 3 set-health character disabled breakpoint "Apply damage"
edge 2 0.next -> 3.enter
layout
place 0 34 115
place 1 62 265
place 3 493 112
frame 0 15 62 1135 365 "Damage handling" 0 1 3
end graph
end document
```

### Admission and compatibility

- Bounds are checked before allocation: 32 MiB per file, 256 KiB per line, 64 graphs, and per graph the editor's identity capacity for nodes and frames. Duplicate or out-of-order identities, counters below a stored identity, invalid pins, dangling endpoints, type mismatches, data cycles, a second link on an execution output and missing terminators reject the whole file.
- Parsing builds a separate candidate. The workspace changes only after the candidate is complete and valid; a failed open leaves every open document, selection and history as it was.
- A newer schema or catalog, and any record or name this version does not know, rejects the file with a line-numbered diagnostic. The file is not opened, so it cannot be rewritten without the unknown data.
- Migration policy: all schemas are read by one decoder into the same snapshot type and opening never writes. Replacing a file with a newer schema requires explicit confirmation; before the replacement, the current bytes are written and verified as `<name>.v<schema>.bak` (numbered if that name holds something else). Declining leaves the file untouched and the document dirty.

### Dirty state

Every recorded history entry receives a session-unique token; a graph's content token is the token of the entry under the history cursor. Saving records the tokens of the snapshot that was written. Undo back to the saved entry is clean again, and edits made while a save is in flight stay dirty. The guarantee is one-directional: equal tokens imply equal content, while reaching the same content through different edits is reported as modified.

### Publication and recovery

- Save serializes a snapshot, writes it to a new staging file in the destination directory, syncs and re-reads it, revalidates the destination against the expected base (absent, or the length and hash that were loaded or last written) and publishes with a no-clobber link for new files or a replacing rename for existing ones. The original is never deleted first.
- Guarantees: a failed publication leaves the previous file intact. An overwrite exchanges the staged file and the destination in one step and then checks that what came out is the base it read, putting it back otherwise; a confirmation to replace a file covers only the content that was observed when it was asked. Hard-link aliases of an open file are recognized when opening. Each background operation has its own identity, so a lost or late completion cannot be attributed to another one. Not guaranteed: a program that keeps the old file open and writes into it after the comparison writes into the file that was replaced; a filesystem without the exchange (FAT and the like) is refused; durability of the directory entry across power loss.
- Paths are canonicalized (symbolic links resolved, case kept, as Linux file names are case-sensitive) before comparison and before the project-root check. Locations outside the root need explicit confirmation.
- Recovery drafts live in the per-user state directory, never next to the document. A draft holds the path, the base it started from and a checksummed snapshot, is rewritten on a debounce while the document is dirty and is removed only after a verified save or an explicit discard. Recovering first claims the draft by renaming it and verifying its content, so two editors cannot restore the same one; discarding removes only the content that was listed. Recovering opens a new dirty session; if the file changed since the draft's base, the recovered session is unbound from the path so both versions are kept.

## ADR: semantic declarations

Status: accepted 2026-12-16. Scope: variables, functions, signatures and their use from graphs, as authoring data.

### Context

Frameworks is Rust-first and compiles ahead of time (NO-RUNTIME-VM, ratified by the owner on 2026-12-16). Declarations therefore exist to give a future compiler typed, statically resolvable input. They are not an execution model: there is no bytecode, no graph interpreter, no generic dispatcher of visual instructions and no traversal of nodes during gameplay. A future IR and CFG are compilation artifacts only. No part of the compiler is implemented or scaffolded here.

### References

- Orchestrator (`92d7275`, `orchestration.cpp`) keys variables and functions by name, patches callers on rename and deletes referencing nodes on removal. It is used as a reference for authoring behavior only; its execution architecture is not a candidate.
- Unreal Blueprint resolves member references by GUID and reconstructs call pins after a signature change. Source-level behavior was not inspected from this host; only the public product behavior is used.
- Applied principles: identity is separate from name; pins of a call derive from the declaration; a change that would discard authored work is shown before it happens.

### Decision

- **One authority.** `visual::authoring` owns the declarations, the graphs and the single ordered history of a document. The editor renders it and sends it commands; it keeps no second model, validator or history. Text being typed into a form is view state until it is applied.
- **Identity.** Variables, functions and ports share one document-wide `SymbolId` counter and are never renumbered or reused. Nodes and links refer to identities, so renaming a variable, renaming a function or reordering and renaming parameters changes no link.
- **Types.** Data values are `f64`, `i64`, `bool` and `String`, with a typed literal as the default value. Execution is a pin type and cannot be declared as data. There are no implicit conversions.
- **Scope.** A variable is a member of the document or local to one function. A function owns exactly one body graph.
- **Pins.** `semantic` resolves the pin contract of each node instance from its kind and the declaration it names. Connection admission, painting, hit testing and the Inspector read that one contract.
- **One operation per history step.** `Authoring::edit(graph)` returns an `Editing` handle that is consumed by one typed operation. A document never hands out the mutable session of a graph.
- **Refactoring is planned, then committed.** A change produces a `Plan` bound to the open instance of the document and its current stamp, with its `Impact` (what it would remove, including the body and locals of a deleted function). The instance identity is not stored: the same file opened again is another instance. A plan with no impact applies at once. A destructive plan is shown first, has no default confirm key, and cancelling it changes nothing. A committed plan is one history step across all affected graphs, and a plan made against older content is refused.
- **All or nothing.** A commit prepares every affected graph before it changes the first one, and undo and redo admit every graph of a step before moving any. A refusal leaves content, revisions and both directions of history unchanged.
- **Budgets are admitted before publication.** A graph holds at most 32,768 connections. A document records at most 16,384 undoable steps, of which at most 4,096 change graphs or declarations, and each graph session keeps its own history limit. Editing, pasting, promotion, reading and writing ask the same rules; a refused operation consumes nothing and names the limit. Text values hold at most 4,096 characters wherever they are stored.
- **Incomplete is valid.** Missing connections, a missing Return or a reference to a deleted declaration can be saved. Pins of a node whose declaration is missing have the type `unknown`: their stored connections are kept and drawn, and no new connection is admitted to them. Diagnostics are computed from the document and never stored; of the first nine, `FW0001`–`FW0009`, recursion is a warning and the rest are errors. Structurally invalid content (duplicate identities, counters below a stored identity, type-mismatched links) rejects the file.
- **References** are computed from the document on demand and keyed by its stamp. There is no persisted index.

### Persistence

Schema 3 writes `symbols next=<N>` and one record per declaration before the graphs: variables, then functions, each in ascending identity order.

```text
frameworks-document 3
catalog core 1
document 96d8577ff5f3b572d2d48f142ce858d5
graphs next=2
symbols next=5
variable 0 member mutable "Score" i64 0
function 2 graph=1
input 3 "amount" i64 0
output 4 "total" i64 0
end function
graph 0 "Event Graph"
counters nodes=1 edges=0 frames=0
node 0 call=2 character
layout
place 0 100 50
end graph
graph 1 "AddScore"
counters nodes=2 edges=2 frames=0
node 0 entry=2 character
node 1 return=2 character
edge 1 0.next -> 1.enter
edge 2 0.p3 -> 1.p4
layout
place 0 80 120
place 1 320 60
end graph
end document
```

The function name is the name of its body graph, so it has one source. A port pin is written as `p<identity>`.

## ADR: nominal types, classes, macros and merging

Status: accepted 2026-12-17. Extends the semantic declarations ADR; everything there still holds.

### References

- Orchestrator (`92d72754989e5367a470b29718b46c2d6ed12033`) declares variables, functions and signals keyed by `StringName`. It has no user structures, user enumerations or macro declarations to compare against. Its interpreter is not a candidate (NO-RUNTIME-VM).
- Unreal Blueprint (public documentation, 5.x): macros have any number of execution and data pins exposed through Inputs and Outputs tunnel nodes and are expanded where they are used; selections collapse to a graph, a function or a macro and can be expanded back; structure pins split and recombine; Make, Break and Set Members operate on structures; Event Dispatchers are typed and bound explicitly. Engine source and the Maps reference page were not inspected.
- Applied principles: nominal identity, expansion at authoring/compile time instead of a runtime call for macros, tunnels as ordinary typed pins, and refactors that keep wiring by identity.

### Decision

- **Types.** `DataType` adds `Struct(id)`, `Enum(id)`, `Object(id)`, `List(element)`, `Set(key)` and `Map(key, element)`. Types are nominal: two structures with the same fields are different types. Collections are homogeneous; a list holds and a map stores other collections, up to four inside one another, and a structure can carry a collection field. Keys are `i64`, `bool`, `String` or an enumeration. A structure cannot contain itself by value.
- **Values.** Typed literals are canonical: record fields by identity, set items and map keys sorted and unique. Nesting is bounded at 8 levels and 4,096 values.
- **Classes.** Single inheritance, acyclic. A document is the implicit owner of declarations that name no class, so existing documents need no migration. Members have public, protected or private visibility, checked against the graph that uses them. An override names the inherited function by identity and must keep its signature. A class of another document is referenced through an explicit `import` record. It is resolved by both identities against the documents the caller supplies (the editor supplies the open ones) into the public and protected members of the class and of its bases; nothing is loaded or resolved by path. An import whose document is not supplied, or whose class inherits from one that cannot be resolved, is FW0017, and one whose document no longer declares the class is FW0024. To place its members as nodes, the importing document takes the interface of the class in an explicit, undoable plan: each usable member gets an identity here, together with the identity it has at its source, its visibility, its typed shape and the class's ancestors. Get, Set, Call, Emit and Handler resolve against that interface, so the document opens and is analyzed without the other one; an open source that no longer matches is FW0029, and updating states what it removes first. A member whose type only its own document declares is not taken.
- **Signals.** A signal is a typed declaration with parameters. Emit and Handler nodes derive their pins from it.
- **Macros.** A macro owns a body graph and declares input and output tunnels that carry execution or data. A collapsed graph is the same thing with a parent graph. Macros cannot use themselves, directly or through another macro. They are not functions: they have no frame, no return and no runtime identity.
- **Refactors.** Create, rename, edit ports/fields/cases/tunnels, move between owners, reparent, override, duplicate, delete, extract (collapse, function, macro), expand, split, recombine and replace are variants of the one `Refactor` plan. They share preview, impact, atomic commit and single-step undo.
- **Connections.** A data input has at most one source and an execution output leads to at most one input, so a connection is owned by its input (data) or by its output (execution). An execution input may have several predecessors: each cable is selected, removed and undone on its own. Connecting, pasting, refactoring, reading and merging apply the same rule.
- **Subtyping.** One compatibility rule, derived from the declarations of the document, admits a connection wherever it is made or read back: a reference to a class satisfies a reference to one of its bases. The base of a local class is the one it declares; the base of an imported class is the nearest of the ancestors recorded in its interface that the document also imports. Nothing else converts implicitly. Collections are invariant (`list<Player>` is not a `list<Actor>`).
- **Analysis.** Diagnostics `FW0010`–`FW0030` add reachability, fall-through, unavailable values, unassigned locals, loops without exit, missing types, imports, overrides, visibility, macro findings, roots that execution does not start at (`FW0025`), missing values (`FW0026`), steps that wait inside a function (`FW0027`), private members read before they are written (`FW0028`), imported interfaces that no longer match their source (`FW0029`) effects inside a pure function (`FW0030`) a member node with no instance to run on (`FW0031`) and a recursion check that did not reach every open document (`FW0032`). A node that reads, writes, calls or emits a member of a class takes its instance from a `Target` input, or from the running instance when that input is unconnected and the code belongs to that class or one that inherits from it; there is no singleton and no scene lookup. Definite assignment (`FW0014`, `FW0028`) is about the running instance only: a write through a connected `Target` does not assign the instance's own member, and a read through one is not shown by anything the instance wrote, so a private member without a default that is read that way is reported. No aliasing analysis is attempted. Recursion is found through calls, expanded macros, collapsed graphs, imports and the overrides that virtual dispatch can select, for any number of open documents up to a bound. They are computed over authored graphs; no graph is executed.
- **Three separate questions.** *Integrity* decides whether content can exist as a document at all: identities, counters, limits, pin existence, types of stored connections and connection ownership. A violation refuses the file, the edit or the merge candidate as a whole. *Diagnostics* describe an admitted document that is unfinished or suspect; it can still be edited and saved. *Compilability* is a future question for the compiler. The absence of error diagnostics is necessary for it and not sufficient: nothing here certifies that a document compiles, and an unavailable import (`FW0017`) or a connected placeholder (`FW0020`) in particular never authorizes a compiler to guess what the missing part does.
- **Merging.** `document::merge` compares base, local and external content by declaration, graph, node, position, data input, execution output and frame. Changes on one side merge; a subject changed differently on both sides, or deleted on one and used on the other, is a conflict the user decides. Content that the decisions would remove without being asked about, because it belongs to something they delete, is listed before the merge is applied, as is every node that a surviving frame would stop grouping, and the file is read again at confirmation. The candidate passes the same admission as a file that is opened and is applied as one refactor. The editor keeps the content a document and its file last had in common; an applied merge lets the next Save replace the file it read, and undoing the merge withdraws that.

### Persistence

A document that uses none of the above is still written byte for byte as schema 3 (or older readers' schema). Otherwise it is schema 4, which adds, after variables and functions and in this order: `struct`, `enum`, `signal`, `class`, `import` and `macro` records. Older builds refuse schema 4 as an unknown version. There is no in-place migration: opening never rewrites a file.

A document in which several connections arrive at one execution input is schema 5, whatever else it holds, so builds that admit one predecessor refuse it as an unknown version instead of as damaged content. The records are those of schema 4. Such content written as schema 4, before the number existed, still opens, and a document that no longer joins paths is written in its older schema again.

```text
variable 0 class=7 mutable private "armor" struct=2 {...}
function 3 graph=1 owner=7 protected overrides=5
struct 2 "DamageInfo"
field 4 "amount" f64 12.5
end struct
enum 8 "DamageKind" next=2
case 9 0 "Physical"
case 10 1 "Fire"
end enum
signal 11 "DamageReceived" owner=7
input 12 "info" struct=2 {...}
end signal
class 7 "CharacterStats" base=6
import 6 "Actor" document=96d8577ff5f3b572d2d48f142ce858d5 symbol=3
macro 13 graph=2 parent=0
input 14 "in" exec
output 15 "amount" f64 0.0
end macro
```

A document that uses nested collections, the interface of an imported class, a function declared pure or a typed reroute is schema 6, and is written in its older schema again once it uses none of them. A document in which a connection arrives at a `Target` input is schema 7 (`target` pin word), with the same rule; builds that predate it refuse it as an unknown version.

A document that names the types, classes or members of the engine, or writes floats as `f64`, is schema 8. A document with a node marked development only, which a release build omits, is schema 9 (word `development` on that node) and is written in its older schema again once no node is so marked; older builds refuse it as an unknown version. A variable or a function marked as deprecated makes the document schema 10 (one `deprecated <id> "<message>"` record each, after the functions), with the same rules.

Type words are `struct=<id>`, `enum=<id>`, `object=<id>`, `list:<type>`, `set:<type>` and `map:<key>:<type>`. Limits are those of schema 3 plus 32 fields or ports per declaration, 64 cases per enumeration and 4,096 declared identities per document. Unknown records, truncated content and dangling structural references reject the whole file.

### Semantic input for the AOT compiler

What the authoring model guarantees to a future compiler about an admitted document without diagnostics of error severity, and what it does not. Nothing here is implemented as execution, and the absence of error diagnostics does not show that every node has a lowering.

Guaranteed, each with a test that shows the accepted and the refused or reported case (all under `crates/visual/tests/semantics/`):

| Guarantee | Accepted | Refused or reported | Tests |
| --- | --- | --- | --- |
| **Cardinality.** One source per data input, one destination per execution output, any number of predecessors per execution input | Two branches into one Print | Two producers for one data input; one output sent to two inputs | `joins.rs` |
| **Subtyping.** A class reference satisfies a reference to a base, declared here or recorded in the interface of an import; collections are invariant | `Player` into an `Actor` input, also when `Player` is imported and so is its base | `Actor` into a `Player` input; `list<Player>` into `list<Actor>`; an imported class into an unrelated local one | `subtyping.rs`, `interfaces.rs` |
| **Imports.** A class of another document resolves by both identities, and its taken members are placed as nodes with the types recorded in its interface | Reading, writing and calling taken members, with the source closed | An import that is not supplied, or whose base chain cannot be resolved (`FW0017`); one that no longer exists (`FW0024`); a source that changed since it was taken (`FW0029`) | `imports.rs`, `interfaces.rs` |
| **Returns.** In a function with results, every path that execution can take from its Entry ends at a Return with the full result list | A diamond where both sides return | An open execution output, also inside a collapsed graph, a path that ends inside a reusable macro entered by the way in that is used, and a reached Switch with no cases (`FW0011`); no Return at all (`FW0008`); an event inside the body (`FW0025`) | `analysis.rs`, `paths.rs`, `passage.rs` |
| **Definite assignment.** A local whose default is not a whole value, including a structure with a field that has none, has been written on every path that reaches a read of it, through collapsed graphs | Written before a collapsed read; written inside and read after | Written on one side of a branch, only inside a loop that may not run, by a Set with no value, or to a read-only local (`FW0014`) | `analysis.rs`, `assignment.rs` |
| **Values.** `Absent`, a null class reference and a default are distinct and survive saving. A structure value is whole when every field is, by its value or the field's default | A member defaulting to `null`; an omitted argument whose default is whole | A member without a value, an unconnected argument without a default, a read literal without a value (`FW0026`) | `absence.rs` |
| **Member assignment.** A private member without a whole default has been written on every path that reaches a read of it from a root | Written before the read, also through a collapsed graph | Read first, or written on one side of a branch (`FW0028`); a protected or public member without a default (`FW0026`) | `members.rs` |
| **Purity.** A function declared pure is called without execution pins and changes nothing outside its locals | A pure function that computes from its parameters | A member write, an emitted signal or a call to an impure function inside it (`FW0030`); an override with the other purity | `purity.rs` |
| **Waiting.** A function runs to completion | A collapsed Print extracted into a function | Await Timer in a body or reached through a macro (`FW0027`), and extracting one into a function, also when collapsed | `suspension.rs` |

Termination is **not** proved. A loop with an exit may still run forever; only a cycle with no exit is reported (`FW0015`).

Already determined, and not open to a backend: there are no implicit conversions; declarations are resolved by identity; argument order is declaration order; there are no implicit phi values (`FW0013`); macros are expanded before lowering, once per use; visibility, and which function overrides which, are resolved statically, and no choice of dispatch may introduce a graph interpreter.

Current policy on `null`: every class-typed value may hold `null`; there is no non-null reference type. `null` therefore satisfies `FW0026`; using a null reference is a fault at run time (decision 6 of the compiler record below).

`FW0017`, `FW0020` and `FW0032` describe authoring state. None authorizes compilation: a future compilation admission must refuse a required dependency that is not resolved, a reached node that has no lowering, and a program whose recursion check did not look at every document it depends on (`FW0032`). The check follows at most 16 open documents and says so when that left one out; admission must either analyze every dependency it admits or refuse the program, never go on with partial information.

What a node may do when it is lowered. Having no execution pins does not by itself make a node pure:

| Class | Nodes | A compiler may |
| --- | --- | --- |
| Pure | literals, constants, arithmetic, comparison, Make, Break, field reads, `With`, collection queries, `Call` of a function declared pure | evaluate once per arrival at the node that consumes it, when first needed; share a value across arrivals only if it cannot fault and reads no state (decision 4 of the compiler record below) |
| State read | `Get` of a variable, Get Health | evaluate for a consumer, but not cache, move or share across an effect that may write the state |
| Ordered effect | `Set`, `Emit`, Print, `Call` of a function not declared pure, and the other catalog nodes with execution pins | run exactly where execution reaches it, in order |
| Latency | Await Timer (`Kind::Delay`, family "Async") | suspend and continue later; this is an authoring contract, no scheduler exists |
| Placeholder | untyped Function and Macro nodes | nothing: they have no semantics |

For example, in `Get score -> Add` followed by `Set score` and a second consumer of the same Get, the two consumers may observe different values, so a compiler may not evaluate the Get once for both.

What a compiled program does when it runs — overflow, division by zero, non-finite values and conversions, short circuit and evaluation order, signal delivery, references and recursion, waiting and cancellation, copies and map order — is decided in [Compiler_Semantics_ADR.md](Compiler_Semantics_ADR.md), with the alternatives weighed and the acceptance tests the compiler delivery must pass. The document model takes no position on these and does not restate them.

Not verified, for reasons recorded in [Editor_Retest.md](Editor_Retest.md): moving the window between two physical displays with different scales (one display is connected; live scale changes on that display are verified), and a full evaluation with a screen reader. The accessibility tree has not been tried with a screen reader. Godot integration, export, the compiler and GAS_Core were pending when this section was written and have been delivered since; their current limits are in the [README](../README.md) and their evidence in [Editor_Retest.md](Editor_Retest.md). No parity with Unreal Blueprint is claimed.

## Working with documents

| Action | Menu | Shortcut |
|---|---|---|
| New / open / import project | File > New Project… / Open Project… / Open Folder… / Import Godot Project…; the hub, except Open Folder | In the hub, Ctrl+N is New Project and Ctrl+O is Open Project |
| New document / new sample | File > New Document / New Sample Document | Ctrl+N / — |
| Open / Open Recent | File > Open Document… / Open Recent… | Ctrl+O / — |
| Choose the document a project opens | File > Set as Startup Document | — |
| Save / Save As / Save All | File | Ctrl+S / Ctrl+Alt+S / Ctrl+Shift+S |
| Revert to saved | File > Revert to Saved… (bound documents) | — |
| Close tab / close document | File | Ctrl+W / — |
| Recover unsaved work | File > Recover Unsaved Work… | offered at startup |
| New / rename / duplicate / delete graph | Graph > Graphs, Explorer row `⋯` or right click | Ctrl+Shift+N / Ctrl+Shift+R / Ctrl+Shift+D / Ctrl+Shift+Del |
| Next / previous graph of the document | Graph > Graphs | Ctrl+PageDown / Ctrl+PageUp |
| Select next / previous node (Shift adds) | Graph > Connections | PageDown / PageUp, with the canvas focused |
| Connect two selected nodes | Graph > Connections > Connect Pins… | Ctrl+L |
| Menu bar from the keyboard | — | Ctrl+M, then arrows, Enter, Escape |
| New variable / new function | Refactor; Explorer `+` rows | Ctrl+Shift+E / Ctrl+Shift+U |
| Go to definition | Refactor; Inspector of a referencing node | F12 |
| Find references | Refactor; Inspector | Shift+F12 |
| Back / forward between graphs, with the view and selection each had | Refactor | Alt+Left / Alt+Right |
| Find in all open graphs | Refactor; dock > Search | Ctrl+Shift+F |
| Select inverted, upstream or downstream | Edit > Select | — |
| Dark high contrast | View > Dark High Contrast | — |
| Exit | File > Exit, window button | Alt+F4 |

The tab strip holds graphs of every open document; a dot marks unsaved changes and the status bar names the active document and its state. Closing the last tab of a document closes the document. Closing a tab never deletes a graph; deleting a graph is a separate, undoable command and the last graph of a document cannot be deleted. Graph names are unique within a document, compared case-insensitively. Saving outside the folder Frameworks was started in asks first. Recovery drafts are kept in `~/.local/state/frameworks/recovery`, or under `FRAMEWORKS_STATE` when that variable is set. The lists of recent documents (`recent.txt`) and recent projects (`recent-projects.txt`) and interface preferences (`preferences.txt`) are kept in the same state folder, never in documents.

On the canvas: Shift+click adds a node to the selection and Ctrl+click toggles it; a marquee adds with Shift, removes with Ctrl and toggles with both. Alt+click on a pin removes its connections and Ctrl+drag moves them to another pin. A wire released on empty canvas lists the nodes that accept it. Double-click on a wire adds a reroute, on a node goes to its definition. PageDown and PageUp cycle nodes, so a child graph is entered with F12 or a double-click and left with Alt+Left.

Save All publishes its documents as one recoverable set: nothing is replaced until every file is staged and every destination checked, and a set interrupted after that is completed at the next start unless a destination was changed since.

Recovery of an interrupted set trusts nothing it reads. The boundary is the per-user journals folder: a program that can write there as the same user could write the documents directly, and recovery is no defense against it. What it tells apart is what this installation wrote from what arrived from elsewhere. The folder holds one random name of its own, created by the first Save All that needs it, and every journal repeats it; a journal that does not carry the name of the folder it is found in, including one from a build that did not write names, is never acted on. It stays where it is and the user is asked, with the files it would replace named. Replacing finishes the set; the permission covers the authority of the record only, so its structure, the checks on its files and the comparison with what the files hold now are asked of it as for any journal. Setting it aside changes no file and keeps the record, renamed `.reported`. Deciding later, or closing the editor, leaves it to be asked again at the next start. Enter alone never replaces anything: the buttons start unfocused and only a focused one reacts to it. A decision names the journal the dialog offered and is refused for any file outside the folder of journals. What the user is shown is bound to the bytes it was read from: the dialog carries their identity (the same length and FNV-1a content fingerprint the editor uses for files), the journal is read once under its claim when the user replaces, and it is acted on only if those bytes have the identity that was shown. A record rewritten while the question was open is not acted on; the changed record is put to the user again, with the files it names now, and replacing it is a new decision. Setting aside is not bound this way, because it changes nothing the user could have been misled about: the record is kept, only renamed. A set finished on the user's word is reported as such and is distinct from one finished by recovery alone, which can never happen to a record that does not carry the origin of its folder. A journal entry is admitted only when its destination is already in the form the editor resolves paths to and its staging file sits beside the destination under the name the editor gives staging files; the held and staged bytes must also decode as documents, and a destination that already holds the new content counts as published only if it is a document, before its staging file is removed. Anything else is reported as foreign and left untouched. A state folder that cannot be listed is reported with its error and is not treated as empty; only a folder that does not exist is. Entries that cannot be read are reported individually and do not hide the others. At most 64 entries are handled per start, and the number left over is reported. Every problem is shown, one dialog after another.

Dark High Contrast is a second set of values for the same color tokens in `theme.rs`; layout, iconography and hues do not change. Ctrl+M opens the menu bar. Assistive technology: Iced 0.14 publishes no accessibility tree, so `crates/editor/src/access` provides one. An AccessKit adapter publishes the tree over AT-SPI. Controls declare their role, name and message through transparent wrappers; a widget operation walks the laid out interface into a tree only after a client has asked for it, and an activation is dispatched as the same `Message` the mouse sends. The canvas reports nodes, pins and connections: activating two pins connects them and each connection has a disconnect control. `Tab` reaches the buttons of the toolbar, the dialogs, the start screens and the Scene, Widget and State Machine panels; Explorer rows, the menu bar, tabs, the Inspector, the other dock panels and the footer are not Tab stops. Limits: text fields are typed into rather than set programmatically, and virtualized dock lists expose the rows currently built.

## Canvas composition

Nodes are planned in world space into the fewest paint levels that preserve painter order: a node goes above another only when their painted extents interact, and text fully hidden by an opaque body is not submitted. The plan is rebuilt on content or selection changes, not on pan or zoom. Coincident nodes collapse into one silhouette; Alt+click on a node body selects the next node below the current selection at that point.
