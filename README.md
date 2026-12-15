# Frameworks

A modular Rust framework for Godot, designed to provide professional visual programming and a native Gameplay Ability System (GAS_Core).

Frameworks is in the design stage. Its intended visual programming system targets Unreal Blueprint-level usability and functional parity. GAS_Core will directly port the existing [GAS_Engine](https://github.com/Malinicity/Godot_GAS_Engine) to Rust.

## Technical canon

[Frameworks Technical Canon](docs/Frameworks_Canon.md) defines the architecture, engineering policies, product scope, and implementation roadmap.

The visual programming system and GAS_Core are intended to work independently or together. Orchestrator is a modeling reference, not a codebase to copy. No implementation or compatibility certification is claimed yet.

**The game must adapt to Frameworks and GAS_Core. Frameworks and GAS_Core must never be modified to adapt to a game.**
