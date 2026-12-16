# Frameworks

A modular Rust framework for Godot, designed for professional visual programming and a native Gameplay Ability System (GAS_Core).

[Technical canon](docs/Frameworks_Canon.md) defines architecture, policies, product scope and roadmap. GAS_Core will directly port [GAS_Engine](https://github.com/Malinicity/Godot_GAS_Engine/tree/89d829527a036e6b4610966087f993c6e98172b6). Orchestrator is a modeling reference, not a codebase to copy.

The selected visual workspace is Iced 0.14.0 ([design](docs/editor-design.md)); Rust-first visual, code-first and hybrid authoring target Godot 4.8. The first native Iced editor implements in-memory graph editing and delta history. Godot process integration, persistent documents, full approved UI parity and native graph compilation remain open. The native boundary implementation is under verification; no Blueprint parity, completed GAS port or platform certification is claimed.

## Development

The maintainer's Windows PC is the development and verification environment. The coding agent publishes cohesive updates to the repository; the maintainer pulls and runs verification from the RustRover terminal. Hosted CI is suspended by owner decision; no automatic or manual GitHub Actions workflow is active in this repository. Reintroduce hosted verification only with explicit owner authorization. All existing verification requirements remain in force.

Frameworks is Rust-only for implementation and development tooling. No Python installation, scripts, packages or runtime dependencies are required or permitted. PowerShell is an optional interactive terminal only; no PowerShell, batch, Python or other scripting files implement development tooling. GDScript is used for generated Godot code and engine integration fixtures, not as the implementation of Frameworks.

Requirements: Windows x86_64, Git, Rust via rustup (the repository pins Rust 1.100.1), Visual Studio Build Tools with Desktop development with C++ and Windows SDK, and Godot 4.8 stable (Steam or official). Close the Frameworks Godot project before rebuilding the DLL. The pinned gdext 0.5.6 generator uses its supported api-custom feature to generate bindings directly from Godot 4.8, including the native interface; there is no prebuilt 4.7 API fallback. The Rust xtask build, lint and test commands that involve Godot locate and validate the exact 4.8 editor and pass it to Cargo as GDRUST_GODOT_BIN. Direct Cargo commands and IDE builds do not execute xtask and must inherit GDRUST_GODOT_BIN themselves.

Clone once:

```powershell
git clone https://github.com/Malinicity/Frameworks.git
cd Frameworks
```

Strict compiler warnings and Clippy restrictions apply across the workspace, including tooling and tests. No unwrap/expect variants or formatting macros. Run `cargo lint` for the standalone lint check; full verification invokes the same Rust lint function. It runs Clippy on the locked workspace plus a minimal first-party source check for formatting macros generated internally by gdext.

For each update, run from the repository root:

```powershell
git pull --ff-only
cargo xtask visual
```

The visual command checks formatting and first-party source limits/policy, Clippy and tests for visual, editor and xtask with the committed lock. It does not resolve or rebuild Godot and reports Godot, GUI and export NOT_RUN. Use it for isolated editor work. Full `cargo xtask verify` remains mandatory for changes to the native boundary and before integration acceptance; `cargo xtask export` retains full independent export coverage. Do not treat the scoped result as full verification.

### RustRover and direct Cargo builds

Configure the user environment once before running RustRover's Build/Rebuild/Test actions. For the standard Steam installation (adjust the executable path if Godot is installed elsewhere), run the following interactive PowerShell commands:

```powershell
$godot = 'C:\Program Files (x86)\Steam\steamapps\common\Godot Engine\godot.windows.opt.tools.64.exe'
if (-not (Test-Path -LiteralPath $godot -PathType Leaf)) { throw 'Godot executable not found' }
& $godot --version
[Environment]::SetEnvironmentVariable('GDRUST_GODOT_BIN', $godot, 'User')
$env:GDRUST_GODOT_BIN = $godot
```

Confirm the version is 4.8 stable before proceeding. Fully exit RustRover and its launcher (including JetBrains Toolbox if used), then reopen the IDE. A new terminal inside an old IDE process may still inherit the old environment. Verify the variable in the new IDE terminal with `$env:GDRUST_GODOT_BIN`, then run:

```powershell
cargo build --locked --workspace
cargo test --locked --workspace --all-features
```

The IDE's Cargo actions must inherit that same variable. If the launcher retains a stale environment, sign out and back in to Windows, or set GDRUST_GODOT_BIN explicitly in the Cargo run configuration. Do not commit a machine-specific absolute path to Cargo configuration. No dependency changes, API fallback or cache deletion are needed for this configuration error.

The Rust runner uses explicit --godot first, then GDRUST_GODOT_BIN, then GODOT_EXE, then the standard Steam installation or Godot on PATH. The absolute configured GDRUST_GODOT_BIN path is preserved for the child Cargo process to avoid unnecessary environment fingerprint changes. Native xtask commands still validate Godot 4.8 stable. An explicit override is available:

```powershell
cargo xtask verify --godot "C:\path\to\Godot.exe"
```

Build the editor and open the development project without waiting for the full regression suite:

```powershell
cargo xtask editor --open
```

The editor command is a build, not an acceptance test. The verify command runs all current automated checks and prints a scoped result. Share `artifacts/local/verify.log` and any failing engine log from the same directory. Cargo reuses local artifacts; do not routinely delete target or .godot. The Iced dependency graph is committed in Cargo.lock, as resolved by Cargo in CI run 49629207481. Normal verification uses the committed lock. The last hosted run passed it; each new revision must still be checked locally. The first build downloads and compiles dependencies; subsequent builds reuse local artifacts. Verification uses locked dependencies.

The verification command also executes a real breakpoint on the mapped line of a generated script in a project that has no Frameworks extension. Install Godot 4.8 export templates to execute the independent Windows debug and release consumers (generated-only and native):

```powershell
cargo xtask export
```

For templates outside the default Godot installation, pass `--templates PATH`. The maintainer executes this command locally when export verification is required. The last hosted run, [49632317613](https://github.com/Malinicity/Frameworks/actions/runs/49632317613), passed the automated checks and exports at revision 48410defccd377d8da697a23685c8d0472153613; GUI was NOT_RUN. This is historical evidence, not a substitute for validation of a subsequent revision. Exported executables are verification fixtures under `artifacts/local/consumer`, not distribution packages. Actual GUI observation and release certification remain separate. The supported Rust minimum is the verified pinned 1.100.1 toolchain; no lower version is certified.


Open the independent native editor (not the HTML reference):

```powershell
cargo run --locked -p editor
```

The current editor uses an editable sample graph; unavailable engine/build actions are disabled. It is not yet a release or complete visual match. See [approved interactive reference](docs/Frameworks_Mockup.html) and [design](docs/editor-design.md).

## License

[Frameworks Community Use License 1.0](LICENSE) permits royalty-free unmodified use in personal and commercial games. Modification and derivative-framework rights require a separate [Commercial Modification License](COMMERCIAL-LICENSE.md). See [third-party notices](THIRD_PARTY.md). Source-available, not OSI-approved open source.

**The game must adapt to Frameworks and GAS_Core. Frameworks and GAS_Core must never be modified to adapt to a game.**
