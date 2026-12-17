# Native editor remediation — evidence and acceptance ledger

**Status: stabilization closed on the local tree (2026-12-16).** See [Closing stabilization session](#closing-stabilization-session-2026-12-16) for the current results, gates and open items. Sections above it are the historical ledger and describe earlier trees.

## Baseline and environment

- Original audit: [Editor_Audit.md](Editor_Audit.md), original evidence preserved in [artifacts/audit](../artifacts/audit).
- Pre-Codex correction: c2b6dc016c194c766d420b0c175b3a581da21eaf.
- Published Codex work: e191bc6e32029e5c281c09407dc77cfcf057822b.
- Windows x64 MSVC, Rust 1.100.1, Godot 4.8 stable Steam, Iced 0.14.0, RTX 4080 SUPER. Native Vul­kan replay used the original backend.
- [Initial gate receipt](../artifacts/retest/initial.txt) records 30 tests and strict lint PASS on c2b6dc0.
- Owner subsequently ran cargo fmt --all -- --check, cargo xtask visual, cargo lint and cargo build --locked -p editor on e191bc6. All succeeded; 14 editor tests and 22 visual tests (36 total), zero failures. Godot executable detection succeeded. Native Godot tests, GUI and export were not run by those gates.
- The subsequent graph picking, stack selection and dock changes are an amended candidate, not covered by that receipt. No compiler or Windows GPU is available to the remote editor of these changes.

## Recovered native evidence

Source: [actions.txt](../artifacts/retest/actions.txt), individual run logs and captures in the same directory. The final entry records run 13 exit=0. Codex reported 100 explorer cycles and 100 zoom sequences; captures cycle100 and zoom100 are present. Replay runs 1,2,3,6,7,8,10,11,12,13 ended with exit=0. Stress A, A2, B and C also recorded clean exits. Exact scenario coverage and image interpretation still require review; process exit alone does not establish functional acceptance.

| Sample | Private bytes after settle | Dedicated GPU bytes after settle |
|---|---:|---:|
| A (before coincident geometry optimization) | 4,281,384,960 | 3,535,622,144 |
| A2 (repeat, after optimization) | 297,467,904 | 139,833,344 |
| B | 1,192,136,704 | 879,480,832 |
| C | 428,998,656 | 223,911,936 |

A/A2 comparison is specific to the coincident-node scenario; it is not a universal 10k-node memory guarantee. The recorded panSample values are screenshot change observations, not actual presented frames. PresentMon failed to generate a CSV (environment.txt). The 60 FPS / p95 frame and input-latency budgets are NOT_RUN as formal acceptance measurements. No memory leak determination or definitive staging-buffer root cause is asserted.

## Findings and remaining acceptance

| ID | Evidence on e191bc6 and predecessor native runs | Final candidate status |
|---|---|---|
| R01 | 100 explorer cycles reported; normal exits | FIXED_UNVERIFIED on amended tree; replay panel toggles and camera/history |
| R02 | 100 zoom sequences reported; normal exits | FIXED_UNVERIFIED on amended tree; replay zoom and inspect both readouts |
| R03 | A2/B/C stress sessions at 10k reported; clean exits, substantial A/A2 memory reduction | FIXED_UNVERIFIED on amended tree; verify graph counts, connected/distributed stress and budgets |
| Q01 | Owner strict gates PASS, 36 tests, e191bc6 | NOT_RUN on amended tree |
| F01 | Owner tests cover all node kinds and frame move/resize/delete | Native confirmation pending |
| U01 | Scroll and row virtualization implemented; owner window-range test PASS | Dock identity/reset/column-width changes require native retest |
| U02 | Error reset and both title-field recovery tests PASS | Native invalid-name and document-switch retest pending |
| U03 | Grapheme ellipsis regression test PASS | Native title clipping retest pending |
| Z01 | Digit formatting regression test PASS; zoom sequences completed | Both native readouts at boundary/repeated values still require explicit confirmation |
| C01 | Cascade and refused-paste tests PASS | Native clipboard positioning and topology retest pending |

## Follow-up implementation and tests

The amended tree adds tests for covered pins, nearest overlapping pin hot zones, coincident-wire context identity and exposure after disconnect, nearest versus newer nearby wire, and stale dock scroll messages. The existing coincident stack test also checks representative selection when a lower member is selected. Model state and history remain authoritative. See editor-design.md for upstream research and decisions. No native or compile receipt is claimed for these changes.

The 99 canvas crop comparisons in [canvas.csv](../artifacts/retest/canvas.csv) contain 69 equal and 30 unequal results. Unequal hashes are not proof of regression or correction; each needs expected-versus-observed image review. The original 320-case matrix has not yet been fully reconciled. Do not convert NOT_IMPLEMENTED roadmap obligations to PASS.

## Required local acceptance of amended tree

Run Rustfmt, scoped visual verification, workspace lint and locked editor build, then run the Windows native editor on the existing Vulkan backend. Verify overlapping body/pin and wire context gestures, stack selection/translation/undo, long reference rows at small window sizes, scroll to final rows, switch docks and graphs, and return to the prior graph. Repeat the three native crash probes and 10k memory samples after the renderer changes. Retain original evidence; report failures with exact reproduction, revision and logs. Full product acceptance also requires persistence, recovery, remaining parity and verified performance. Do not advance the roadmap merely because the compiler is green.

## Closing stabilization session (2026-12-16)

Base revision: `ce2e983` plus the owner's existing local changes. Same host and pinned stack as above (Vulkan, RTX 4080 SUPER, Iced 0.14.0). No dependency, renderer, backend or CI change; no commit or push.

### Baseline on the local tree, before any change

`cargo fmt --all -- --check`, `cargo xtask visual` (19 editor + 22 visual = 41 tests), `cargo lint` and `cargo build --locked -p editor` all passed. The defects below were reproduced natively on that passing tree, so none of them was visible to the gates.

### Defects reproduced natively, causes and corrections

Evidence: [artifacts/retest/close](../artifacts/retest/close), `pre-*` on the unmodified binary and `post-*` on the corrected binary, same scripted input ([actions.txt](../artifacts/retest/close/actions.txt)).

| ID | Reproduction | Confirmed cause | Correction | Regression test | Evidence |
|---|---|---|---|---|---|
| D01 | Select a node: no selection outline is visible | iced_wgpu 0.14 draws each layer as quads, meshes, primitives, images, then text; outline strokes (meshes) were in the same layer as node surfaces and were composited under later content | Canvas paints in ordered layers; outlines of a batch open the following layer | `paint::layers` tests | `pre-/post-dock-reopened.png` |
| D02 | Overlap nodes, or a node over a comment frame: text of covered nodes and the frame title bleeds over the covering node | Same per-layer ordering: all text of a layer is drawn after all its quads | Frames get their own layer; visible nodes are partitioned into non-overlapping batches, one layer each, bounded at 64 layers; minimap owns the top layer | `disjoint` / `covering` / `saturation` tests in `paint/layers.rs` | `pre-/post-dock-reopened.png`, `pre-/post-minimap-placed.png` |
| D03 | Right-click the minimap while a node is underneath: the hidden node's context menu opens | Context and link-release picking did not consider minimap occlusion | Minimap occludes context and link targets | `minimap_occludes_context_targets`, `minimap_occludes_link_targets` | `pre-/post-minimap-context.png` |
| D04 | Right-click a wire where it crosses a comment-frame header: the frame menu opens | Frame header was resolved before wires although wires are painted above frames | Resolve wires before frames | `wire_painted_over_a_frame_header_owns_the_context` | `pre-/post-wire-context.png` |
| D05 | Start a marquee on the canvas and release over the inspector: nothing is selected | Release outside bounds discarded the marquee | Finalize with the cursor clamped to the canvas; node moves released outside remain cancelled | `marquee_released_outside_the_canvas_selects_up_to_the_edge`, `move_released_outside_the_canvas_is_cancelled` | `pre-/post-marquee-outside.png` |
| D06 | Minimize and restore, then Ctrl+A: nothing happens | Window focus loss cleared the canvas keyboard focus along with the gesture | Focus loss cancels only the in-flight gesture | `window_focus_loss_cancels_the_gesture_and_keeps_keyboard_focus` | `pre-/post-refocus-selectall.png` |
| D07 | Press Enter in the Name field without changing the title: red `No document change.` and Diagnostics (1) | `GraphError::NoChange` was surfaced as a validation error | An unchanged title is a no-op for nodes and frames | `submitting_an_unchanged_title_is_not_a_validation_error` | `pre-/post-rename-unchanged.png` |
| D08 | Press and release on the same pin without dragging | Release over the origin pin was submitted as a self-link and reported as a rejection (found by test while implementing D03) | Release on the origin endpoint is a no-op | `clicking_a_pin_without_dragging_is_not_a_rejection` | unit test |
| D09 | Rename a node to 80 `W` characters: the inspector header title runs past the panel and pushes the header icon out of the window | Unbounded-width column and word-only wrapping for a title without break opportunities | Header column fills the remaining width; node and frame titles wrap by word or glyph | native | `pre-inspector-names-long80.png`, `accept-names-long80.png` |
| D10 | Disconnect the first input of Subtract, or add a Reroute: the `0.0` preview value is painted on top of the output label of the same row | The value was always anchored to the node's right edge, ignoring an output sharing the row | Place the value between both measured labels, or omit it when it does not fit (Orchestrator lays out each row as separate left and right columns, `graph_node.cpp` at the pinned revision) | `shapes/defaults.rs` tests | `pre-default-paste-second.png`, `fixed-default-paste-second.png` |

Overlapping-geometry optimization: `collapsed_stacks_keep_identities_through_group_edits_and_history` (`paint/order.rs`) covers coincident nodes and wires collapsing to one painted representative while group move, deletion of the representative, delete-all and undo preserve every node identity and link.

Investigated and not defects: a blank dock after hide/reopen did not reproduce (the scrollable re-emits `on_scroll`, `post-dock-reopened.png`); clicking an already selected node keeps the multiselection, which matches Godot `GraphEdit`.

| D11 | Open a graph with more than 95 nodes: generated-source line numbers 1-4 and 5+ use different gutters | Header rows used a fixed 38 px gutter, node rows 66 px | One gutter width per listing | `gutter_fits_the_last_line_number_of_the_listing` | `accept-stressA-count10000.png` (before), `perf-10000-unit.png` (after) |

### References consulted

- Orchestrator at the canon-pinned `92d72754989e5367a470b29718b46c2d6ed12033`, `graph_panel.cpp`: the context request tests the closest connection first. Applied to D04.
- Godot 4.6-stable `scene/gui/graph_edit.cpp` (the control Orchestrator builds on): box selection continues and finalizes on release; click on a selected node keeps multiselection; the minimap is an input-owning control. Applied to D03 and D05.
- Unreal Engine `SGraphPanel` source was not accessible from this host (GitHub API 404 for the private repository). Only the public Slate model of increasing `LayerId` per painted element was used as a principle for D01/D02. No claim is made about Unreal's source-level behavior.
- iced_wgpu 0.14.0 layer flush and `Stack::merge`, from the locked local crate sources. Root cause of D01/D02.

### The ten original findings on the corrected tree

Native runs use the debug build, 1648x928, Vulkan. All processes closed with `WM_CLOSE` and exit code 0. Captures are `accept-*` in [artifacts/retest/close](../artifacts/retest/close).

| ID | Acceptance executed | Result |
|---|---|---|
| R01 | 100 Project Explorer hide/show cycles on an edited document; document, revision and selection unchanged at cycle 100 | PASS (`accept-explorer-cycle100.png`) |
| R02 | 100 sequences of reset, zoom in, zoom out, frame all | PASS (`accept-zoom-cycle100.png`) |
| R03 | Three fresh processes (A, B, C): build 10,000 nodes, duplicate beyond capacity (refused, count unchanged), undo to 9,000, redo to 10,000, pan, wheel, delete all, undo to 10,000, settle | PASS 3/3 (`accept-stress{A,B,C}-*.png`); about 310 MB private bytes at 10k |
| Q01 | Format check, visual gate, strict lint, locked build on the final tree | PASS (see final gates) |
| F01 | Add Reroute, frame it alone (158 px wide, one member), undo in one step | PASS (`accept-reroute-*.png`) |
| U01 | Select all, Find References, scroll to the last connection at 1648x928 and 1280x720 | PASS (`accept-refs-bottom.png`, `accept-refs-small-bottom.png`) |
| U02 | Empty name with Generated Rust active, then Output; 81 characters | PASS: inline error in both dock states, revision unchanged (`accept-names-empty-*.png`, `accept-names-long81.png`) |
| U03 | 80 uppercase `W` title | PASS: measured ellipsis on canvas, full title retained (`accept-names-long80.png`) |
| Z01 | Toolbar and footer readouts at 20, 90, 100, 110, 115, 200 and 250% | PASS (`accept-zoom-readout-*.png`, `accept-readouts-*.png`) |
| C01 | Marquee two nodes, cut, paste twice without moving | PASS: cascaded copies, relative positions preserved (`accept-paste-second.png`) |

### Performance against the canon budgets

Release profile with temporary instrumentation in an out-of-tree target directory (the source patch was reverted byte-for-byte). 239 Hz display, RTX 4080 SUPER, Vulkan. Graphs are built by cascaded paste (overlapping diagonal, no links) and panned continuously for 8 s with a 2 ms pointer driver; roughly 1,620 frames per sample. Raw lines are in `actions.txt` (`perf-*`).

| Metric | 100 nodes | 1,000 nodes | 10,000 nodes | Budget |
|---|---:|---:|---:|---:|
| Frame interval p50 / p95, framed pan | 4.2 / 8.3 ms | 4.2 / 8.3 ms | 4.2 / 8.3 ms | p95 16.7 / 16.7 / 33.3 ms |
| Frame interval p50 / p95, 100% pan | 4.2 / 8.3 ms | 4.2 / 8.3 ms | 4.2 / 8.3 ms | same |
| Frame interval p99, worst of both | 12.5 ms | 12.5 ms | 12.5 ms | not specified |
| Canvas draw CPU p95, worst of both | 0.05 ms | 0.10 ms | 0.38 ms | not specified |
| Single-node edit, update to end of canvas draw, p95 (n=30) | 0.8 ms | 1.7 ms | 8.5 ms | 50 ms |
| Warm explorer search keystroke, update to end of canvas draw, p95 (n=12) | 0.6 ms | 1.0 ms | 1.1 ms | 100 ms |

Frame interval is the time between consecutive canvas draws and therefore includes present and vsync at 239 Hz. Edit and search figures are CPU-side and exclude scanout; no event-to-photon claim is made. These results are for this host and these scenarios.

### Reconciliation of the 320-case matrix

| State | Original audit | Now |
|---|---:|---:|
| PASS | 195 | 216 |
| FAIL | 3 | 0 |
| BUG | 7 | 0 |
| PARTIAL | 10 | 9 |
| NOT_IMPLEMENTED | 75 | 75 |
| NOT_RUN | 30 | 20 |

Rows originally PASS keep their audit evidence; they were not all re-executed one by one.

- To PASS, native: T002, T003, T105, T145, T214 (`matrix-frame-*.png`), T215, T216, T227, T228, T250, T261, T276, T281, T282, T291, T292, T293 (frame intervals as scoped above).
- To PASS, automated: T298 (`wheel_zoom_keeps_the_world_point_under_the_cursor`), T307 for move, rename, properties, delete and history on all 16 kinds, T309, T312 (`crates/visual/tests/limits.rs`).
- NOT_RUN to PARTIAL: T300 (body hits at seven scales; pins not swept), T303 (maximize/restore through the window manager, caption button not clicked), T313 (Ctrl+A, Delete and Backspace in the explorer search field; other fields not swept).
- Still PARTIAL because the missing part is roadmap work: T071, T075, T083, T130, T275, T277.
- Model-level tests exist but the GUI case stays NOT_RUN: T297, T305, T311.

### Open items that are not reproducible editor defects

- Blocked by environment: multiple DPI settings (T301), screen reader and contrast certification (T302), keyboard layouts (T314), GPU counters and event-to-photon latency (T294; PresentMon needs elevation on this host).
- Outside the authorized scope: Godot bridge and export (T318), runtime semantics (T308), and all NOT_IMPLEMENTED roadmap rows including persistence and recovery.
- Not run for cost, no blocker: sustained leak run (T295), large connected graphs at three densities (T296; the measurement script stalled and was stopped, no result is claimed), and the remaining NOT_RUN sweeps.
- The 30 unequal crops in `artifacts/retest/canvas.csv` belong to a superseded renderer. They were not adjudicated individually; the native replays above replace them for this tree.
- Unreal Engine source remained inaccessible from this host; no source-level parity is claimed.

### Final gates on the final tree

- `cargo fmt --all -- --check`: PASS.
- `cargo xtask visual`: PASS, 64 tests, 0 failures (37 editor, 27 visual).
- `cargo lint`: PASS, warnings denied, no new allowances.
- `cargo build --locked -p editor`: PASS.

No dependency changes, no CI, no commits, no push.

### Addendum: connected graphs and memory soak

Run after the reconciliation above; no production code changed.

- T296 PASS. Sample graph doubled to 112, 896 and 7,168 nodes (128, 1,024 and 8,192 links), framed and panned for 8 s each on the instrumented release build: frame interval p50 4.2 ms, p95 8.3 ms, p99 12.5 ms at all three densities (`connected-*` in `actions.txt`). The earlier stall was a bug in the measurement script.
- T295 PASS for the observed window. 896-node connected graph, debug build, continuous pan, zoom and select-all for 451 s (201 cycles): private memory 433.5 to 439.3 MB (+1.3%), handles 573 to 631, clean exit (`soak` in `actions.txt`). The run ended about 30 s short of the planned 480 s when another window took focus. This does not rule out slower leaks.
- Matrix after these two rows: 218 PASS, 0 FAIL, 0 BUG, 9 PARTIAL, 75 NOT_IMPLEMENTED, 18 NOT_RUN.
- The owner then asked to stop further testing. T300, T303 and T313 remain PARTIAL and the other NOT_RUN rows remain NOT_RUN; no additional results are claimed.

### Addendum: partial rows closed with short checks

The owner authorized short additional checks to close the session.

- T300 PASS: `every_pin_of_every_kind_is_hit_at_every_admitted_scale`, together with the body-hit sweep.
- T303 PASS: caption button clicked, 1648 to 5120 px wide and back, clean exit (`matrix-caption-*.png`).
- T313 PASS for Ctrl+A, Delete and Backspace in the explorer search, palette search, node name and frame name fields; graph content and revision unchanged (`matrix-textfield-*.png`, `matrix-fields-node-name.png`, `matrix-fields-palette-search.png`, `matrix-framefield-cleared.png`). `matrix-fields-frame-name.png` is a missed click and is not evidence.
- Final matrix: 221 PASS, 0 FAIL, 0 BUG, 6 PARTIAL (roadmap work: T071, T075, T083, T130, T275, T277), 75 NOT_IMPLEMENTED, 18 NOT_RUN.
- Gates rerun on the final tree: `cargo fmt --all -- --check`, `cargo xtask visual` (65 tests, 0 failures), `cargo lint`, `cargo build --locked -p editor`: all PASS.
