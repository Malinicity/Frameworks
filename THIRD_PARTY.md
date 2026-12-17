# Third-party notices

Original Frameworks material is governed by the root LICENSE. Third-party components retain their terms.

- [GAS_Engine](https://github.com/Malinicity/Godot_GAS_Engine/tree/89d829527a036e6b4610966087f993c6e98172b6) is the authorized first-party port source; preserve its applicable [notices](https://github.com/Malinicity/Godot_GAS_Engine/blob/89d829527a036e6b4610966087f993c6e98172b6/THIRD_PARTY.md). No GAS code is transferred in the native boundary implementation.
- [Godot 4.8](https://github.com/godotengine/godot/tree/4.8-stable) is the external engine target (MIT).
- [godot-rust 0.5.6](https://github.com/godot-rust/gdext/tree/v0.5.6) is a dependency (MPL-2.0 per crate manifest). Preserve applicable notices and satisfy covered-file source obligations before distributing binaries. Verify the complete resolved dependency graph before distribution.
- [Orchestrator](https://github.com/CraterCrash/godot-orchestrator/tree/92d72754989e5367a470b29718b46c2d6ed12033) and Unreal Blueprint are behavioral references only. No upstream code, tests or assets incorporated.

- Iced 0.14.0 (MIT), editor-only native UI, [upstream](https://github.com/iced-rs/iced/tree/0.14.0). Its resolved transitive licenses must be reviewed before distribution.
- allocation-counter 0.8.1, test-only memory allocation measurement, [crate](https://crates.io/crates/allocation-counter). No game/runtime dependency.

- AccessKit, editor-only (Windows): `accesskit` 0.25.2, `accesskit_consumer` 0.39.3 and `accesskit_windows` 0.35.3, each `MIT OR Apache-2.0`, [upstream](https://github.com/AccessKit/accesskit). They publish the editor's UI Automation tree so that screen readers can read the canvas. Resolved transitive crates they added to the lockfile: `uuid` 1.29.3 (`Apache-2.0 OR MIT`), `hashbrown` 0.17.2, `static_assertions` 1.1.0, and the `windows` 0.62.2 family (`windows-core`, `-collections`, `-future`, `-implement`, `-interface`, `-link`, `-numerics`, `-result`, `-strings`, `-threading`), all `MIT OR Apache-2.0`; `windows` 0.58.0 was already present. Nothing here reaches the game or the GDExtension: the dependency is in the `editor` crate only.
  - Source files of all three AccessKit crates state that they derive from Chromium's accessibility abstraction, copyright The Chromium Authors, under the BSD 3-clause licence kept upstream in `LICENSE.chromium`. Distributing the editor in binary form requires reproducing that copyright notice, the three conditions and the disclaimer with it, in addition to the MIT or Apache-2.0 notice chosen for the crates. This obligation is recorded here and is not yet satisfied by any distribution, because no editor binary is distributed.
