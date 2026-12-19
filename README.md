# Frameworks

A Rust-first framework for Godot 4.8: professional visual programming compiled ahead of time to native code, and, later, a native Gameplay Ability System (GAS_Core).

> **Status: early development.** On Windows x86_64 the native editor, the compiler from graphs to a GDExtension, Build and Run, and basic native debugging work. GAS_Core is not implemented. There is no release.

## What works today

A native desktop editor (Iced 0.14, wgpu) over an engine-independent Rust model, and an ahead-of-time compiler for its graphs.

- **Graph editing**: typed pins, execution and data connections, reroutes, multiple predecessors of one execution input, comment frames, multi-selection, clipboard, minimap, search across open graphs, back and forward between graphs, undo and redo.
- **Declarations**: variables and locals, functions with parameters and results (pure or not), structures, enumerations, nested collections, classes with inheritance and members imported from other documents, signals, macros and collapsed graphs.
- **Refactoring**: rename, signature and base-class changes, extract to function or macro, expand, find references and go to definition. A change that would remove something says what it removes before it is applied.
- **Diagnostics**: type and reference problems, unreachable nodes, paths that never return, locals read before they are assigned, missing values and waiting inside a function, each with a code and a location.
- **Documents**: versioned text format (`.fwdoc`), multiple open documents, recent files, recovery of unsaved work, detection of external changes and a reviewed three-way merge.
- **Compilation**: graphs become Rust source and a GDExtension library. There is no runtime VM. Arithmetic faults, evaluation order, signals, waits, references and collections behave as fixed in [docs/Compiler_Semantics_ADR.md](docs/Compiler_Semantics_ADR.md). What the compiler does not accept is reported at its node.
- **Build and Run**: Compile, Build (Debug or Release) and Run, in your Godot project or in the editor's sandbox. A library is activated only after the engine has loaded it. Installation writes its own files under `frameworks_generated`, registers the extension in `.godot/extension_list.cfg`, and can be repeated after an interruption. One session owns a project at a time. Godot's Debug export takes the Debug library and its Release export the Release one: run each profile once from the editor after the last change to the graphs. A profile that was not run is left out, and Godot warns that it found no library.
- **Debugging**: breakpoints on nodes, pause, continue, step into, over and out, and an instance filter. A run-time fault names its node.
- **Authoring environment**: Preferences checks Godot, Rust, the C++ build tools, the Windows SDK, the dependencies and the disk, installs the pinned toolchain and downloads the dependencies only after you agree, opens the official page for the rest, and says Ready only after a library has been built, loaded and called. Game builds run offline with a fixed lockfile and inherit no compiler flags or profile settings from the environment. It has not been tried on a machine that lacks these tools.
- **Verification**: more than 1,000 automated tests, a strict Clippy policy and a locked dependency graph.

## What does not work yet

- GAS_Core. It will be a direct port of [GAS_Engine](https://github.com/Malinicity/Godot_GAS_Engine/tree/89d829527a036e6b4610966087f993c6e98172b6).
- Some commands are shown disabled: the Export entries, Watches, Call Stack, Profiler, Build Settings and Clear Breakpoints. The debugger reads word-sized locals only.
- A node can have no executable line after optimization. A breakpoint there is reported as unavailable.
- There is no live link to an open Godot editor: Run starts the game itself.
- You export a finished game with Godot's exporter. The automated check covers a Windows debug and release export of a generated test game.
- The instance filter works in a method that reads its instance. Breakpoints in one that does not stop for every instance.
- Performance is measured on one machine. Generated code is within the canon's budget against handwritten Rust with the same checks; the time from a change to the running game has only a few samples. See [docs/Editor_Retest.md](docs/Editor_Retest.md).
- Screen-reader support on Windows is provided through AccessKit and verified with UI Automation; no full evaluation with Narrator or NVDA has been made. Display scales of 125% and 150% are verified on a single display; two displays with different scales have not been tried. Known limits are listed in [docs/editor-design.md](docs/editor-design.md).
- Windows x86_64 is the only platform. No parity with Unreal Blueprint is claimed.

## Repository layout

| Path | Contents |
|---|---|
| `crates/visual` | Graph model, semantics, authoring, history and the document format. No engine or UI dependencies. |
| `crates/compiler` | Lowers a document to Rust source. |
| `crates/builder` | Builds, checks, activates, installs and exports the generated library. |
| `crates/debugger` | Native debugger for generated libraries. |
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

In **Edit > Preferences** choose the Godot executable and, to run inside a game, its project folder (the one with `project.godot`). Without a choice the editor takes the engine from `GDRUST_GODOT_BIN` and the project from `FRAMEWORKS_PROJECT`, and otherwise runs its own sandbox project. Stop the game before changing that project's settings on disk. The first build compiles the Godot bindings and takes much longer than the next ones.

Game libraries are built offline. If a dependency has not been downloaded yet, or a tool is missing, the failed build offers **Set up authoring**, which opens the environment check in Preferences.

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

Build the extension and open the development project:

```powershell
cargo xtask editor --open
```

Run the full checks, including the native boundary:

```powershell
cargo xtask verify
```

Run the independent Windows export consumers (needs the Godot 4.8 export templates; pass `--templates PATH` if they are not in the default location):

```powershell
cargo xtask export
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
