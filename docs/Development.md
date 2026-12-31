# Developing Frameworks

How to build, run and verify Frameworks, and where things live. The [README](../README.md) says what the project is; [Status](Status.md) says what works.

## Requirements

Git and Rust through rustup (the repository pins 1.100.1), and:

- **Windows x86_64**, on the `main` branch: Visual Studio Build Tools with *Desktop development with C++* and a Windows SDK.
- **Linux x86_64**, on the `Frameworks-Linux` branch: GLIBC 2.44 or newer, a Wayland or X11 desktop, `gcc` and the glibc development files. Add `-b Frameworks-Linux` to the clone command below.

Building the editor does not need Godot. Building or running a graph needs Godot 4.8 stable: the Steam or official build on Windows, the distribution's package or the official build on Linux.

The commands on this page are written for Windows. The Cargo commands are the same on Linux; the paths are Linux paths, the export preset is `Linux` and the game ends in `.x86_64`. The `Development.md` of the Linux branch has its own examples.

## Build and start the editor

```powershell
git clone https://github.com/Malinicity/Frameworks.git
```

```powershell
cd Frameworks
```

```powershell
cargo xtask editor --godot "<path to Godot 4.8>" --open
```

This also builds the editor's development library, which the environment check and the check that a built game loads need. `cargo run --locked -p editor` alone does not build it.

The first build of a game compiles the Godot bindings and takes much longer than the next ones. Game libraries are built offline: when a dependency has not been downloaded yet, or a tool is missing, the failed build offers **Set up authoring**, which opens the environment check in Preferences.

In **Preferences** choose the Godot executable; without a choice the editor takes it from `GDRUST_GODOT_BIN`.

## Projects

A Frameworks project is a Godot project with a `<Name>.fwks` manifest beside `project.godot` that names its startup document. `editor "C:\path\to\game\Game.fwks"` opens one.

- **New Project** creates a Blank 2D or Blank 3D game in an empty folder.
- **Open Project** takes the project's `.fwks` file, or its `project.godot` when it has no manifest or a broken one. Recent projects are listed, and can be pinned.
- **Import Godot Project** reviews an engine project and adds a manifest, visual class skeletons and a migration report only after you confirm. Scenes, scripts and settings are not changed.
- A folder with documents and no manifest is upgraded, and a manifest whose startup document is gone is repaired, each after you confirm.
- The first time a project from elsewhere is opened, choose **Trust and Open** or **Open in Safe Mode**. Safe Mode reads, edits and saves, and runs nothing until **Trust Project**.

**Reopen last project on startup** is off by default; when it is off, `FRAMEWORKS_PROJECT` is offered on the hub. With no project open, Run uses the editor's own sandbox project. Stop the game before changing that project's settings on disk.

## Without a window

The editor compiles a project and exports its game from a command line. Each error and warning is one line with its document, graph and node, followed by the count, and the exit code is not zero when something is refused. `editor compile` builds the game library and installs it in the project, as Build does; the `compile` verb of `editor api` and `editor mcp` only checks the documents and writes nothing.

```powershell
cargo run --locked -p editor -- compile --project C:\path\to\game --godot C:\path\to\Godot.exe --profile debug
```

```powershell
cargo run --locked -p editor -- export --project C:\path\to\game --godot C:\path\to\Godot.exe --profile release --preset Windows --output C:\path\to\build\game.exe
```

`--preset` is the name of a preset in the project's `export_presets.cfg`. A project made by New Project has `Windows`; one added in Godot is called `Windows Desktop` unless you rename it.

Building runs the engine and code of the project, so it has to be a project already allowed to run in the editor, or `--trust` has to say so. Exporting over a game that is already there needs `--replace`.

## Verification

Hosted CI is suspended; verification runs locally. For work on the model or the editor:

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

