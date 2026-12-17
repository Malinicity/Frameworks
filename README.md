# Frameworks

A Rust-first framework for Godot 4.8: professional visual programming compiled ahead of time to native code, and a native Gameplay Ability System (GAS_Core).

> **Status: early development.** The native visual editor and its semantic model are working. The compiler, the Godot integration for authored graphs and GAS_Core are not implemented yet. There is no release.

## What works today

A native desktop editor (Iced 0.14, wgpu) over an engine-independent Rust model:

- **Graph editing** — typed pins, execution and data connections, reroutes, multiple predecessors of one execution input, comment frames, multi-selection, clipboard, minimap, search across open graphs, back and forward between graphs, undo and redo.
- **Declarations** — variables and locals, functions with parameters and results (pure or not), structures, enumerations, nested collections, classes with inheritance and members imported from other documents, signals, macros and collapsed graphs.
- **Refactoring** — rename, signature and base-class changes, extract to function or macro, expand, find references and go to definition. A change that would remove something says what it removes before it is applied.
- **Diagnostics** — type and reference problems, unreachable nodes, paths that never return, locals read before they are assigned, missing values and waiting inside a function, each with a code and a location.
- **Documents** — versioned text format (`.fwdoc`), multiple open documents, recent files, recovery of unsaved work, detection of external changes and a reviewed three-way merge.
- **Verification** — more than 700 automated tests across the model and the editor, strict Clippy policy and a locked dependency graph.

## What does not work yet

- Compiling graphs to Rust or to a GDExtension. The *Generated Rust* panel is a preview.
- Run, Stop and the debugger, and any live connection to a Godot editor.
- GAS_Core. It will be a direct port of [GAS_Engine](https://github.com/Malinicity/Godot_GAS_Engine/tree/89d829527a036e6b4610966087f993c6e98172b6).
- Screen-reader support on Windows is provided through AccessKit and verified with UI Automation; no full evaluation with Narrator or NVDA has been made. Display scales of 125% and 150% are verified on a single display; two displays with different scales have not been tried. Known limits are listed in [docs/editor-design.md](docs/editor-design.md).
- Platforms other than Windows x86_64. No parity with Unreal Blueprint is claimed.

## Repository layout

| Path | Contents |
|---|---|
| `crates/visual` | Graph model, semantics, authoring, history and the document format. No engine or UI dependencies. |
| `crates/editor` | The native Iced editor. |
| `crates/godot` | The GDExtension boundary (gdext 0.5.6, bindings generated from Godot 4.8). |
| `xtask` | Local build and verification commands. |
| `project` | Godot development project. |
| `docs` | Technical canon, editor design and verification records. |

## Getting started

Requirements: Windows x86_64, Git, Rust through rustup (the repository pins 1.100.1) and Visual Studio Build Tools with *Desktop development with C++* and a Windows SDK. Godot is **not** needed to build or run the editor.

```powershell
git clone https://github.com/Malinicity/Frameworks.git
```

```powershell
cd Frameworks
```

```powershell
cargo run --locked -p editor
```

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

`cargo xtask visual` checks formatting, source limits and policy, Clippy and the tests of `visual`, `editor` and `xtask`. It does not build or run anything that needs Godot. Hosted CI is suspended; verification runs locally.

## Working with Godot

The native boundary needs Godot 4.8 stable (Steam or official). The xtask commands look for it in this order: `--godot <path>`, `GDRUST_GODOT_BIN`, `GODOT_EXE`, the standard Steam installation, then `PATH`.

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
- No `unwrap`/`expect` or formatting macros, and no source file over 450 lines.

The full rules, scope and roadmap are in the [technical canon](docs/Frameworks_Canon.md). The approved interface reference is [docs/Frameworks_Mockup.html](docs/Frameworks_Mockup.html).

## License

[Frameworks Community Use License 1.0](LICENSE) permits royalty-free unmodified use in personal and commercial games. Modification and derivative-framework rights require a separate [Commercial Modification License](COMMERCIAL-LICENSE.md). See [third-party notices](THIRD_PARTY.md). Source-available, not OSI-approved open source.

**The game must adapt to Frameworks and GAS_Core. Frameworks and GAS_Core must never be modified to adapt to a game.**
