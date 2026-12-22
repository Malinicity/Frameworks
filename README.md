# Frameworks

A Rust-first framework for Godot 4.8: professional visual programming compiled ahead of time to native code, and a native Gameplay Ability System (GAS_Core) with the item, quest and dialogue cores that sit on it, all authored from the same editor.

> **Status: early development.** On Windows x86_64 the native editor, the compiler from graphs to a GDExtension, Build, Run, Export and basic native debugging work. GAS_Core and the item, quest and dialogue cores are implemented and visible in the editor, and run in an exported game of the sample. There is no release.

## Playable showcase: Aleteo

**574 nodes, 0 lines of GDScript, 0 lines of handwritten Rust.** A complete flappy-style game made with Frameworks: menus, three difficulties, saved best scores, four landscapes, sound, and English and Spanish.

[![Main menu of Aleteo](https://github.com/Malinicity/Frameworks/blob/Flappy-Birds/docs/screenshots/menu.jpg?raw=true)](https://github.com/Malinicity/Frameworks/tree/Flappy-Birds)

[Play it and read its graphs on the `Flappy-Birds` branch](https://github.com/Malinicity/Frameworks/tree/Flappy-Birds).

## What works today

A native desktop editor (Iced 0.14, wgpu) over an engine-independent Rust model, and an ahead-of-time compiler for its graphs.

- **Graph editing**: typed pins, execution and data connections, reroutes (double-click a wire), multiple predecessors of one execution input, values of unconnected inputs edited on the node, math expressions turned into nodes, comment frames, multi-selection, align and distribute, straightening wires (Q) and automatic layout, scrolling by dragging to the edge of the canvas, a letter held while clicking to make its node, favorites in the palette, showing only what is related to the selection, variables and files dragged onto a graph, templates of your own, clipboard, minimap, search in every graph of the project, open or not, bookmarks, back and forward between graphs, undo and redo.
- **Declarations**: variables and locals, functions with parameters and results (pure or not), structures, enumerations, nested collections, classes with inheritance and members imported from other documents, signals, macros and collapsed graphs. A variable or a function marked *Deprecated*, with a message, is warned about at every node that uses it.
- **Refactoring**: rename, signature and base-class changes, extract to function or macro, expand, find references and go to definition. A name changes in every document of the project in one step. A change that would remove something says what it removes before it is applied.
- **Diagnostics**: type and reference problems, unreachable nodes, paths that never return, cycles of counted references, locals read before they are assigned, missing values and waiting inside a function, each with a code and a location.
- **Compile results**: every error and warning of a compilation is told at once, with a count. A node with one has a mark and an `ERROR` or `WARNING` band, and resting the pointer on either reads the message. *Build > Jump to Error Node*, off by default, opens the graph of the first error.
- **Panels**: the Rust each node becomes, the output of the running game as it arrives, a grid for the rows of a table and a panel for the keys of a timeline.
- **Documents**: versioned text format (`.fwdoc`), multiple open documents, recent files, recovery of unsaved work, detection of external changes, side-by-side comparison with the saved or another version, and a reviewed three-way merge.
- **The engine from a graph**: every class, method, property and signal that the Godot binding has (over 23,000 members), the extensions of the project (the engine's script and expression classes are not offered: games are Rust only), exported properties, scenes and resources, inheritance, interfaces, construction, physics queries, saving and loading, tables and timelines.
- **Time**: delays, signals with a time limit, animations, tweens, sounds, navigation and scene changes are awaited where they are written, also inside loops and functions.
- **Network**: remote functions with their permissions and a check of their own, hosting and joining over ENet and WebSocket. Tried with two processes of an exported game on one machine.
- **Resource Tools**: a document marked *Editor tool* adds actions that Tools > Resource Tools… runs in a copy of the project, shows before anything changes, applies exactly as shown and can undo and redo. Nothing is installed in the project or in the exported game.
- **Compilation**: graphs become Rust source and a GDExtension library. There is no runtime VM. Arithmetic faults, evaluation order, signals, waits, references and collections behave as fixed in [docs/Compiler_Semantics_ADR.md](docs/Compiler_Semantics_ADR.md). What the compiler does not accept is reported at its node.
- **Build and Run**: Compile, Build (Debug or Release) and Run, in your Godot project or in the editor's sandbox. A library is activated only after the engine has loaded it. Installation writes its own files under `frameworks_generated`, registers the extension in `.godot/extension_list.cfg`, and can be repeated after an interruption. One session owns a project at a time. Godot's Debug export takes the Debug library and its Release export the Release one: run each profile once from the editor after the last change to the graphs. A profile that was not run is left out, and Godot warns that it found no library.
- **Export**: *File > Export* (native Debug or Release) or `editor export` on a command line build the project and export it with Godot. The new game takes the place of the files an earlier Frameworks export wrote and nobody changed since, only when everything went well; other files stay, and a game without that record is never written over. An export cut off part way is put back by the next one into that folder. On a command line `editor compile` and `editor export` ask nothing: when scenes use something the new library calls another way, they refuse and list it, and `--accept-changes` makes those changes, keeping what the scenes said before. A file that could not be read refuses them either way. A project that holds what only development runs is not exported, and a handwritten game must export the library its `.gdextension` declares.
- **Debugging**: breakpoints on nodes, which count at once when set or removed while the game runs, pause, continue, step into, over and out, and an instance filter. A stopped game shows its call stack and the integers, decimals and truth values its nodes gave, on the nodes and in a list where they can be watched. In a Debug build the wires execution goes through light up while the game runs and fade. A run-time fault is told in words of the graph and leads to its node. A node can be turned off, and execution passes over it. A node marked *Development only* is left out of a Release build.
- **Authoring environment**: Preferences checks Godot, Rust, the C++ build tools, the Windows SDK, the dependencies and the disk, installs the pinned toolchain and downloads the dependencies only after you agree, opens the official page for the rest, and says Ready only after a library has been built, loaded and called. Game builds run offline with a fixed lockfile and inherit no compiler flags or profile settings from the environment. It has not been tried on a machine that lacks these tools.
- **GAS_Core**: `gas_core` is an engine-independent Rust port of [GAS_Engine](https://github.com/Malinicity/Godot_GAS_Engine/tree/89d829527a036e6b4610966087f993c6e98172b6) (tags, attributes, effects, abilities, costs and cooldowns, cues, targeting, tasks, scheduler, commands and networking) and `gas_godot` puts it in Godot as nodes (`AbilitySystemComponent`, cue nodes, target reticles, the debug overlay). A game links both into its own library; nothing runs in a VM.
- **Items, quests and dialogues**: `inventory_core`, `quest_core` and `dialogue_core` work on top of GAS_Core and share one snapshot format. `rpg_godot` gives a game three nodes over them: `ItemBag` (grid, weight, slots, equipment), `QuestJournal` (objectives, requirements, timers, rewards) and `DialogueRunner` (lines, answers, typed answers, waits, calls between dialogues, events, numbers kept for good, marks in a line such as a pause or an effect).
- **Game rules in the editor**: tables for attributes, tags, effects, abilities, items, quests, slots, rewards and bag rules, and a dialogue graph kind, all written as Rust by *Build > Write Game Content*. A document with such content links the cores into the game's own library; one without stays as small as before. *Tools > GAS_Core Browser* lists what a document declares.
- **Nodes for the members of the cores**: after *Tools > Sync Project Catalog* the palette offers the methods and signals the catalog read from the classes above (call, emit, await, connect and disconnect for a signal). The catalog is read again only when you ask; a build checks extension members against the stored one. What the sample exercises, from Rust and from graphs, and what has no evidence is listed in [artifacts/retest/gas-visual/members-by-declaration.txt](artifacts/retest/gas-visual/members-by-declaration.txt); this is not a claim that every member was run from a graph.
- **Verification**: more than 1,300 automated tests, a strict Clippy policy and a locked dependency graph.

## What does not work yet

These are limits of the product and its scope, not a list of known regressions.

- An ability with logic of its own is not a graph. A table row says cost, cooldown, effect, target and cues; anything more is a graph that listens to the component's signals and answers with its methods, or Rust.
- World and sound cores do not exist. `States_Core` (state trees and spatial queries, canon 6.8) has its engine-free tree runtime, its GAS scopes and its saving in `crates/states_core`; authoring, graph nodes, the Godot adapter and the queries of [docs/States_Core_Design_ADR.md](docs/States_Core_Design_ADR.md) are not implemented. A dialogue calls another by its identity but a number kept for the session can only be a text typed by the player. Parity with a 3D game is not shown.
- Some commands are shown disabled: Profiler, Build Settings, Project Settings, Insert Reroute, Report Issue, and the export of Rust source or of a graph document. Keyboard shortcuts are listed and cannot be changed.
- The debugger shows integers, decimals and truth values only; texts, vectors, objects and collections are not shown, and a value cannot be changed. When execution arrives faster than the editor can be told, the panel says how many arrivals were not shown.
- Every function and graph in error is reported, but inside one function the compiler stops at its first error.
- A node can have no executable line after optimization. A breakpoint there is reported as unavailable.
- Run starts the game in its own window, apart from an open Godot editor. A project whose files Frameworks has not seen Godot finish importing is imported first, once, so that the game finds its pictures and sounds. Importing, reading the catalog, Resource Tools and export start Godot headless. Frameworks never connects to an open Godot editor.
- Exporting from Godot's own window checks nothing: the project may have an old library or none for that profile. File > Export and `editor export` build first and refuse what is not ready.
- There is no spatial or 2D scene editor. Scenes, animations and interfaces are authored in Godot; Frameworks does not create or lay out a game's node tree. A graph can instantiate a scene and build nodes while the game runs. There are no graphs for materials, animation states or behavior trees. Loading without stopping the game is not available.
- A tool of the editor can change properties and rename files, but it rewrites no reference. A file is not moved when another file of the project names it by path or unique id, or when a shader or text resource's own relative paths would stop resolving. A binary `.res` or `.scn` elsewhere in the project cannot be checked and stops the move. A `.glb` stops what Godot reports it depends on; a `.glb` that Godot did not list, or a `.fbx` or `.blend`, can stop moves from its folder and the folders below. A path that code puts together as it runs cannot be seen. Adding or removing nodes is refused, and so is anything a tool would do before it is shown.
- A static function of an extension class, and a function of an extension that takes any number of arguments, are shown unavailable.
- A construction preview runs in a folder of its own, without the game's autoloads, and shows only what is made of engine classes.
- A project that holds scripts or enabled editor plugins is refused: games are written in Rust, by hand or as graphs.
- No overall compliance with the canon's performance budgets is claimed. Measurements are from one machine, some paired cases against handwritten Rust have been over budget, and the time from a change to the running game has only a few samples. See [docs/Editor_Retest.md](docs/Editor_Retest.md).
- Screen-reader support on Windows is provided through AccessKit and verified with UI Automation; no full evaluation with Narrator or NVDA has been made. Display scales of 125% and 150% are verified on a single display; two displays with different scales have not been tried. Known limits are listed in [docs/editor-design.md](docs/editor-design.md).
- Windows x86_64 is the only platform. No parity with Unreal Blueprint is claimed; what matches and what does not is in [docs/visual-editor-audit.md](docs/visual-editor-audit.md), section 7.

## Repository layout

| Path | Contents |
|---|---|
| `crates/visual` | Graph model, semantics, authoring, history and the document format. No engine or UI dependencies. |
| `crates/compiler` | Lowers a document to Rust source. |
| `crates/builder` | Builds, checks, activates, installs and exports the generated library. |
| `crates/debugger` | Native debugger for generated libraries. |
| `crates/gas_core` | GAS_Core: the gameplay ability system, engine-independent. |
| `crates/gas_godot` | GAS_Core in Godot: the nodes, signals and facade a game links. |
| `crates/inventory_core`, `crates/quest_core`, `crates/dialogue_core` | Items, quests and dialogues, engine-independent, over GAS_Core. |
| `crates/snapshot` | The checked byte format the cores save with. |
| `crates/states_core` | State trees as compiled Rust, engine-independent: selection, time, events, tasks, GAS scopes and saving. |
| `crates/rpg_godot` | `ItemBag`, `QuestJournal` and `DialogueRunner` in Godot. |
| `examples/action_sample` | A game library made of the generated content and what a game adds; its scene runs every member of the cores. |
| `crates/editor` | The native Iced editor. |
| `crates/godot` | The GDExtension boundary (gdext 0.5.6, bindings generated from Godot 4.8). |
| `xtask` | Local build and verification commands. |
| `project` | Godot development project. |
| `docs` | Technical canon, compiler semantics, editor design and verification records. |
| `artifacts` | Evidence of recorded verifications. |

## Getting started

Requirements: Windows x86_64, Git, Rust through rustup (the repository pins 1.100.1) and Visual Studio Build Tools with *Desktop development with C++* and a Windows SDK. Building the editor does not need Godot. Building or running a graph needs Godot 4.8 stable (Steam or official).

```powershell
git clone https://github.com/Malinicity/Frameworks.git
```

```powershell
cd Frameworks
```

```powershell
cargo run --locked -p editor
```

The editor opens on the welcome hub. A Frameworks project is a Godot project with a `<Name>.fwks` manifest beside `project.godot` that names its startup document.

- **New Project** creates a Blank 2D or Blank 3D game in an empty folder.
- **Open Project** takes the project's `.fwks` file, or its `project.godot` when it has no manifest or a broken one. Recent projects are listed, and can be pinned.
- **Import Godot Project** reviews an engine project and adds a manifest, visual class skeletons and a migration report only after you confirm. Scenes, scripts and settings are not changed.
- A folder with documents and no manifest is upgraded, and a manifest whose startup document is gone is repaired, each after you confirm.
- The first time a project from elsewhere is opened, choose **Trust and Open** or **Open in Safe Mode**. Safe Mode reads, edits and saves, and runs nothing until **Trust Project**.

`editor "C:\path\to\game\Game.fwks"` opens that project. In **Preferences** choose the Godot executable; without a choice the editor takes it from `GDRUST_GODOT_BIN`. **Reopen last project on startup** is off by default; when it is off, `FRAMEWORKS_PROJECT` is offered on the hub. With no project open, Run uses the editor's own sandbox project. Stop the game before changing that project's settings on disk. The first build compiles the Godot bindings and takes much longer than the next ones.

Game libraries are built offline. If a dependency has not been downloaded yet, or a tool is missing, the failed build offers **Set up authoring**, which opens the environment check in Preferences.

## Without a window

The editor compiles a project and exports its game from a command line. Each error and warning is one line with its document, graph and node, followed by the count, and the exit code is not zero when something is refused.

```powershell
cargo run --locked -p editor -- compile --project C:\path\to\game --godot C:\path\to\Godot.exe --profile debug
```

```powershell
cargo run --locked -p editor -- export --project C:\path\to\game --godot C:\path\to\Godot.exe --profile release --preset "Windows Desktop" --output C:\path\to\build\game.exe
```

Building runs the engine and code of the project, so it has to be a project already allowed to run in the editor, or `--trust` has to say so. Exporting over a game that is already there needs `--replace`.

## Verification

For work on the model or the editor:

```powershell
cargo fmt --all -- --check
```

```powershell
cargo xtask visual
```

```powershell
cargo lint
```

```powershell
cargo build --locked -p editor
```

`cargo xtask visual` checks formatting, the source limits of every crate, Clippy and the tests of `visual`, `editor` and `xtask`. It runs no engine: the editor tests that need one (the `with_engine` modules) are left out there and run with `cargo xtask test` and `cargo xtask verify`. `cargo lint` also covers the native crates and needs Godot. Hosted CI is suspended; verification runs locally.

The whole suite also needs the official Godot 4.8 export templates, under `target/templates` or where `FRAMEWORKS_AOT_TEMPLATES` says. Without them the export test fails.

```powershell
cargo test --locked --workspace --all-features
```

## Working with Godot

The xtask commands look for Godot in this order: `--godot <path>`, `GDRUST_GODOT_BIN`, `GODOT_EXE`, the standard Steam installation, then `PATH`.

Build the desktop application and its development library, and start it:

```powershell
cargo xtask editor --godot "<path to Godot>" --open
```

Run the full checks, including the native boundary:

```powershell
cargo xtask verify
```

Run the independent Windows export consumers, which also export and run the sample game of `examples/action_sample` and require its `ok action_sample_passed` (needs the Godot 4.8 export templates; pass `--templates PATH` if they are not in the default location):

```powershell
cargo xtask export
```

Build the editor to run it on another machine (into `target/package/frameworks-editor`, with its licences; it needs no Visual C++ redistributable and names no path of yours):

```powershell
cargo xtask package
```

Close the Godot project before rebuilding the DLL. Plain Cargo commands and IDE builds of the whole workspace do not go through xtask, so they need `GDRUST_GODOT_BIN` in their environment:

```powershell
[Environment]::SetEnvironmentVariable('GDRUST_GODOT_BIN', 'C:\path\to\Godot.exe', 'User')
```

Restart the IDE after setting it.

## Ground rules

- Rust only, for the implementation and for development tooling.
- Ahead-of-time compilation; no runtime VM for authored graphs.
- Hexagonal architecture: the model does not depend on the engine or the UI.
- No `unwrap`/`expect` or formatting macros, and no implementation file over 450 lines.
- **The game must adapt to Frameworks and GAS_Core. Frameworks and GAS_Core must never be modified to adapt to a game.**

The full rules, scope and roadmap are in the [technical canon](docs/Frameworks_Canon.md). The approved interface reference is [docs/Frameworks_Mockup.html](docs/Frameworks_Mockup.html).

## License

Frameworks is licensed under the [Mozilla Public License 2.0](LICENSE). Third-party material keeps its own license: see the [third-party notices](THIRD_PARTY.md).
