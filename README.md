# Aleteo

A flappy-style arcade game made in **Godot 4.8** with [**Frameworks**](https://github.com/Malinicity/Frameworks),
entirely with **visual programming**. No GDScript and no hand-written Rust: the game logic lives in
Frameworks graphs, which are compiled ahead of time into a native Godot extension.

> **GAS_Core is not included.** Frameworks' Gameplay Ability System has not been implemented yet, so
> this game does not use it.

| ![Main menu](docs/screenshots/menu.jpg) | ![Collecting a star](docs/screenshots/star.jpg) |
|---|---|
| ![Autumn landscape](docs/screenshots/autumn.jpg) | ![Game over with a gold medal](docs/screenshots/game_over.jpg) |

## Play it (Windows x86_64)

1. Download [`Aleteo-Windows.zip`](Aleteo-Windows.zip) (on GitHub, open the file and press **Download**).
2. Extract everything into one folder.
3. Run `Aleteo.exe`. Keep the `.dll` next to it: the game does not start without it.

The executable is not code-signed, so Windows SmartScreen may warn you the first time.

## How to play

Fly between the rocks for as long as you can. Each pair of rocks you pass is worth one point.

| Action | Keyboard and mouse | Gamepad |
|---|---|---|
| Flap | `Space`, `Up` or left click | A |
| Pause | `Esc` or `P` | Start |

The gamepad bindings are set up but have not been tried on real hardware.

## Features

- Three difficulties: Relax, Normal and Expert, each with its own best score.
- Stars between the rocks, worth two extra points.
- The landscape changes every 10 points: grass, desert, autumn and snow.
- Bronze, silver and gold medals at 10, 20 and 40 points.
- Options for music, effects, fullscreen, vertical sync and camera shake.
- **English and Spanish**, switched from *Options > Language*. English is the default.
- Settings and best scores are saved automatically.

## What is in this branch

| Path | Contents |
|---|---|
| `game/graphs/aleteo.fwdoc` | All the game logic, as Frameworks visual graphs |
| `game/*.tscn`, `game/theme.tres` | Godot scenes and UI theme |
| `game/assets/` | Art, audio, fonts and the translation table |
| `Aleteo-Windows.zip` | The game, ready to play |

This branch holds only the game. Frameworks itself is on the
[`main`](https://github.com/Malinicity/Frameworks/tree/main) branch.

## Build it from source

You need Windows x86_64, [Godot 4.8](https://godotengine.org/) and, to export, its export templates.
Frameworks installs and checks the Rust tools it needs.

Get the framework and the game side by side:

```powershell
git clone https://github.com/Malinicity/Frameworks.git Frameworks
git clone -b Flappy-Birds --single-branch https://github.com/Malinicity/Frameworks.git Aleteo
cd Frameworks
```

The first time, open the editor, go to **Edit > Preferences**, choose your Godot executable and let it
set up the authoring environment:

```powershell
cargo run --locked -p editor
```

Then import the assets, and compile the graphs into the game:

```powershell
& "C:\path\to\Godot.exe" --headless --path ..\Aleteo\game --import
```

```powershell
cargo run --locked -p editor -- compile --project ..\Aleteo\game --godot "C:\path\to\Godot.exe" --profile debug --trust
```

To export your own executable:

```powershell
cargo run --locked -p editor -- export --project ..\Aleteo\game --godot "C:\path\to\Godot.exe" --profile release --preset "Windows Desktop" --output C:\path\to\build\Aleteo.exe --trust
```

`--trust` allows Frameworks to run the engine and the code of the project, so use it only with
projects whose origin you know.

## License

Licensed under the **Mozilla Public License 2.0**, the same license as Frameworks. See
[LICENSE](LICENSE). Art and audio by other authors are CC0, and the engine and libraries keep their
own licenses: see [THIRD_PARTY.md](THIRD_PARTY.md).
