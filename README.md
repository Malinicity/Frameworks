# Frameworks

**Draw your game's logic. Ship it as native code.**

Frameworks is a desktop application for making [Godot](https://godotengine.org/) 4.8 games. You build behavior as graphs: what happens, under which conditions, and what follows. Frameworks turns what you drew into Rust, compiles it, and your game loads it as a native library. No interpreter walks your graphs while the game runs, and there is no script to write.

```text
your graphs  →  Rust source  →  native library  →  your Godot game
```

At its heart are two things that work on their own or together: **visual programming** and **GAS_Core**, a gameplay ability system written in Rust. Items, quests, dialogues, state trees and spatial queries join in when a game needs them.

> **Early development.** Native on Windows x86_64 and on Linux x86_64 (the `Frameworks-Linux` branch), and there is no release yet. [What works today, and what does not](docs/Status.md).

## See it in a game

**Aleteo** is a complete flappy-style game made with Frameworks: menus, three difficulties, saved best scores, four landscapes, sound, and English and Spanish. It has **574 nodes, no GDScript and no handwritten Rust.**

[![Main menu of Aleteo](https://github.com/Malinicity/Frameworks/blob/Flappy-Birds/docs/screenshots/menu.jpg?raw=true)](https://github.com/Malinicity/Frameworks/tree/Flappy-Birds)

[Play it and read its graphs](https://github.com/Malinicity/Frameworks/tree/Flappy-Birds) on the `Flappy-Birds` branch.

## What you can do with it

**Draw logic and watch it run.** Place nodes, wire them, press Run. In a Debug build the path the game takes lights up on the graph. Stop at a breakpoint and read the values where they are.

**Give your characters abilities.** Attributes, effects, costs and cooldowns, without building that machinery again for every game.

**Tell a story.** Items, quests and branching dialogues come as tables and dialogue graphs.

**Let characters decide.** State trees say what a character is doing, and spatial queries find where it should go.

**Animate and build menus.** Animation state machines and a widget designer with a preview, both compiled into your game.

**Make your own editor tools.** A graph can change scenes and resources; you see what it would change before anything is written, and you can undo it.

**Write Rust where a graph is not enough.** Modules in your project's `rust_modules/` folder are compiled into the same library, and their classes are offered to your graphs.

**Bring a project you already have.** Frameworks reads an existing Godot project and shows what it would add before it writes anything. Its scripts stay as they are and are not translated: here a game's code is graphs and Rust.

**Ship it.** Export your game from the editor or from a command line.

## Try it

You need [Git](https://git-scm.com/) and [Rust](https://rustup.rs/) through rustup, and to run what you make, Godot 4.8. Then:

- **Windows x86_64**: Visual Studio Build Tools with *Desktop development with C++* and a Windows SDK.
- **Linux x86_64**: GLIBC 2.44 or newer, a Wayland or X11 desktop, a Vulkan or OpenGL driver, and `gcc` with the glibc development files. Add `-b Frameworks-Linux` to the clone command.

```shell
git clone https://github.com/Malinicity/Frameworks.git
cd Frameworks
cargo run --locked -p editor
```

The editor opens on a welcome screen. Choose **New Project**, pick 2D or 3D, and start on your first graph. If your machine is missing something, **Preferences** tells you what and helps you set it up. The first build takes a while; the next ones do not take nearly as long.

## Where to go next

| If you want to | Read |
|---|---|
| Know what works today and what does not | [Status](docs/Status.md) |
| Build, test, package or export from a terminal | [Developing Frameworks](docs/Development.md) |
| Drive a project from a script or an AI agent | [The machine interface](docs/llms.md) and its [skill](docs/SKILL.md) |
| Know how a graph behaves once compiled | [Compiler semantics](docs/Compiler_Semantics_ADR.md) |
| Use the ability system from Rust | [GAS_Core API](docs/GAS_Core_API.md) |
| Design state trees and queries | [States_Core design](docs/States_Core_Design_ADR.md) |
| See how the editor is meant to look and feel | [Editor design](docs/editor-design.md) and the [interface mockup](docs/Frameworks_Mockup.html) |
| Read the rules and the roadmap | [Technical canon](docs/Frameworks_Canon.md) |

## What we hold to

- **The game adapts to Frameworks, never the other way round.**
- What you do not draw, you write in Rust. There is no second language.
- Graphs are compiled, never interpreted.
- When something cannot be built, you are told at the node that causes it.

## License

Frameworks is licensed under the [Mozilla Public License 2.0](LICENSE). Third-party material keeps its own license: see the [third-party notices](THIRD_PARTY.md).