`cargo xtask visual` checks formatting, the source limits of the crates under `crates/`, and runs Clippy and the tests of `visual`, `editor`, `gas_core` and `xtask`. It runs no engine: the editor tests that need one (the `with_engine` modules) are left out there and run with `cargo xtask test` and `cargo xtask verify`. `cargo lint` also covers the native crates and needs Godot. `cargo xtask check` is the gate without the tests: source limits, the source, naming and architecture rules, formatting and Clippy of the whole workspace. The Rust that graphs and templates become is linted too, by a builder test that runs Clippy with warnings denied on generated crates.

The whole suite also needs the official Godot 4.8 export templates, under `target/templates` or where `FRAMEWORKS_AOT_TEMPLATES` says. Without them the export test fails.

```powershell
cargo test --locked --workspace --all-features
```

The engine tests that run Resource Tools or compose scenes load the development library under `target/development`, which `cargo test` does not rebuild. After a change to `crates/godot`, rebuild it first:

```powershell
cargo build --locked -p godot_adapter --features development --target-dir target/development
```

Builds and tests keep their output under `target/`. A test game is a whole build of its own, so `cargo xtask test`, `verify` and `export` remove those folders once the run passes, and keep them after a failure; the next run builds them again. After a plain `cargo test` they stay until the next passing xtask run. The workspace is built with line numbers only, and its dependencies with no debug information. Deleting `target/` frees the rest; the export templates under `target/templates` go with it.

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

Build the Windows installer from that package (needs [Inno Setup 6](https://jrsoftware.org/isinfo.php); into `target/package`):

```powershell
cargo xtask installer
```

Inno Setup and its script, `installer/frameworks.iss`, are the one part of Frameworks that is not Rust. What the computer lacks is checked by the editor itself (`editor requirements`).

Close the Godot project before rebuilding the DLL. Plain Cargo commands and IDE builds of the whole workspace do not go through xtask, so they need `GDRUST_GODOT_BIN` in their environment:

```powershell
[Environment]::SetEnvironmentVariable('GDRUST_GODOT_BIN', 'C:\path\to\Godot.exe', 'User')
```

Restart the IDE after setting it.

## Repository layout

| Path | Contents |
|---|---|
| `crates/visual` | Graph model, semantics, authoring, history and the document format. No engine or UI dependencies. |
| `crates/compiler` | Lowers a document to Rust source. |
| `crates/builder` | Builds, checks, activates, installs and exports the generated library. |
| `crates/debugger` | Native debugger for generated libraries. |
| `crates/editor` | The native Iced editor. |
| `crates/godot` | The GDExtension boundary (gdext 0.5.6, bindings generated from Godot 4.8). |
| `crates/gas_core` | GAS_Core: the gameplay ability system, engine-independent. |
| `crates/gas_godot` | GAS_Core in Godot: the nodes, signals and facade a game links. |
| `crates/inventory_core`, `crates/quest_core`, `crates/dialogue_core` | Items, quests and dialogues, engine-independent, over GAS_Core. |
| `crates/rpg_godot` | `ItemBag`, `QuestJournal` and `DialogueRunner` in Godot. |
| `crates/states_core` | State trees as compiled Rust, engine-independent. |
| `crates/states_godot` | State trees in Godot. |
| `crates/snapshot` | The checked byte format the cores save with. |
| `examples/action_sample` | A game library made of the generated content and what a game adds; its scene runs the members of the cores. |
| `xtask` | Local build and verification commands. |
| `project` | Godot development project. |
| `docs` | The manual, the machine interface and its skill, and the developer references. |
| `artifacts` | Records and logs that development runs write; not part of the repository. |

## Ground rules

- Rust only, for the implementation and for development tooling.
- Ahead-of-time compilation; no runtime VM for authored graphs.
- Hexagonal architecture: the model does not depend on the engine or the UI.
- No `unwrap`/`expect` or formatting macros, and no implementation file over 450 lines.
- **The game must adapt to Frameworks and GAS_Core. Frameworks and GAS_Core must never be modified to adapt to a game.**
