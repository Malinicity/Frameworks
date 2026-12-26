# Frameworks on Linux: implementation plan

**Status:** approved by the owner on 2026-12-26; implementation in progress, local only (no commit, no push).
**Owner decision, 2026-12-26:** this is not a migration that keeps both systems. There are two separate versions: the Windows one, which already exists and is kept outside this tree, and this one, which is Linux only. Windows code, tests and configuration are removed as each part is replaced. Every guarantee a Windows test held gets a Linux test.
**Base:** `dda6ab4` on `main`, canon 5.19. **Written:** 2026-12-26.
**Machine:** CachyOS x86_64, kernel 7.4.0-3, COSMIC on Wayland, RTX 4080 SUPER (NVIDIA 620.85.02), Rust 1.100.1, Godot 4.8.stable.arch_linux (distribution package), official 4.8 Linux export templates (SHA-512 verified).

## 0.1 Measured starting point

| Check, unmodified source | Result |
|---|---|
| Tests of `visual`, `compiler`, `gas_core`, `inventory_core`, `quest_core`, `dialogue_core`, `states_core`, `snapshot`, `xtask` | 1452 passed, 2 failed (both about Windows programs), 6 ignored |
| Build of `godot_adapter`, `gas_godot`, `rpg_godot`, `states_godot`, `action_sample` | PASS; libraries not yet loaded in Godot |
| `debugger` | FAIL: does not compile (11 errors) |
| `editor` | FAIL: winit has no Linux backend enabled |

On a temporary copy with placeholder patches (debugger left out, file locking faked), `builder` and `editor` compiled, the editor process stayed up for 10 seconds (its window was not inspected), and their unit tests gave 1150 passed, 57 failed. This shows the size of the gap; it verifies nothing about the product.

**Keep in place:** `crates/builder/tests/graph_members.rs:22` and `routes.rs:23` compile files from `artifacts/retest/` into tests, so the builder test targets cannot build without that folder.

## 0.2 Written rules this work contradicts

Approved by the owner; written into the named files before the code.

| Where | Said | Says now |
|---|---|---|
| Canon 1.1, *Supported build* | Windows x86_64 MSVC | Linux x86_64 (`x86_64-unknown-linux-gnu`) |
| Canon 1.1, last mandate | Windows is primary; do not require Linux | Linux is the only environment; no WSL, Docker or paid service |
| Canon 1.1, *Authoring*; 5.3.2 | MSVC build tools and Windows SDK | The system C compiler driver, linker and C library |
| Canon 4.1, execution policy | The maintainer's Windows PC | The maintainer's Linux PC |
| Canon 5.3, *Distribution* | Initial Windows | Initial Linux x86_64 |
| `docs/Compiler_Semantics_ADR.md`, *Platforms* | Windows x86_64 only | Linux x86_64 only |
| `claude.md` sections 5, 11, 17 | Windows toolchain and paths, `robocopy` | Linux toolchain and paths; OpenRPG stays frozen |

## 0.3 Decisions

| # | Subject | Decided |
|---|---|---|
| 1 | Windows code | Removed; this version is Linux only |
| 2 | Rule changes of 0.2, dependencies of section 6 | Approved |
| 3 | Git | Work stays local; no commit, push or branch until the owner asks |
| 4 | Godot | The distribution build for development; certification uses the official 4.8 download |
| 5 | Newest glibc an exported game may require | 2.44 (owner decision of 2026-12-26; approved as 2.35); the check reports the version a library needs (section 2.7) |
| 6 | Linux file locks are advisory (table in 2.2.5) | Accepted: they bind Frameworks processes; other writers are detected, not stopped |
| 7 | Linux Debug exports carry local folder paths | Accepted for now |
| 8 | Result of a game killed by a signal | `128 + signal` |

## 0.4 Size (estimates from the sections, not measured)

| Area | New or changed lines |
|---|---|
| Debugger (section 1) | about 2,800 new, plus about 500 of tests; the Windows backend is deleted |
| Building and exporting (section 2) | about 1,900 |
| Editor (section 3) | about 600 |
| Tools and generated code (section 4) | about 400 |

## 0.5 Rules for every work package

- Rust only: no shell or Python. Utilities (`xdg-open`, `kill`) are invoked directly.
- Production files at most 450 lines; no `unwrap`, `expect` or formatting macros; warnings denied.
- `unsafe` only at a justified foreign boundary; the editor keeps `forbid(unsafe_code)`.
- Every guarantee that a Windows test held gets a Linux test. A Windows test is deleted only with its replacement in place, or when what it guards cannot exist on Linux, and that is said.
- No `cfg(windows)` or `cfg(unix)` branches and no per-system modules: the code is Linux code.
- A capability that is missing on Linux says so where it is used. No silent fallback.
- Reference-first (canon 2.5) before each design change, recorded once.
- Evidence goes to `docs/Editor_Retest.md` and `artifacts/retest/`, as `PASS`, `FAIL` or `NOT_RUN`.
- Observable changes are tried in the real application with computer control; no probes (`claude.md` 10). The boundary experiments of canon 5.5 are kept as regression tests.
- Subagents only when the owner asks, for that task, within the limits of `claude.md` 4.
- No roadmap phase names or numbers in code, tests, paths or branch names.

## 0.6 Order of work

Each step ends with its check passing; the next one does not start on a red one.

| Outcome, in this order | Sections and packages | Gate |
|---|---|---|
| Rules written | 0.2 | Owner approval recorded |
| Everything compiles; personal data and state folder correct | 1 (compiles, host answers), 2 (names, processes, holds), 3 (opens, state folder, privacy) | `cargo build --locked -p editor`, core tests |
| A graph becomes a loaded `.so` | 2 (environment, portability and symbols) | Engine tests of the builder |
| Run starts, logs and stops a game; until then Run says there is no debugger | 1 (tracer core) | `studio::run` launch tests |
| The editor is right on the desktop | 3 | Editor tests and trial on screen |
| Breakpoints, stepping, values, profiler | 1 (rest) | Debugger tests, canon 17 cases |
| Export and package | 2 (export), 4 | `cargo xtask export`, `package` |
| Closing | 5 | Full list of section 5 |

## 1. Native debugger

Paths below are in `crates/debugger/src` unless stated. **[H]** marks a hypothesis (not verified by a build or run). The Windows backend is deleted; its session behavior is the contract the Linux one keeps.

### 1.1 Current state

About 5,300 lines. On Linux the crate does not compile (0.1): `session` is unconditional (`lib.rs:24`) but imports `sys`, `passes`, `watch`, which are Windows-only (`lib.rs:22-30`), and `Session` is exported twice (`lib.rs:47`, `lib.rs:61`). The session modules also import `std::os::windows`. `other.rs` is the refusing stub.

Consumers: `crates/editor` (`studio/run/**`, mainly `worker.rs:180-384` and `launch.rs:144-151`) and `crates/builder` (`environment/disk.rs:12`, only `free_bytes`; normal dependency in `builder/Cargo.toml:16`).

