# Frameworks

**Draw your game's logic. Ship it as native code.**

Frameworks is a desktop application for making [Godot](https://godotengine.org/) 4.8 games. You build behavior as graphs: what happens, under which conditions, and what follows. Frameworks turns what you drew into Rust, compiles it, and your game loads it as a native library. No interpreter walks your graphs while the game runs, and there is no script to write.

```text
your graphs  →  Rust source  →  native library  →  your Godot game
```

At its heart are two things that work on their own or together: **visual programming** and **GAS_Core**, a gameplay ability system written in Rust. Items, quests, dialogues, state trees and spatial queries join in when a game needs them.

> **Version 1.0.4.** Native on Windows x86_64 and on Linux x86_64 (the `Frameworks-Linux` branch). [What works today, and what does not](docs/Status.md).

## See it in a game

Frameworks provides complete, playable reference projects designed to teach developers how real games are assembled, from core gameplay mechanics to interconnected production systems. These projects are not merely ports, but enhanced educational implementations that demonstrate practical game development with Frameworks.

**Aleteo** is a complete flappy-style game made with Frameworks: menus, three difficulties, saved best scores, four landscapes, sound, and English and Spanish. It has **574 nodes, no GDScript and no handwritten Rust.**

[![Main menu of Aleteo](https://github.com/Malinicity/Frameworks/blob/Flappy-Birds/docs/screenshots/menu.jpg?raw=true)](https://github.com/Malinicity/Frameworks/tree/Flappy-Birds)

[Play it and read its graphs](https://github.com/Malinicity/Frameworks/tree/Flappy-Birds) on the `Flappy-Birds` branch.

**OpenRPG** rebuilds [GDQuest's Open RPG](https://github.com/gdquest-demos/godot-open-rpg) demo in Frameworks: exploration, dialogue, puzzles and quests, with fights in active time battle on GAS_Core and a save slot the original does not have. It has **1,650 nodes, no GDScript and no handwritten Rust.**

[Play it and read its graphs](https://github.com/Malinicity/Frameworks/tree/OpenRPG) on the `OpenRPG` branch.

**Bravery** is a 2D action RPG made with Frameworks: side-view combat with a skill tree and bosses, quests and branching dialogue, a shop, crafting and storage, save slots, and English and Spanish. It has **16,225 nodes, no GDScript and no handwritten Rust.**

[Open it and read its graphs](https://github.com/Malinicity/Frameworks/tree/2D-RPG) on the `2D-RPG` branch.

**Aura** is a 3D action RPG made with Frameworks, a remake of the project from Stephen Ulibarri's Unreal Engine course: two dungeons, spells and attributes on GAS_Core, save slots, and English and Spanish text. It combines graphs with Rust modules and has **no GDScript**.

[Open it and read its graphs](https://github.com/Malinicity/Frameworks/tree/Aura) on the `Aura` branch.

## What you can do with it

**Draw logic and watch it run.** Place nodes, wire them, press Run. In a Debug build the path the game takes lights up on the graph. Stop at a breakpoint and read the values where they are.

**Give your characters abilities.** Attributes, effects, costs, cooldowns and ranks, without building that machinery again for every game.

**Tell a story.** Items and quests come as tables, and branching dialogues are written line by line in their own panel.

**Let characters decide.** State trees say what a character is doing, and spatial queries find where it should go.

**Animate and build menus.** Animation state machines and a widget designer with a preview, both compiled into your game.

**Bring in your media.** *File › Import File…* takes a picture, sound, model, font or `.ogv` video from anywhere on your disk into the project. Pictures and sounds can then live inside the scenes that use them; a video stays a file of the project.

**Make your own editor tools.** A graph can change scenes and resources; you see what it would change before anything is written, and you can undo it.

**Write Rust where a graph is not enough.** Modules in your project's `rust_modules/` folder are compiled into the same library, and their classes are offered to your graphs.

**Bring a project you already have.** Frameworks reads an existing Godot project and shows what it would add before it writes anything. Its scripts stay as they are and are not translated: here a game's code is graphs and Rust.

**Ship it.** Export your game from the editor or from a command line.

## Try it

**On Windows**, download `FrameworksSetup` from the [releases](https://github.com/Malinicity/Frameworks/releases) and run it. It installs what your computer lacks, after showing you the license terms.

**From source**, on Windows or Linux:

You need [Git](https://git-scm.com/), [Rust](https://rustup.rs/) through rustup, and Godot 4.8. Then:

- **Windows x86_64**: Visual Studio Build Tools with *Desktop development with C++* and a Windows SDK.
- **Linux x86_64**: GLIBC 2.44 or newer, a Wayland or X11 desktop, a Vulkan or OpenGL driver, and `gcc` with the glibc development files. Add `-b Frameworks-Linux` to the clone command.

```shell
git clone https://github.com/Malinicity/Frameworks.git
cd Frameworks
cargo xtask editor --godot "<path to Godot 4.8>" --open
```

The editor opens on a welcome screen. Choose **New Project**, pick 2D or 3D, and start on your first graph. If your machine is missing something, **Preferences** tells you what and helps you set it up. The first build takes a while; the next ones do not take nearly as long.

## Connect an AI agent

Frameworks has an MCP server built in: an AI agent can read, edit, compile, run, test and debug your project, bring media into it and compose its scenes. There is nothing else to install, your client starts it. With Claude Code on Windows, after installing Frameworks:

```powershell
claude mcp add frameworks -- "$env:LOCALAPPDATA\Programs\Frameworks\editor.exe" mcp --project "C:\Games\Garden" --allow-all --godot "C:\Godot\Godot_v4.8-stable_win64.exe"
```

Codex and GitHub Copilot take the same line with `codex mcp add` and `copilot mcp add`; Antigravity reads it from its `mcp_config.json`. Use the folder of your own game and the path of your Godot 4.8. Without an `--allow-` flag an agent can only read; `--allow-all` grants them all. Building and running also need the project to be trusted: allow it in the editor first. The manual has each client's file and every flag, under *Register it in an MCP client*, and [the skill](docs/SKILL.md) teaches an agent every tool.

## Where to go next

| If you want to | Read |
|---|---|
| Learn Frameworks step by step | The manual: **Help › Documentation** (F1) in the editor, or `docs/manual/index.html` |
| Know what works today and what does not | [Status](docs/Status.md) |
| Build, test, package or export from a terminal | [Developing Frameworks](docs/Development.md) |
| Drive a project from a program or an AI agent | [The machine interface](docs/llms.md) and its [skill](docs/SKILL.md) |
| Use the ability system from Rust | [GAS_Core API](docs/GAS_Core_API.md) |
| Move a game from GAS_Engine | [Migrating from GAS_Engine](docs/GAS_Migration.md) |

## What we hold to

- **The game adapts to Frameworks, never the other way round.**
- What you do not draw, you write in Rust. There is no second language.
- Graphs are compiled, never interpreted.
- When something cannot be built, you are told at the node that causes it.

## License

Frameworks is licensed under the [Mozilla Public License 2.0](LICENSE). Third-party material keeps its own license: see the [third-party notices](THIRD_PARTY.md).
