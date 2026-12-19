# Edit → Compile → Play · protocol, frozen before the first measurement

Canon 20.3 budgets, debug profile, measured from the Run request until graph
code runs in the engine. They are not changed here:

| Change before Run | p95 |
|---|---|
| None or layout only | no Cargo build |
| Logic inside one function, warm | ≤ 5 s |
| New or changed function, variable or signal, warm | ≤ 15 s |
| Cold | measured and reported by size |

## What is run

`crates/editor/src/studio/build/tests/iteration.rs` drives the editor's own
request pipeline: admit, the work of the worker, activation, installation,
launch under the debugger. The only difference from the interface is that no
event loop carries the replies between the threads.

The game is disposable: its `_ready` calls the generated `probe`, compares what
it answers with the value the document holds, and only then prints `READY`.
The time of a sample ends when that line is read in the engine's log, polled
every 2 ms. Its window is minimized and does not take the focus.

Stage durations are the rows the editor writes (`studio/build/timing.rs`).
`work` holds `compile`, `prepare`, `cargo` and `proof`; do not add them to it.

## Fixtures

- small: the demonstration of Run plus `probe`;
- medium: the compiler corpus plus `probe`;
- large: the medium one plus 200 functions of six nodes.

Their counts are in the first line of each block of `summary.txt`.

## Changes

- logic: a literal never used before inside `probe`;
- structural: a function of a name never used declared, the previous one removed;
- none, layout: once per size, to see that Cargo does not run.

## Exploratory baseline

Per size, debug: one cold sample into an empty store with dependencies already
fetched, then five logic and five structural. The medium size also in release.
Descriptive p50 and p95 by nearest rank; cold and warm, hit and miss are never
pooled.

## Acceptance

Medium size, debug: 20 warm samples of logic and 20 of structural. Extended to
40, keeping the first 20, only if a p95 is within 10 % of its limit or too
spread to conclude. A size or profile that fails in the exploration is measured
the same way before it is certified. A failed or missing sample is reported, not
replaced; runs are not repeated until they pass.

## Addendum, 2026-12-18: a reference run while the machine was in use

Added after the freeze; nothing above changes. The owner was playing and asked
for no windows. `FRAMEWORKS_ITERATION_HEADLESS=1` gives the disposable game the
headless display server and the dummy audio driver through its own
`project.godot`, so it opens no window and starts no graphics device. The run
uses `CARGO_BUILD_JOBS=8` at below-normal priority and writes to
`target/iteration-reference/`.

Its numbers are a reference only. The game is not the protocol's (no window, no
renderer) and another program was competing for the machine, so they neither
certify nor fail a budget. The acceptance run is still the one above.