| Primitive | Where used | Linux equivalent |
|---|---|---|
| Start under debugger: `DEBUG_ONLY_THIS_PROCESS`, `_NO_DEBUG_HEAP` | `session.rs:35-38,140` | `PTRACE_TRACEME` in `pre_exec`; options `TRACECLONE\|TRACEEXEC\|TRACEFORK\|TRACEVFORK\|EXITKILL`. No debug heap exists. |
| Debug events (`WaitForDebugEvent`) | `sys.rs:128` | `waitpid(-1, __WALL\|__WNOTHREAD\|WNOHANG)` with backoff |
| Continue (`DBG_CONTINUE` / not handled) | `sys.rs:145` | `PTRACE_CONT` per thread, signal 0 or the pending signal |
| Read and write memory | `sys.rs:155,172` | `/proc/<pid>/mem` through `std::fs::File` (safe; writes read-only text) |
| Instruction cache flush | `sys.rs:172-190` | none needed on x86_64 |
| Break (`DebugBreakProcess`) | `sys.rs:192` | `tgkill(pid, main_tid, SIGSTOP)`, swallowed |
| Suspend and resume thread | `sys.rs:231-256` | a "held" flag in the tracer's thread table |
| Thread context, trap flag | `sys.rs:257-362`, `session.rs:39` | `PTRACE_GETREGS`/`SETREGS`; `PTRACE_SINGLESTEP` replaces the TF bit |
| Breakpoint byte `int3` | `session.rs:40`, `session/traps.rs` | same; Linux reports rip after the byte, `sys` subtracts 1 |
| Symbol engine start, load, unload | `sys/symbols.rs:190-233` | DWARF and ELF index per loaded module |
| Line to address, address to line | `sys/symbols.rs:260,278` | DWARF line programs |
| Function name, static address | `sys/symbols.rs:318,328` | `DW_TAG_subprogram`, `DW_TAG_variable` with `DW_OP_addr` |
| Locals and type size | `sys/symbols.rs:354`, `session.rs:41-42,273-300` | `DW_AT_location`, `DW_AT_frame_base`, `DW_AT_byte_size` |
| Stack walk (`StackWalk64`) | `sys.rs:321`, `sys/symbols.rs:163` | CFI from `.eh_frame` of every mapped module |
| Module of address | `sys/symbols.rs:184` | ranges from `/proc/<pid>/maps` |
| Module load and unload events, file path | `session/events.rs:236`, `sys.rs:197-215` | breakpoint on `ld.so` `_dl_debug_state`, then diff `maps` |
| Process listing | `sys/host.rs:55` | `/proc/[0-9]*/stat` and `/proc/<pid>/exe` |
| Free space | `sys/host.rs:43` | `statvfs`: `f_bavail * f_frsize` |
| Path rules (case-insensitive, `\`) | `session.rs:378`, `session/stepping.rs:26` | case-sensitive on Linux |
| Return and call detection (`C3`, `C2`, `rsp-8`) | `session/stepping.rs:234,296` | unchanged (same ISA) **[H]** |

Already portable: `passes.rs`, `watch.rs`, `inspect.rs`, `profile.rs`, `shown.rs`, `waits.rs`, `session/{traps,walk,judge,waits,shown}.rs` logic. They reach the target only through `sys::{read, write, symbol_address}`.

Host facts verified: `/proc/sys/kernel/yama/ptrace_scope` = 1; `/usr/bin/godot` is a stripped, dynamically linked PIE; glibc 2.44 `ld.so` exports `_dl_debug_state`.

### 1.2 Design

**Boundary.** Session logic stays. Everything that talks to the system is `sys`, which exposes these types:

- `Target`: owns the debuggee (process handle or pid, memory file, thread table, pending events, modules, symbols). Replaces `process: usize`, `pid` and `Child` in `Session`.
- `Event { thread, kind }`, `kind`: `Started`, `ThreadStarted`, `ThreadExited`, `Loaded{base, path}`, `Unloaded{base}`, `Trap{address}`, `Stepped`, `Fault`, `Exited(code)`. Replaces the raw `code/words` decoding in `session/events.rs:79-145`.
- Operations: `spawn`, `wait`, `resume(event, handled)`, `step(thread)` (replaces setting TF in `running.rs` `depart`), `read`, `write`, `interrupt`, `suspend`, `unsuspend`, `registers`, `jump(thread, rip)`, `stack`, `module_of`, `load_symbols`, `unload_symbols`, `line_at`, `address_of`, `function_at`, `symbol_address`, `local(registers, base, name, size) -> Option<address>` (removes CodeView register numbers 334/335 from `session.rs`), `same_path`.

**Layout** (each production file at most 450 lines; `unsafe` only inside `sys`; `lib.rs` keeps `deny(unsafe_code)` with the one `allow` on `mod sys`; no `unwrap`, `expect`, `format!`, `println!`, `write!`):

```
sys/mod.rs        types, Target and the operations                ~300
sys/spawn.rs      pre_exec TRACEME, options, kill and drain       ~150
sys/events.rs     waitpid, all-stop, signal classification        ~400
sys/threads.rs    thread table, registers, step, hold             ~200
sys/memory.rs     /proc/pid/mem                                    ~60
sys/modules.rs    ld.so hook, maps, load bias                     ~250
sys/unwind.rs     .eh_frame unwinding                             ~300
sys/dwarf/{mod,lines,symbols,locals}.rs                           ~900
sys/host.rs       free_bytes, processes                           ~120
```

`other.rs` and the Windows files (`sys.rs`, `sys/symbols.rs`, the Windows `sys/host.rs`) are deleted. In the package descriptions below, `sys/linux/` reads as `sys/`.

**Tracer thread.** ptrace accepts requests only from the tracer thread. This matches the existing one-thread-per-session rule (`lib.rs:9-13`). `Target` is made `!Send` so the compiler enforces it **[H: the editor creates each `Session` inside its worker thread]**. `__WNOTHREAD` keeps one session from reaping another's events or Cargo children. No `Child::wait` or `kill` from std after attach: the tracer reaps the leader itself, so `sys` records the exit status. Death by signal maps to `128 + signal` (open decision 3).

**All-stop emulation.** Windows freezes the whole process at each event and queues the rest; ptrace stops one thread. `sys/linux` reproduces the Windows model, so `traps.rs` and `running.rs` keep their meaning:

1. On a reportable stop, send `SIGSTOP` with `tgkill` to every running thread and wait for each to stop.
2. Events those threads report meanwhile (another `int3`, a fault, a clone) go to a FIFO. A `SIGSTOP` still owed by a thread that stopped for another reason is remembered and swallowed later.
3. `resume` delivers the next queued event without resuming anything; with an empty queue it resumes every thread not held.
4. A queued hit at a trap removed meanwhile is rewound through the existing `lifted` set (`traps.rs` `forget`).
5. `ESRCH` or a thread that exits while being stopped is a thread exit, not an error.
6. A new clone's first stop may arrive before the parent's clone event; unknown tids are buffered.

**Signals.** Only our `int3` (`si_code` `SI_KERNEL`/`TRAP_BRKPT`), our single step (`TRAP_TRACE`), `PTRACE_EVENT_*` and our `SIGSTOP` are consumed. A foreign `SIGTRAP` is suppressed, as Windows does with a foreign breakpoint. Every other signal is delivered unchanged, so Godot's own `SIGSEGV`/`SIGFPE`/`SIGILL` crash handler still runs. A forked child (the crash handler runs tools; games may start processes) inherits `int3` bytes: restore the original bytes in the child's memory, then detach it. For `vfork` the memory is shared, so do not patch; detach only **[H]**. `PTRACE_EVENT_EXEC` of the main process drops all traps and module state and re-arms the loader hook.

**Yama.** Scope 1 allows a traced child of the debugger; `PTRACE_ATTACH` to strangers is never used, keeping the "only what it started" contract. Scope 3 or a sandbox without ptrace returns a typed error that names the setting. No capability or sysctl change is requested.

**Library load, PIE and ASLR.** At the exec stop, find `ld.so` through `AT_BASE` in `/proc/<pid>/auxv`, resolve `_dl_debug_state` from its `.dynsym`, and patch it. On each hit re-read `maps`; match the expected library by device and inode against `Launch.library`. Load bias = lowest mapping minus lowest `PT_LOAD` address. The hit is stepped over inside `sys` with all threads stopped. Traps written at "consistent" state land before constructors run; position-independent text is not relocated afterwards **[H]**. A library mapped but never matched gives `NotLoaded`, as today.

**Lines.** `address_of(file, line)` matches the file by whole trailing path components and returns the lowest `is_stmt` address of exactly that line, so `traps.rs:150` keeps its exact-line rule. Rust DWARF contains line-0 rows: `line_at` answers with the preceding non-zero row of the same sequence. Without this, stepping takes the `_ => continue_selected` branch and runs away **[H]**.

**Values.** The debugger needs no general type printing: it reads word-sized locals (`p0`, the activation local, watched locals of 1 or 8 bytes) and fixed-layout statics. DWARF: choose the innermost lexical block containing rip; accept only `DW_OP_fbreg` or `DW_OP_breg6/7` locations (frame base `rbp`, `rsp` or call-frame CFA); register or optimized-out values are `Unavailable`. Type size comes from the type DIE; a mismatch is `Unavailable`, as now.

**Symbols of statics.** The six names in `crates/compiler/src/lib.rs:63-74` are `crate::module::ITEM` paths. Match them against DWARF namespace nesting, not mangled ELF names, so no demangler is needed. Function names for `Frame.function` use the same nesting; impl blocks will read differently from PDB (`{impl#0}` vs `impl$0`). It is display text (`editor/src/studio/run/report.rs:65`) **[H: nothing parses it]**.

**Unwinding.** Unwind with all general registers from `.eh_frame` (`.eh_frame_hdr` for lookup) of each mapped ELF, including the stripped engine **[H: it keeps `.eh_frame`]**, and keep only frames in the game library as `sys.rs:321` does. `Registers` gains `cfa`. A frame without CFI ends the walk; no guessing from `rbp`.

**Interface required from the builder** (owned by another author):

1. Debug profile `.so` with `debuginfo = 2`, `strip = "none"`, `split-debuginfo = "off"`, uncompressed debug sections, default build-id. The DWARF travels inside the file that Godot loads.
2. `Launch.library` is that exact installed file. `Launch.symbols` is unused on Linux; the manifest's `symbols` part (`builder/src/manifest.rs:22,126`) is absent on Linux.
3. No remapping that stops `src/...` paths matching by trailing components.
4. If a split file is wanted later, it is `<name>.debug` in a `Launch.symbols` folder, matched by build-id. Not in this scope.

### 1.3 Work packages, in order

Common gate for every package: `cargo clippy --locked -p debugger --all-targets -- -D warnings`.

**Approval.** The owner approves the dependencies of 1.5. No code.

**Compiles on Linux.** Delete the Windows backend and `other.rs`; add `sys` with the types and operations above, each operation that is not written yet returning a typed "unsupported" error. The session logic compiles against it. Acceptance: no debugger errors or warnings. Command: `cargo check --locked -p debugger -p builder`.

**Host answers.** `sys/linux/host.rs`; export `free_bytes`, `processes`. `program` is the basename of `/proc/<pid>/exe` (`comm` truncates at 15 bytes), with `comm` as fallback when unreadable. Command: `cargo test --locked -p debugger host`. About 150 lines.

**Tracer core.** `sys/linux/{mod,spawn,events,threads,memory}.rs`; enable `session` for Linux x86_64. Acceptance: launch, output to the log, traps, continue, pause, exit code, drop kills and reaps every thread; editor death kills the game (`EXITKILL`). Command: `cargo test --locked -p debugger --test launch` and `cargo test --locked -p debugger session::`. About 1,100 lines.

**Module detection.** `sys/linux/modules.rs`. Acceptance: a `dlopen` in the debuggee yields `Loaded` with path and bias, `dlclose` yields `Unloaded`, traps are cleared. Command: `cargo test --locked -p debugger modules`. About 250 lines.

**DWARF lines, functions, statics.** `sys/linux/dwarf/{mod,lines,symbols}.rs`. Acceptance: source-line breakpoints in the PIE test binary and in a shared object; static read and write; missing DWARF with points asked gives `NoSymbols`. Command: `cargo test --locked -p debugger dwarf`. About 650 lines.

**Locals.** `dwarf/locals.rs`. Acceptance: parameter and `let` values in top and caller frames; shadowed names; wrong size gives `Unavailable`. Command: `cargo test --locked -p debugger locals`. About 250 lines.

**Unwinding.** `sys/linux/unwind.rs`. Acceptance: recursion depth counted exactly; a stack crossing a non-game module and back keeps both game spans. Command: `cargo test --locked -p debugger unwind`. About 300 lines.

**Stepping on Linux.** `session/stepping.rs`, `session.rs` (path rules through `sys`). Acceptance: into, over, out, recursion, call through PLT, step beside a hammering thread, line-0 code. Command: `cargo test --locked -p debugger session::`. About 150 lines.

**End to end with Godot** (needs the builder and editor packages). Acceptance: breakpoint, pause, step, watch, call stack, execution trace, profiler, inspection, several games at once, reload. Command: `GDRUST_GODOT_BIN=/usr/bin/godot cargo test --locked -p editor studio::run::tests -- --include-ignored` **[H: filter and ignore set]**. Manual pass in the editor under Wayland. About 100 lines of fixes plus evidence.

Total new Linux code about 2,800 lines plus about 500 of tests.

### 1.4 Tests

Each Windows test is replaced by its Linux form:

| Windows test | Linux form |
|---|---|
| `session/tests.rs`: next-instruction breakpoint; no lost hit with two threads; stepped-call return asked once; step stays on its thread; failed step-off leaves no thread held; trap given back still known | same, with a helper that adds the debuggee's ASLR bias to `entry(function)` (the tests compare function addresses between two processes) |
| `session/tests.rs`: name too long is cut at its end | the long name is read whole (PDB limit does not exist) |
| `session/events.rs`: files of events closed at end | after drop: no process, no zombie, no open descriptor on the image |
| `session/events.rs`: symbols cannot start, process ended | same, checked with `processes()` |
| `session/events.rs`: what ending could not do is reported | same, with an unknown thread id |
| `tests/launch.rs`: normal heap | no heap variable exists; assert output reaches the log, no added environment, exit 0 |
| `sys/host.rs`: own process listed | same |
| `sys/symbols.rs`: handle reuse loads again | load, unload, load the same module twice |
| `sys.rs`, `symbols.rs` structure sizes | deleted with the hand-written Windows layouts; `libc` supplies the Linux ones |

The platform-independent tests (`profile`, `waits`, `shown`, `inspect`, `passes`, `walk`, `types`, `wanted`) run as soon as the crate compiles. `wanted`'s case-insensitive assertions (`stepping.rs` tests) become case-sensitive ones.

New: thread created and thread exiting during all-stop; simultaneous hits queued; `SIGSEGV` handler of the debuggee still runs; forked child with a trapped function survives; dropping the tracer thread kills the debuggee; two sessions on two threads at once; breakpoint in a shared object loaded twice; line-0 stepping.

Canon rows to re-prove on Linux, for whatever part Windows evidence holds today (implementation status per row was not audited): DBG-01, 02 (conditions, logpoints), 03, 04, 05, 06, 07, 08, 09, 12, 14, 15, and the "generated source line" part of DBG-10. DBG-11 (remote) and DBG-13 (compiler) do not change here. From canon 17.2: breakpoint before write, conditional true/false, step in function, loop, macro and await, instance freed while paused, source map mismatch, multiple instances, effect order, release export, comparison without pauses.

### 1.5 Dependencies needing owner authorization

All under `[target.'cfg(all(target_os = "linux", target_arch = "x86_64"))'.dependencies]`.

| Crate | Version (`cargo info`) | License | MSRV | Why |
|---|---|---|---|---|
| `libc` | 0.2.191 (already in `Cargo.lock`) | MIT OR Apache-2.0 | 1.65 | ptrace, waitpid, tgkill, statvfs, register struct |
| `gimli` | 0.34.1 | MIT OR Apache-2.0 | 1.88 | DWARF and `.eh_frame` reading; no system library |
| `object` | 0.41.1 | Apache-2.0 OR MIT | 1.85 | ELF sections, symbols, segments, build-id |

Use `default-features = false` with only reading and ELF features; feature names to confirm at adoption. `gimli` and `object` are not in `Cargo.lock` today. Rejected: `nix` 0.32.0 (MIT; wraps the same calls), `addr2line` (covers address to line, not line to address or locals), `rustc-demangle` (not needed with DWARF names; see decision 2), `framehop` (a second stack of unwinding dependencies). Writing own DWARF parsing is rejected.

### 1.6 Reference check record

- **Orchestrator** at `311b31080523172f09e7e12b0a2957a994cfe9a0` (public raw files, read only): `src/editor/debugger/script_debugger_plugin.{cpp,h}` forwards breakpoints to Godot's editor debugger session (`set_breakpoint`, lines 66-70); `src/script/language.cpp` implements the `ScriptLanguageExtension` debug callbacks (stack levels, locals, 383-480) and `debug_break` through `EngineDebugger::script_debug` (1097-1123). It debugs its own VM through the engine and is portable because of that. It has **no equivalent** of native process control or native symbols. Frameworks has no VM (canon), so nothing is adopted.
- **Unreal** at `3eff67728f3af055923319b71972e86b39cc77bd`: **inaccessible** in this session (raw URL answered 404; private repository). Existing records reused: `docs/Editor_Retest.md` about line 5732, "`KismetDebugUtilities` debugs a virtual machine. Only the consecutive-node case has a counterpart"; about line 5542 lists the files inspected then. No equivalent for a Linux native backend.
- `docs/Editor_Retest.md` about line 5738: `free_bytes` and `processes` were isolated in `sys/host.rs` so that a port answers them its own way. The host answers package follows it.
- **Decision:** design from the Linux interfaces (ptrace, procfs, ELF, DWARF, the glibc loader hook). Behaviour contract stays the existing Windows one.

### 1.7 Risks and open decisions

Risks:

1. All-stop emulation against Godot's many threads (audio, workers, Vulkan driver): lost or duplicated stops, deadlocks, hangs at exit. Mitigate with repeated-run stress tests in the tracer core.
2. Rust DWARF differs from PDB (line 0, several rows and instances per line, `prologue_end`): breakpoints or steps land elsewhere than on Windows. A generic or inlined line may have more than one address; today one is patched per written place.
3. The Windows tests cannot be run here, so their guarantees are carried over by reading them, not by comparing results.
4. Unwinding through the stripped engine and the vDSO may truncate stacks **[H]**. The distribution Godot keeps `.eh_frame` (checked with `readelf`); the official binary is not checked.
5. Stop signals can make some blocking syscalls return `EINTR` (for example `epoll_wait`) in engine or driver code **[H]**.
6. A paused game under Wayland may get the compositor's "not responding" prompt, and may hold a pointer grab **[H]**.
7. Parsing DWARF of a gdext debug `.so` may take seconds and much memory. Index once per load, index locals lazily, measure end to end.
8. Stepping cost: up to 500,000 instruction steps (`stepping.rs` `STEP_LIMIT`), each of which on Linux also stops and resumes every other thread one syscall at a time. Measure with the stepping package; if too slow, keeping peers stopped during a step is a behaviour change (they run today) and needs its own approval.
9. Another `waitpid(-1)` in the editor process without `__WNOTHREAD` could disturb events **[H]**.

Settled:

1. Release builds need nothing from the debugger's symbols: a Release run takes no breakpoints and records no trace, waits or costs (`crates/editor/src/studio/run/launch.rs:202-228`). A Linux Release library needs no `.symtab` for the debugger.
2. A game killed by a signal reports `128 + signal`.
3. The three dependencies and the new `unsafe` surface in `sys` are approved.

## 2. Building and exporting

Design only. Paths are relative to `crates/builder/src` unless they start with `crates/`, `project/` or `examples/`. **H** = hypothesis, not verified.
Linux only: Windows branches, constants and modules are replaced, not kept beside the new ones.

### 2.1 Current state

| Windows behavior | Where | Linux replacement |
|---|---|---|
| Target `x86_64-pc-windows-msvc`, linker variable for it | environment.rs:44,50; environment/setup.rs:35,37; toolchain.rs:163 | `x86_64-unknown-linux-gnu`, `CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER` |
| MSVC and SDK discovery through vcvars (`CommandExt::raw_arg`) | environment/msvc.rs:10, 223-305 | `cc` driver plus glibc development files |
| `Component::{Msvc, Sdk}` shown in the UI | environment/findings.rs:10-11; check.rs:228-233; crates/editor/src/studio/authoring/told.rs:12-13 | `Component::{Linker, SystemLibraries}` |
| `USERPROFILE`, `rustup.exe`, `rustc.exe`, `cargo.exe`, `-pc-windows-` | environment.rs:199; environment/config.rs:152; toolchain.rs:57-64,105,138-143 | `HOME`, no suffix, `-unknown-linux-` |
| Templates under `%APPDATA%\Godot`, `windows_<p>_x86_64.exe` | check.rs:76,84,244 | `$XDG_DATA_HOME/godot`, else `~/.local/share/godot`; `linux_<p>.x86_64` |
| Compiler parts `bin/*.dll`, `mspdb*.dll`, `probe.exe` | environment/tools.rs:22-45,79-84 | sysroot `lib/*.so`, `rust-lld`, crt objects, `probe` |
| `frameworks_*.dll` names | manifest.rs:130; export.rs:231; export/place.rs:209; install/tools.rs:84; development.rs:12,72; catalog/extensions.rs:22-26; resource_tools/scratch.rs:18 | `lib…​.so` |
| `windows.*.x86_64` descriptor entries | install.rs:47; development.rs:28; scratch.rs:20; project/addons/frameworks/frameworks.gdextension; examples/action_sample/project/action_sample.gdextension | `linux.*.x86_64` |
| Features `windows`; dedupe by lowercased name | catalog/extensions.rs:37,47,231,253; export/declared.rs:26 | `linux`, `linuxbsd`; exact names |
| Preset "Windows Desktop", output `.exe` | project/settings.rs:12; export.rs:171,301-304; crates/editor/src/api/export.rs:42,58-59; crates/editor/src/studio/build/export.rs:48-49,218 | preset platform "Linux", output `.x86_64` |
| `crt-static`, `/PDBALTPATH`, PE import check | portable.rs:11,33,76-135; export/shipped.rs:28-37 | dynamic glibc; ELF `DT_NEEDED` and glibc floor check |
| `frameworks_game.pdb`, required for Debug | manifest.rs:22; store/build.rs:374-382 | DWARF embedded in the `.so` |
| `taskkill /T`; non-Windows does nothing | run.rs:107-125 | process group |
| `share_mode` as a lock | store/prune.rs:10,28; install/list.rs:20-26; install/project.rs:14-27 | `std` file locks and detection (2.2.5) |
| Hard-link check is a no-op off Windows | resource_tools/moves.rs:163-175 | `MetadataExt::nlink() == 1` |
| `winapi-util` | crates/builder/Cargo.toml; paths.rs:302; moves.rs:167 | already `cfg(windows)`; `paths::identity` already has a unix branch (paths.rs:305-309) |
| Free disk space | environment/disk.rs → `debugger::free_bytes`, stub at crates/debugger/src/other.rs:13 | section 1 implements it |

Already portable: `report.rs:35` accepts `.so`; `paths::presentation` is a no-op; store locks use `File::try_lock` (store.rs:229); publication uses hard links and renames, so the executable bit survives (export/place.rs:332-343).

Host facts (read only): rustc 1.100.1 gnu with `rust-lld` in the sysroot; `/usr/bin/{gcc 16.2.1,clang,ld.lld,rustup,cargo,rustc,kill}`; `~/.cargo/bin` does **not** exist (rustup is the system package); glibc 2.44; `/usr/bin/godot` needs GLIBC_2.44, the official release template needs 2.34; `/tmp` is tmpfs.

### 2.2 Design

#### 2.2.1 Module layout (each production file at most 450 lines; no `unwrap/expect/format!/println!/write!`)

- `platform.rs` (new): the names of what is built and exported: library names, descriptor tag `linux`, engine feature tags, preset platform, program extension `x86_64`, `is_program(path)`. The editor consumes these instead of its own literals.
- `environment/linker.rs` (new, replaces `msvc.rs`): `TARGET`, `LINKER_VARIABLE`, `resolve(cancel) -> Result<Native, Refusal>`, `Native { linker, version, vars, files }`, `counted(name)`, `templates(version, data)`; `Vars` moves to `environment/vars.rs` (config.rs:158-187 uses it).
- `held.rs` (new): the three hold operations.
- `portable.rs` checks ELF; the PE parser is deleted. It stays one file that `xtask/src/package.rs:6` includes by path. Std only.

#### 2.2.2 Environment check

- Linker: `cc` found on absolute `PATH` entries, asked `-v`/`--version`, proven by the existing compile-link-run probe (tools.rs:50-90). Rust 1.100 still uses its bundled `rust-lld` through `cc` on this target (**H**, also with an explicit linker variable; the probe should record what linked).
- SystemLibraries: `cc -print-file-name=` for `Scrt1.o`, `crti.o`, `crtbeginS.o`, `libc.so`, `libgcc_s.so.1`; a result that is not an existing absolute file is `Missing`. Version = glibc version.
- Identity (tools.rs:150-190): digest rustc, cargo, `cc`, `rust-lld`, those files, sysroot `lib/*.so`, the standard rlibs.
- Inherited variables: add `LIBRARY_PATH`, `COMPILER_PATH`, `GCC_EXEC_PREFIX` to `config::conflicting` (config.rs:100); keep `PATH`. Comparison is case-sensitive (config.rs:171 uppercases names; stop doing that).
- Discovery: `cargo_home()/bin/rustup`, `$HOME/.cargo/bin/rustup`, `PATH`. `rustup which` resolves the Arch proxy to the real toolchain.
- **Interface change**: `Component::Msvc` → `Linker`, `Component::Sdk` → `SystemLibraries` (public enum). Section 3 maps them in told.rs:12-13 to "C/C++ linker" / "C runtime development files" and updates authoring/tests.rs:121. `tools_in_use()` (tools.rs:119-120) labels become "Linker" and "C library". `Step::command_line` (setup.rs:35-37) takes `TARGET`. The check never installs system packages; it names them (`gcc`, `glibc`).

#### 2.2.3 Flags, portability check, symbols

- Linux flags: `--remap-path-prefix` only (both separators logic unchanged). No `crt-static`: a gnu `cdylib` cannot be built with a static CRT (**H**, known rustc restriction). No `/PDBALTPATH`. Debug adds `-Csplit-debuginfo=off`.
- `shipped::admit` calls `portable::unportable(bytes)`: parse ELF64 LE x86-64, `ET_DYN`; refuse if unreadable; refuse a `DT_NEEDED` outside `libc.so.6, libm.so.6, libgcc_s.so.1, libpthread.so.0, libdl.so.2, librt.so.1, ld-linux-x86-64.so.2` (**H**: confirm with the first build); refuse `DT_RPATH`/`DT_RUNPATH` naming a machine folder; refuse a `GLIBC_x.y` in `.gnu.version_r` above the floor. Release still refuses machine folders (`HOME`, cargo home).
- Floor: 2.44 (owner decision of 2026-12-26). It was 2.35, what the Orchestrator CI image gives, and what is built on glibc 2.44 exceeds it.
- **Interface for the debugger**: on Linux `Manifest.symbols == None` (the line is already optional, manifest.rs:201-204). `Generation::library()` is both code and symbols: DWARF line tables and full variable info of the game crate, absolute store paths (no remap in Debug). Publication refuses a Debug `.so` without `.debug_info` and `.debug_line` (replaces store/build.rs:382). Expose `Generation::symbols_file()` returning the `.so`; the `.pdb` part and its handling are deleted. Generated dependencies keep `debug = false` (compiler template Cargo.toml.tmpl:18-19).

#### 2.2.4 Names, descriptors, export

- `libframeworks_game_<n>.so`, `libframeworks_tools.so`, `libframeworks_development.so`; development tree `development/<profile>/libframeworks.so` (**interface for xtask**, which produces it and `project/addons/frameworks/bin/libframeworks.so`). The reserved and forbidden prefixes (export.rs TOOLS/DEVELOPMENT/LIBRARY, extensions.rs:20-30) come from `platform.rs`. On Linux compare names exactly, but keep the conservative lowercase test that refuses a foreign Frameworks library (place.rs:209).
- Repository descriptors: replace the Windows lines. `linux.debug.x86_64` and `linux.release.x86_64` = `res://addons/frameworks/bin/libframeworks.so`; action sample = `res://bin/libaction_sample_debug.so` / `_release.so`.
- Generated descriptors (install, development, scratch) write only Linux entries.
- Export: preset platform "Linux" (string present in the godot binary; that 4.8 writes `platform="Linux"` in export_presets.cfg is **H**). Output must end `.x86_64` (**H**: Godot 4.8 accepts it, sets mode 0755, may add `<name>.sh` for the console wrapper; `listed` already collects extra files). Templates `linux_debug.x86_64` / `linux_release.x86_64`. Acceptance asserts the exec bit on the delivered program.

#### 2.2.5 Processes and holds

**Process trees**: `piped` (run.rs) calls `std::os::unix::process::CommandExt::process_group(0)`; `end_tree(pid)` runs `/usr/bin/kill -s KILL -- -<pid>`, the analog of the fixed `taskkill.exe` (std has no group kill; no dependency, no unsafe). It runs only while the child is unreaped, so the id cannot be reused. Limits: a descendant that calls `setsid` escapes (taskkill follows parentage); terminal Ctrl-C no longer reaches these children. A missing `kill` is an error, not success.

**Holds** (`File` locks are advisory: they bind only Frameworks processes):

| Site | Windows guarantee | Linux | Kept |
|---|---|---|---|
| store/prune.rs:24-33 `Hold` | nobody can delete the library while held or loaded | `try_lock_shared` on the library; prune takes `try_lock` (exclusive) on it before removing anything, `WouldBlock` keeps the whole generation; after locking, a reader re-checks `paths::names` | Between Frameworks processes. Lost: a foreign or plain `dlopen` holder is not detected (mapped code survives unlink; files vanish from the path) |
| install/list.rs:14-31 `keep_readable` | no in-place write between compare and rename | keep the existing compare of the displaced bytes (list.rs:69); re-read them again just before removing the saved file | Detection, not prevention. A write after the last read is lost |
| install/project.rs:10-31 pin | project dir and `project.godot` cannot be replaced; no writes to config | open handles keep inodes from reuse; `Installed::check`/`pin` compares dev/ino and settings (project.rs:81-87); call it again after every publication | Detection, not prevention |
| resource_tools/moves.rs single | no move of a hard-linked file | `nlink() == 1` | Full |

Transient lock: a child between fork and exec still holds `flock` descriptors of other threads, so `try_lock` can report a false `WouldBlock` (**H**, likely cause of the two install test failures). Retry briefly (bounded, as `paths::patiently`) at install.rs:342 and store.rs:231 on Linux.

**Filesystem**: case-sensitive, so no case folding for identity. No Windows naming rule stays (owner decision, 2026-12-26): a name is refused only when Linux cannot hold it or a line-based record would break, so `paths::plain`, the editor names and the save paths of a game keep only the checks against leaving their folder and against control characters. `ordinary` already refuses symlinks (paths.rs:108-124); Linux has no junctions; `canonicalize` handles linked ancestors. `rename` onto an existing **empty** directory succeeds on Linux, unlike Windows (paths.rs:249-269): the `present` pre-check stays, the race can only replace an empty directory; document it. The `held_elsewhere` retry is deleted unless the lock retry above needs it.

### 2.3 Work packages, in order

Verification uses `T='cargo test --locked -p builder --lib'`. Prerequisite: the debugger crate compiles on Linux and `free_bytes` works (section 1).

1. **Platform constants and names** — new platform.rs; manifest, install, install/tools, development, catalog/extensions, export, export/place, export/declared, resource_tools/scratch, both repository `.gdextension`. Accept: no `.dll` / `windows.` literal left in the builder. `$T -- install:: catalog:: development:: resource_tools::`. ~200 lines.
2. **Processes and filesystem** — run.rs, moves.rs, paths.rs doc. Accept: the existing cancellation test passes. `$T -- run:: resource_tools::moves`. ~50.
3. **Holds** — held.rs; prune.rs, install/list.rs, install/project.rs, lock retry. Accept: builder compiles (removes the `share_mode` errors); prune and install tests pass 20 times in a row. `$T -- store::prune install::`. ~180.
4. **Environment** — linker.rs, vars.rs, findings, toolchain, config, tools, check, setup, environment.rs. Accept: on this machine the check reports no finding and lists linker, C library, rustc 1.100.1. `$T -- environment::` and `GDRUST_GODOT_BIN=/usr/bin/godot cargo test --locked -p builder --test environment`. ~450.
5. **Portability and symbols** — portable*.rs, export/shipped, store/build, manifest. Accept: a real generated Release `.so` is admitted; `readelf -dV` on it agrees with the parser. `$T -- portable:: export::shipped store::` and `cargo test --locked -p builder --test native --test store`. ~350.
6. **Export** — project/settings, export.rs, crates/editor/src/api/export.rs, crates/editor/src/studio/build/export.rs and tests. Accept: Debug and Release export of the action sample with preset "Linux", both run headless. `cargo test --locked -p builder --test export` and `cargo test --locked -p editor export`. ~120.
7. **Test port and full run** — list below. `cargo xtask test` (needs xtask port), then `cargo lint` and `cargo fmt --all -- --check`. ~600.

### 2.4 Tests

Each Windows test is replaced by a Linux test holding the same guarantee (canon NO-REGRESSION). Where the table says "cfg" or "twin", read: replace.

| Failing / broken test | Cause (temporary copy of 0.1) | Fix |
|---|---|---|
| catalog::extensions only_what_the_selected_entry… | fixture has `beside.dll`/`Beside.dll` as one file; Linux cannot find the second | host-tag fixtures; Linux twin: case-differing names are two files, a missing one is refused |
| environment::disk free space | `free_bytes` stub | section 1 |
| env: path_the_shell_would_rewrite; incomplete_kit; (also installations, developer prompt, linker_not_microsofts, environment_script) | MSVC concepts | delete with `msvc.rs`; Linux tests: missing crt object named, unrelated `cc` refused, `cc` that fails is a lack |
| env: relative_cargo_home | `/` versus `\` | build expectation with `Path::join` |
| env: export_templates | `Godot\…`, `windows_*.exe` | platform data dir and names |
| env: identity_names_what_compiles | "no tools": no detection | passes with the environment package; assert `cc`, `rust-lld`, `libc.so` |
| export: what_no_export_wrote | `GAME.EXE` collides only on Windows | cfg; Linux: exact-name file refused, case-differing file left untouched |
| legacy: …folder_of_the_engine… | `res://.Godot/` differs from `.godot/` | cfg(windows) for that row; Linux asserts it is refused as unverified |
| probe::load (4) | development library absent; `silent.cmd` | xtask provides `libframeworks.so`; executable fake |
| install: each_profile…, a_cut_after… | "another session owns this project" (**H** fork race) | retry of the holds package; confirm with `--test-threads=1` first |
| project::tests::imports (~12) | `engine.cmd` not executable: os error 13 (the NotFound and Interrupted ones follow from it, **H**) | host fake engine with mode 0755 |
| tests::an_engine_is_identified… | `.cmd` fake | same |
| portable: redistributable | synthesizes PE; asserts `kernel32.dll` on `current_exe` | ELF fixtures with the same intent and `libc.so.6` on `current_exe` |
| resource_tools::scratch junction | `cmd /C mklink` | cfg(windows); Linux twin with `std::os::unix::fs::symlink` |
| run: cancelling_a_tool | `end_tree` empty | processes package |
| store::prune (2) | `share_mode` faked | holds package; hold with `lock_shared` |
| tests::a_refused_change (tests.rs) and tests/safety.rs:329 | `share_mode` | Linux: make the parent directory `0o555` (not as root), assert the same error text and that nothing changed |

Ported constants: export/tests.rs, export/tests/{declared,product,authoring}.rs, install/tests.rs, tests/{export,routes,cue_hooks,combined}.rs contain `.dll`/`.exe`/`windows.` literals; take them from `platform.rs`. Integration tests never ran on Linux, so more failures there are expected (**H**). tests/debug*.rs belong to section 1.

New tests: ELF parser (forbidden NEEDED, too-new GLIBC, RUNPATH, truncated input, non-ELF); Debug `.so` without DWARF refused; grandchild killed after cancel; hard-linked file not moved; exported program keeps mode 0755; `is_program`; linux descriptor selection in export/declared.

Fake engines are Rust: canon 1.1 forbids shell scripts, including strings embedded in tests, so the current `.cmd` fixtures are not mirrored with `#!/bin/sh`. One test helper compiles a small Rust program with `rustc` (the same helper the editor tests of 3.3 use). Writing then executing in parallel tests can give `ETXTBSY` (**H**); retry the spawn in the fixture.

### 2.5 Dependencies needing authorization

- Cargo: **none** for this section (std only; `winapi-util` is removed). `free_bytes` needs `libc` in the debugger crate (section 1).
- System (already present here): `gcc`, `glibc`, `/usr/bin/kill`, `rustup` with 1.100.1 gnu, Godot 4.8 and templates.
- Generated crates' approved lockfile should not change for Linux (**H**: verify with `cargo fetch --locked --target x86_64-unknown-linux-gnu`).

### 2.6 Reference check (canon 2.5)

- Orchestrator @311b31080523172f09e7e12b0a2957a994cfe9a0 (public, read with curl; nothing copied). `project/addons/orchestrator/orchestrator.gdextension` lines 9-12: `linux.x86_64` and `linux.debug.x86_64` entries (also arm64), files `orchestrator.linux.64.{release,editor}.so`, no `lib` prefix; `compatibility_minimum` 4.7. `CMakeLists.txt` ~193-203: non-Apple, non-MSVC links `-static-libgcc -static-libstdc++` with rpath `$ORIGIN`. `.github/workflows/linux_builds.yml`: builds on `ubuntu-22.04` (an old-glibc floor; reading it as intentional is **H**). `src/editor/export/` exists, not read.
- Differences: Frameworks keeps Cargo's `lib` prefix; has no C++ runtime; needs no rpath.
- Unreal @3eff67728f3af055923319b71972e86b39cc77bd: **inaccessible** (unauthenticated API answered 404). Nothing is claimed about it.

### 2.7 Risks and open decisions

1. **glibc floor.** CachyOS (2.44) host builds may require symbols newer than a player's system; the check then refuses every Release export. Decide: floor value, or build release artifacts in an older-glibc container, or report instead of refuse. CachyOS crt/libgcc objects may also be built for x86-64-v3 and leak into the library (**H**); check with `readelf -n`.
2. **Weaker holds.** Advisory locks and detection replace mandatory sharing modes (accepted, 0.3).
3. **Debug export leaks paths.** The embedded DWARF of a Linux Debug library names store and home folders (Windows keeps the PDB beside it). Accept, or split and strip on export (needs `objcopy`).
4. Only "Linux" presets are offered; a project's Windows presets stay untouched but unusable.
5. A generated `.so` alone does not prove support (canon 5.3): the matrix in 2.3 is the evidence.
6. System Godot (Arch build) with official templates: version strings share `4.8.stable`, ABI compatibility of an export is proven only by the export package (**H**).

## 3. Editor

Reference-first record (canon 2.5) for this section: Orchestrator runs inside Godot's own editor, so it has no equivalent of a standalone Iced editor's window, state folders or accessibility. The Unreal source at the pinned revision is private and was not reached. Where a fault is specific to Iced or winit, inspect the locked dependency and reproduce on Linux before designing.

### 3.1 Current state

| Behavior today | Where | On Linux |
|---|---|---|
| Iced built with `wgpu`, `canvas`, `advanced`, `thread-pool` only | `crates/editor/Cargo.toml` | winit has no backend: the build stops with "platform not supported" |
| State folder is `%LOCALAPPDATA%\Frameworks` | `storage/draft.rs:55-61`, `storage/preferences.rs:108-111` | `None`: recovery drafts, preferences and whatever lives beside them are not kept |
| Issue report removes `USERPROFILE` and `USERNAME` | `studio/files/issue.rs:47-58` | The report carries the home path and user name (privacy fault) |
| Copied diagnostics shorten `%USERPROFILE%` | `studio/authoring.rs:265`, `studio/authoring/told.rs:79` | Home path copied as is |
| Pages open with `explorer.exe` | `studio/authoring.rs:275` | Fails, the status line says so |
| Fonts `Segoe UI` and `Consolas` by name | `main.rs:77`, `theme.rs:323`, `studio/view/panels/output.rs:20` | Unchosen system fallback |
| UI Automation through `accesskit_windows` | `access/platform.rs`, `access/bridge.rs:44-50,167-173` | No accessibility tree at all |
| Overwrite holds the target without write sharing | `storage/disk.rs:47-61` (`guarded`) | Plain `File::open`: another writer can slip in between check and rename |
| A read-only file cannot be replaced | Windows file semantics | Rename replaces it: a read-only `project.godot` is overwritten |
| Windows error codes mean busy or unsupported | `storage/disk.rs:105-140` | Not mapped |
| Windows texts: preset, platform label, placeholders | `studio/welcome/templates.rs:66-67`, `studio/view/dialog/build_settings.rs:13`, `dialog/settings.rs:31`, `dialog/export.rs:41`, `studio/authoring/told.rs:12-40` | Wrong for Linux; new projects get only a "Windows Desktop" preset |

### 3.2 Work packages

**Editor builds and opens.** Add `x11` and `wayland` to the Iced features. Set `window::Settings.platform_specific.application_id` to `frameworks`, which Wayland uses to find the icon and name. Needs authorization: `Cargo.lock` gains the winit Linux backends.
Accept: `cargo build --locked -p editor` passes; the welcome hub opens on COSMIC/Wayland. About 20 lines.

**Per-user state folder.** `FRAMEWORKS_STATE` keeps priority. Then `$XDG_STATE_HOME/frameworks`, else `$HOME/.local/state/frameworks`; a relative `XDG_STATE_HOME` is ignored (XDG rule). Create with mode 0700. One function, one owner; `preferences::file` and recovery keep deriving from it. Trust decisions live in preferences (canon 12.6), so this also restores "remember this project".
Accept: preferences, recent projects and a recovery draft survive a restart; new tests for the three variable cases. About 60 lines.

**Privacy of copied text.** Issue report and diagnostics also remove `HOME` and `USER`/`LOGNAME`; the shortened form is `~` instead of `%USERPROFILE%`. Do this with the first package that lets the editor open.
Accept: `studio::menu` report test passes with Linux variables; a test with a path outside ASCII. About 40 lines.

**Opening pages.** `xdg-open` with the URL as one argument, invoked directly; reap the child; keep the existing refusal message. About 15 lines.

**Fonts.** One function in `theme.rs` answers the interface and monospace fonts: use `Family::SansSerif` and `Family::Monospace` (the design allows a system-compatible fallback, `docs/editor-design.md:48`). No bundled font, so no new license entry. Weights and widths must be checked on screen: a different family changes text metrics (canon UI-PREMIUM; screenshots do not certify). About 40 lines.

**Safe publication of files.** `docs/editor-design.md:262` states the Windows guarantee; Linux has no mandatory locks, so it needs its own mechanism:
1. Refuse a destination without write permission bits before publishing (`Denied`), matching the Windows read-only attribute.
2. Publish with an atomic exchange (`renameat2` `RENAME_EXCHANGE`, safe API in `rustix`), then compare the swapped-out file with the expected base; if it differs, exchange back and report a conflict.
3. Where the file system refuses the exchange, refuse the overwrite with a typed reason. Silently falling back to a plain rename would break "no silent failure".
A writer that modifies the old inode in place after the comparison is still not covered; record that limit in `editor-design.md`. Same treatment for `storage/resource_tools/rows.rs:38`. Map `ResourceBusy`/`ExecutableFileBusy` to `Busy`; map the hard-link refusal of FAT-like file systems to `Unsupported` (hypothesis: `EPERM`, to be reproduced). `#![forbid(unsafe_code)]` stays.
Accept: tests for a concurrent write between check and publish, a read-only target, and a file system without exchange; run on btrfs (this PC). About 200 lines. Needs authorization: `rustix` as a direct dependency (already in the lock file through Iced).

**Accessibility.** Rewrite `access/platform.rs` with the same three calls (`attach`, `publish`, focus change); `accesskit_windows` is removed. It uses `accesskit_unix` 0.24.2, which requires `accesskit ^0.25.2`, the pinned version (checked in the crates.io index; MIT OR Apache-2.0; brings `zbus ^5.19`). It needs no window handle but must be told when the window gains or loses focus. Screen positions of the window are not available on Wayland (hypothesis).
Accept: with Orca, the hub and a graph are read and a button is pressed from it; if not tried, `NOT_RUN`. About 150 lines. Needs authorization: new dependency; installing `orca` on the PC.

**Linux texts and templates.** Platform label `Linux x86_64`, engine placeholder `/usr/bin/godot`, export example `out/game.x86_64`, new-project preset with `platform="Linux"` (verify the exact preset keys by saving one from Godot 4.8), authoring messages without MSVC or Windows SDK. The `Component` names follow section 2. About 80 lines.

**Input check on the desktop.** Shortcuts use Ctrl. Some desktops take Alt+drag or Meta for the window manager; try every Alt gesture on COSMIC and record what the compositor keeps.

### 3.3 Failing editor tests

Measured on a temporary copy where file locking was faked and the debugger excluded: the editor and builder unit tests gave 1150 passed, 57 failed (both crates; `with_engine` modules left out).

| Tests | Cause | Fix |
|---|---|---|
| `storage::recent_projects` (6) | Test paths are `C:\...`; `stored` needs an absolute path (`recent_projects.rs:220-223`) | Linux absolute paths |
| `storage::manifest` (2), `studio::welcome::publish` (1), `api/tests.rs:285` | Junctions made with `cmd /c mklink` | `std::os::unix::fs::symlink`; same assertions |
| `studio::settings` (4) | Fake engine is the batch file `engine.cmd` (`settings/tests.rs:17-20`), already a script against canon 1.1 | A small Rust fake engine compiled with `rustc` by a test helper |
| `studio::designer::fonts` (1) | Reads `C:/Windows/Fonts/comicbd.ttf` | Find a bold system font through the font database; fail with a clear message if none |
| `studio::menu` (1) | `USERPROFILE` is absent | Privacy package above |
| `storage::resource_tools::recovery` (1), `studio::project_settings` (1) | A read-only file is replaced on Linux | Safe publication package: production fix, not a test change |
| `studio::run` (4) | "no native debugger" | Process supervision of section 1 |
| `studio::designer` (2, "not built") | Need a built game library (hypothesis) | Section 2, then rerun |
| `studio::build` canceled recheck (1) | Environment check fails before cancellation is seen (hypothesis) | Section 2, then rerun |

Also replace the Windows-only test `headless.rs:299` (a path that is not UTF-8 is kept whole), and each `#[cfg(windows)]` test in `storage/tests/**` that holds a guarantee (`transient.rs`, `publication.rs`, `resource_tools/tests/aside.rs`): list them one by one before editing; no guarantee is dropped.

Verification: `cargo test --locked -p editor`, then the trial of claude.md §10 on the PC with computer control on a disposable project.

## 4. Tools, generated code, project files and documentation

Reference-first record (canon 2.5): Orchestrator has no development runner or ahead-of-time Rust emitter to compare with; the Unreal source is private and was not reached. The Windows contract of each item is the reference.

### 4.1 `xtask`

| Where | Today | Change |
|---|---|---|
| `native.rs:10-67` | Godot found in Steam for Windows or as `godot.exe`/`godot4.exe` | `--godot`, `GDRUST_GODOT_BIN`, `GODOT_EXE`, then `godot4` and `godot` on `PATH` |
| `native.rs:69-83` | Requires `x86_64-pc-windows-msvc` | Require `x86_64-unknown-linux-gnu` |
| `native.rs:7,102,179,257` | `frameworks.dll` | `std::env::consts::DLL_PREFIX`/`DLL_SUFFIX` (`libframeworks.so`) |
| `consumer.rs:34-48,129,144,233-275` | `APPDATA`, `windows_*.exe` templates, `.dll`, `consumer.exe` | `~/.local/share/godot/export_templates/4.8.stable/linux_{debug,release}.x86_64`, platform names |
| `package.rs:17,46,67-116,286-294,367-407` | MSVC target, `editor.exe`, static C runtime, PE imports | Linux target, `editor`, ELF dependency check from section 2, a `.desktop` file and icon |
| `package/README.txt`, `UPGRADE.txt` | `editor.exe`, `%LOCALAPPDATA%` | Linux text |
| `process.rs:128-145` | `taskkill /T` on timeout; elsewhere only the direct child | Start with `CommandExt::process_group(0)`, end with the `kill` utility on the group; one approach shared with section 2 |
| `scratch.rs:9-17` | Keeps `x86_64-pc-windows-msvc` | Keep `x86_64-unknown-linux-gnu` |
| `main.rs:254` | `editor.exe` | `EXE_SUFFIX` |

The two failing `xtask` tests (`portable` PE imports, `package` imports) get ELF equivalents with the same intent: a distributed program must not need what a user's machine lacks.
Accept: `cargo xtask check`, then `cargo xtask test`, `verify`, `package` as their sections land. About 350 lines.

### 4.2 Generated code

- **Stack limit.** `emit/templates/native.rs.tmpl:6-23` asks the real stack only on Windows. On Linux the floor today is a fixed budget from the outermost activation (`support.rs.tmpl:202-224,290-296`), weaker than the guarantee recorded in `docs/Compiler_Semantics_ADR.md` ("the stack floor is the real one"). Replace the Windows query with a `stack_low` made of `pthread_getattr_np`, `pthread_attr_getstack` and `pthread_attr_destroy` declared in the template (glibc is already linked: no new crate) and drop the `KNOWS_STACK` distinction. The size of `pthread_attr_t` (56 bytes on x86_64 glibc: hypothesis, to check) is part of the safety comment. It is asked once per thread, a cold path; for the main thread glibc may allocate.
- **Save files.** `save_files.rs.tmpl:25-31` adds the Windows reparse attribute to the symlink check; the symlink check covers Linux. Delete the attribute check.
- Other emission: the compiler tests pass unchanged on Linux.
Accept: the emitter tests plus the engine tests of the stack fault on Linux. About 60 lines.

### 4.3 Test extensions and project files

- `crates/gas_godot/tests/{edges,engine}.rs` and `crates/states_godot/tests/engine.rs` write `windows.x86_64` descriptors and copy `.dll` files: build both from the platform constants.
- `.gitignore`: add `/project/addons/frameworks/bin/*.so` (and the split debug file if section 2 makes one).
- `.gdextension` files: section 2.
- `claude.md` to `CLAUDE.md`: on Linux names are case-sensitive and the lowercase file was not loaded automatically in this session; canon 3 already calls it `CLAUDE.md`.

### 4.4 Documentation

`README.md` (requirements and commands), `docs/Development.md`, `docs/Status.md`, `docs/llms.md` (export paragraph), `docs/editor-design.md` (fonts, publication guarantee, accessibility), `THIRD_PARTY.md` (new direct dependencies; `winapi-util` and `accesskit_windows` removed). Historical records (`docs/Editor_Retest.md`, receipts in `native-boundary.md`) are not rewritten; new evidence is appended. Documentation changes follow each work package, so that no document claims what was not verified.

## 5. Verification and closing criteria

Commands of canon 4.2, run on the Linux PC with `GDRUST_GODOT_BIN` set to the absolute path of the chosen Godot (the bindings look for `godot4` otherwise, which the distribution package does not provide):

| Command | Proves |
|---|---|
| `cargo fmt --all -- --check`, `cargo lint` | Format and the workspace lint policy |
| `cargo xtask check` | Gates: compile, LOC, names, dependencies |
| `cargo test --locked --workspace --all-features` | Every Rust test, engine tests included |
| `cargo xtask verify` | Native consumers in Godot |
| `cargo xtask export --templates ~/.local/share/godot/export_templates/4.8.stable` | Exported game runs, debug and release |
| `cargo xtask package` | The package; its launch is observed separately |
| `cargo test --locked -p builder --test perf -- --ignored` | Only when the emitter or a measured path changed |

Closing requires, on Linux, for one revision: every row `PASS`; the real-use trial (new project, edit a graph, build, run, break and step, export, start the exported game) done with computer control and recorded; canon 17 debugger cases mapped one by one. A generated `.so` alone does not establish support (canon 5.3). Before any Linux claim in the documentation, the row that proves it must be `PASS`.

## 6. New dependencies (approved)

Each one adopted gets its entry in `THIRD_PARTY.md`.

| Dependency | For | In `Cargo.lock` today | License |
|---|---|---|---|
| `libc` 0.2.191 | Debugger: ptrace, waitpid, statvfs | Yes | MIT OR Apache-2.0 |
| `gimli` 0.34.1 | Debugger: DWARF and unwind tables | No | MIT OR Apache-2.0 |
| `object` 0.41.1 | Debugger: ELF | No | Apache-2.0 OR MIT |
| `rustix` 1.x | Editor: atomic exchange on save | Yes, through Iced | Apache-2.0 with LLVM exception, Apache-2.0 or MIT |
| `accesskit_unix` 0.24.2 (brings `zbus`) | Editor: screen readers | No | MIT OR Apache-2.0 |
| Iced features `x11`, `wayland` | Editor window on Linux | Adds the winit backends | As Iced and winit |

System tools on this PC: `gcc`, `glibc`, `kill`, `xdg-open`, `rustup` with 1.100.1, Godot 4.8 and its Linux templates are present. `orca` is needed only for the accessibility trial and is not installed.

## 7. Main risks

| Risk | Where | How it is contained |
|---|---|---|
| Emulating a whole-process stop across Godot's many threads | 1.7 | Stress tests with the tracer core, before anything builds on it |
| Rust DWARF differs from PDB, so breakpoints and steps may land elsewhere | 1.7 | Line and stepping tests against the Windows contract |
| A guarantee is lost while Windows code and tests are deleted | 0.5 | Each removed test names its Linux replacement |
| An exported game needs a newer glibc than players have | 2.7 | Decision 5; the portability check reports the required version |
| Weaker file protection than Windows sharing modes | 2.2.5, 3.2 | Detect and refuse; document the limit |
| Integration tests and `with_engine` tests have never run on Linux | 2.4, 3.3 | Expect more failures; each is recorded as found |
| Paused games and window behavior under Wayland | 1.7, 3.2 | Trial on screen |

## 8. How this document was made

Written from the source at `dda6ab4` and the measurements of 0.1. Sections 1 and 2 were designed by two subagents the owner asked for; their main file and line citations were spot-checked against the code, not all of them. Sections 0 and 3 to 7 were written by the session. Nothing was implemented, and no build or test was run to write sections 1 to 4 beyond the measurements of 0.1. Unproven statements are marked as hypotheses.

