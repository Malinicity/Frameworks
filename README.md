# Frameworks

A modular Rust framework for Godot, designed for professional visual programming and a native Gameplay Ability System (GAS_Core).

[Technical canon](docs/Frameworks_Canon.md) defines architecture, policies, product scope and roadmap. GAS_Core will directly port [GAS_Engine](https://github.com/Malinicity/Godot_GAS_Engine/tree/89d829527a036e6b4610966087f993c6e98172b6). Orchestrator is a modeling reference, not a codebase to copy.

The native boundary implementation is under verification; no Blueprint parity, completed GAS port or platform certification is claimed.

## Development

Windows x86_64, Rust 1.100.1 (MSVC), Godot 4.7.2. Run from the repository root:

```powershell
cargo xtask check
cargo xtask test
pwsh -File tooling/verify.ps1 -Godot "C:\path\to\Godot_v4.7.2-stable_win64_console.exe"
```

The verification project is not a distribution package. Open it in Godot after verification to inspect the native Frameworks control. The script builds the editor and runtime variants separately.

## License

[Frameworks Community Use License 1.0](LICENSE) permits royalty-free unmodified use in personal and commercial games. Modification and derivative-framework rights require a separate [Commercial Modification License](COMMERCIAL-LICENSE.md). See [third-party notices](THIRD_PARTY.md). Source-available, not OSI-approved open source.

**The game must adapt to Frameworks and GAS_Core. Frameworks and GAS_Core must never be modified to adapt to a game.**
