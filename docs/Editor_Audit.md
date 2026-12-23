# Frameworks • Native editor forensic audit

16 December 2026 · Windows x64 · Local engineering assessment · **HOLD**

> **Current status (note added 2026-12-21, updated 2026-12-23):** historical audit of revision b4ae739 with local changes. The verdict, counts and findings below describe that tree and are not rewritten. Later work on the findings is recorded in [Editor_Retest.md](Editor_Retest.md), "Closing stabilization session (2026-12-16)" and "The ten original findings on the corrected tree", and in later dated entries; the ten findings of §14 carry a short "Later status" line from those records. The inventory, matrix and missing-functionality sections also predate document persistence, compilation and debugging, the welcome hub with adoption of Godot projects, and state tree authoring ([editor design](editor-design.md), "Current status"). This note reruns nothing and changes no result.

## 1. Executive Summary

Do not accept this build for unsaved work. Seven of thirteen native launches ended in a wgpu validation abort during deliberate testing. A single View → Project Explorer click from a fresh session was enough. A second short path involves resetting zoom and pressing +. The seven exits are observations under targeted probes, not a population failure rate.

The locked development executable builds. All 26 separately invoked Rust tests passed. Both strict verification commands failed at the same Clippy diagnostic. Real GUI evidence supports typed authoring, history and membership editing, with gaps in feedback, rendering and persistence. The 10,000-node count was reached before the stress session failed.

**320 cases · 215 executed · 67.19% execution coverage · 90.70% strict success among executed cases.**

| PASS | FAIL | BUG | PARTIAL | REGRESSION | NOT_IMPLEMENTED | NOT_RUN | BLOCKED |
|---|---|---|---|---|---|---|---|
| 195 | 3 | 7 | 10 | 0 | 75 | 30 | 0 |

| Finding severity | Count | IDs |
|---|---|---|
| P0 | 3 | R01, R02, R03 |
| P1 | 1 | Q01 |
| P2 | 3 | F01, U01, U02 |
| P3 | 3 | U03, Z01, C01 |

Findings count independent remediation records. R01–R03 are three exposure paths with a shared error signature. Q01 accounts for two failed gates. Planned scope is inventoried separately from defects.

## 2. Audited Revision

Local Malinicity/Frameworks HEAD **b4ae739d80fc441c2698c10be86fe5fb200a92c4**, already dirty. 88 tracked files, 41 modified (+2,334 / −587). No initial untracked entries. The fewest assumptions for reproduction require the exact working files, not HEAD alone. See initial.txt, delta.txt and map.txt for paths, per-file changes, SHA-256 and symbols. History includes 3cfa242 membership, 48fa5d2 keyboard/frames, 642992a groups and 11702b3 clipboard. Menu line 311 at HEAD corresponds to working line 398. No checkout, dependency changes, production edits, CI, commit or push. Audit output itself explains the later untracked artifacts entry. Cargo and xtask wrote ordinary local build and verification output.

## 3. Environment and Toolchain

Windows NT 10.0.26300.0, Intel Core i7-14700F, NVIDIA GeForce RTX 4080 SUPER driver 32.0.16.2147. 5120×1440 primary display, window DPI 96. Rust 1.100.1 (20ddd01716, LLVM 23.1.5), x86_64-pc-windows-msvc, Cargo 1.100.1, rustfmt 1.11.0, Clippy 0.1.100. Iced 0.14.0 with wgpu, canvas, advanced and thread-pool. wgpu 27.0.1 and wgpu-hal 27.0.4 Vulkan frames in abort logs. Configured Godot binary reported 4.8.stable.steam.6b1d9928d. Editor says disconnected. Runtime and consumer verification were outside these launches.

## 4. Audit Scope

Authority order for this review was the supplied brief, Frameworks_Canon.md §§3–4, 8–12 and 20–21, the approved HTML and later owner decisions in editor-design.md, then actual native behavior. Reviewed workspace metadata, README, lock, Rust sources, tests, xtask and history with a repository-wide automated inventory and focused manual path inspection. This is not a line-by-line manual proof of every source, lock entry or reference interaction. HTML served only as a design and behavior reference. No browser execution counted toward native coverage.

## 5. Verification Methodology

Launched cargo run --locked -p editor from the root thirteen times, using the native process window, Win32 mouse and keyboard input, foreground checks, client-area captures and process counters. Window decoration was captured separately. No dependency or benchmark harness. Default client 1648×928. Coordinates in actions.txt are client pixels, left/top origin. Button codes 2 left, 8 right, 32 middle. Key notation ^ Ctrl, + Shift. Capture names are extensionless PNG stems. Shots follow input with a short delay, not a GPU completion fence. A stale last frame cannot establish the last command completed.

Each matrix row represents one stated criterion. An enabled menu route tests the visible command path, separate from deeper editor behavior. A disabled capability is NOT_IMPLEMENTED. Disabled click isolation is a separate sequence per menu. No implied passes for implementation, screenshots alone, command dispatch or the HTML. Only rows marked Y enter the execution denominator. NOT_RUN, BLOCKED and absent capabilities are excluded. The high-level test invocation is not added as a 27th Rust test. Counts are case coverage, not line or product coverage.

## 6. Automated Verification Results

~~~text
git rev-parse HEAD exit=0 elapsed_ms=34
git status --short exit=0 elapsed_ms=24
rustc -vV exit=0 elapsed_ms=56
cargo -V exit=0 elapsed_ms=43
cargo fmt --all -- --check exit=0 elapsed_ms=190
cargo xtask visual exit=1 elapsed_ms=1260
cargo lint exit=1 elapsed_ms=1201
cargo build --locked -p editor exit=0 elapsed_ms=284
cargo test --locked -p editor -p visual -p xtask exit=0 elapsed_ms=2239
~~~

Rustfmt returned silently. Locked build reported 0.23 s incremental dev, unoptimized with debug info. Direct test build reported 2.03 s. Each suite printed 0.00 s at Cargo's precision. Four editor tests and 22 visual integration tests, zero failures or ignored cases. No independent compiler warning in successful build or tests. Both failed gates print the build-failed/waiting-for-other-jobs warning and the same useless_conversion error for editor binary and test target. No relaxation or rerouting of the gates. Direct tests establish only their own assertions.

## 7. Native GUI Test Results

**b4ae739** • Outside dismissal and empty OS title verified on the modified tree within the sampled routes. The graph raster returned to the startup hash after outside presses, including Set Health, Explorer, inspector, unused header, toolbar, canvas and footer. The first toolbar probe at x317 was inside File and intentionally excluded. x560 was unobstructed. All nine disabled sequences ended with identical menu images to their respective before captures (checks.txt). Direct switching and nested toggle exercised. Minimize/restore closed File. OS title length zero, internal brand intact, native minimize/restore and close exercised. See title.png, restored8.png and canvas.txt. This does not certify the pristine commit or every focus pathway.

Runs 1, 2, 10, 11, 12 and 13 closed on request. Exit 0 recorded for editor children 2, 10, 11, 12 and 13. Run 1 closed without a retained numeric exit. Runs 3–9 each ended in 0xc0000409. The status label STATUS_STACK_BUFFER_OVERRUN alone does not establish memory corruption. The first recorded panic is a mapped staging buffer, followed by destruction of an in-use surface semaphore. Cargo wrapper exit codes for GUI launches were not captured separately. Dev startup build times are in run*.log. Interaction record spans 15:13:24–15:33:04 local, including restarts and inspection pauses.

## 8. Complete Feature Inventory

The matrix enumerates native menu leaves and the real node catalog. Areas below describe the boundary of each subsystem.

| Subsystem | Assessment | Observed boundary / source under crates/editor/src unless qualified |
|---|---|---|
| Window and menus | PARTIAL | Nine roots, four groups, typed availability. Explorer toggle can abort. studio/menu.rs:57–413. |
| Context | PARTIAL | Priority output/input, topmost node, frame, then approximated wire. Tab and revision checked on opening. graph/context.rs:40–76, studio/update.rs:75–100. |
| Canvas | PARTIAL | World camera, grid, snap, minimap, selection, reduced detail, clipping. Zoom failures R02/Z01. graph/gesture/camera.rs:9–75. |
| Nodes | PARTIAL | 16 Kind variants authorable, Comment is a frame. Layout and pins are design contracts. No proof of executable Function, Macro, Delay or other semantics. crates/visual/src/graph/node.rs:105–216. |
| Pins | PARTIAL | Typed input slots, data fan-out, execution replacement, cycle refusal. Defaults read only. studio/view/panels/inspector.rs:140–168. |
| Organization | PARTIAL | Ctrl/Shift, area, groups, alignment and distribution. Distribution needs ≥3, alignment ≥2. graph/arrangement.rs:17–42. |
| Clipboard | PARTIAL | Owned internal Fragment, new IDs, induced edges. OS clipboard sequence unchanged across group copy/paste. studio/commands.rs:6–81. |
| History | PARTIAL | Monotonic revision, reversible deltas, bounded history and separate sample sessions. No durable recovery. |
| Frames | PARTIAL | Explicit many-to-many membership independent of overlap. Move translates live members, resize leaves nodes. F01. |
| Documents | PARTIAL | Three seeded sessions, open bitset, last close guarded. Switching requests Frame All. studio/workspace.rs:42–147. |
| Panels | PARTIAL | Static groups and symbols, shared filter, Palette and Library use same creation catalog. Inspector edits target, enabled, name, breakpoint. studio/symbols.rs:1–77 and studio/view/panels/inspector.rs:255–282. |
| Dock | PARTIAL | Literal Diagnostics (0), connected-edge references only, initial hard-coded source then topology comments, debugger detached, Output last status. studio/view/panels/dock.rs:11–196. |
| Build and debug | NOT_IMPLEMENTED | No compile/run pipeline here. Check/Validate reports admission status, no new full graph traversal. F9 changes metadata only. studio/update.rs:229–237. |
| Keyboard | PARTIAL | Canvas focus required for commands. Repeat ignored except arrows. Tab and Escape use ignored-event routing. graph/gesture.rs:125–169 and studio/keys.rs:10–116. |
| Persistence | NOT_IMPLEMENTED | No native create/open/save/revert/recovery path. File close changes visibility only. |
| Performance | FAIL | Counts reached. Renderer survival failed. Frame budgets unmeasured. |

## 9. Functional Test Matrix

Evidence L numbers refer to studio/menu.rs. An enabled menu PASS concerns its visible action only. For example, opening Debugger does not exercise a debugger. Partial routes include status-only responses, incomplete inspector or geometry verification, and incomplete checks of framing across group sizes. See actions.txt for precise order. Rust names map to paths in tests.txt.

| ID | Area | Criterion | Status | Ran | Evidence |
|---|---|---|---|---|---|
| T001 | Tooling | Rustfmt | PASS | Y | results.txt / command log or silent format |
| T002 | Tooling | Scoped visual gate | FAIL | Y | results.txt / Q01 |
| T003 | Tooling | Workspace lint | FAIL | Y | results.txt / Q01 |
| T004 | Tooling | Locked editor build | PASS | Y | results.txt / command log or silent format |
| T005 | Rust | studio::keys::tests::shortcuts_respect_modifiers_and_repeat | PASS | Y | cargo_test…log + tests.txt |
| T006 | Rust | graph::arrangement::tests::align_and_distribute_share_rendered_bounds | PASS | Y | cargo_test…log + tests.txt |
| T007 | Rust | studio::workspace::tests::sample_graphs_are_independent | PASS | Y | cargo_test…log + tests.txt |
| T008 | Rust | studio::update::tests::popup_dismissal_preserves_document_and_menu_switching | PASS | Y | cargo_test…log + tests.txt |
| T009 | Rust | warmed_edits_do_not_allocate | PASS | Y | cargo_test…log + tests.txt |
| T010 | Rust | self_link_and_invalid_disconnect_do_not_mutate | PASS | Y | cargo_test…log + tests.txt |
| T011 | Rust | disconnect_fanout_and_incident_links_are_one_history_entry | PASS | Y | cargo_test…log + tests.txt |
| T012 | Rust | clipboard_survives_source_deletion_and_cross_document_paste | PASS | Y | cargo_test…log + tests.txt |
| T013 | Rust | disconnect_history_reuses_owned_delta | PASS | Y | cargo_test…log + tests.txt |
| T014 | Rust | integer_source_is_typed_and_mapped | PASS | Y | cargo_test…log + tests.txt |
| T015 | Rust | minimum_integer_is_a_valid_signed_expression | PASS | Y | cargo_test…log + tests.txt |
| T016 | Rust | frame_refusals_are_atomic_and_member_identity_survives_undo | PASS | Y | cargo_test…log + tests.txt |
| T017 | Rust | frame_history_replays_without_allocations | PASS | Y | cargo_test…log + tests.txt |
| T018 | Rust | frame_layout_and_members_share_one_history_entry | PASS | Y | cargo_test…log + tests.txt |
| T019 | Rust | membership_edits_are_atomic_and_reversible | PASS | Y | cargo_test…log + tests.txt |
| T020 | Rust | execution_replacement_and_capacity | PASS | Y | cargo_test…log + tests.txt |
| T021 | Rust | delete_restores_incident_edges | PASS | Y | cargo_test…log + tests.txt |
| T022 | Rust | refusal_is_atomic | PASS | Y | cargo_test…log + tests.txt |
| T023 | Rust | replacement_and_undo | PASS | Y | cargo_test…log + tests.txt |
| T024 | Rust | revisions_and_identity_survive_history | PASS | Y | cargo_test…log + tests.txt |
| T025 | Rust | group_clipboard_preserves_internal_edges_and_relative_positions | PASS | Y | cargo_test…log + tests.txt |
| T026 | Rust | group_delete_and_disconnect_restore_all_incident_edges | PASS | Y | cargo_test…log + tests.txt |
| T027 | Rust | rejected_group_changes_preserve_revision_history_and_ids | PASS | Y | cargo_test…log + tests.txt |
| T028 | Rust | group_history_does_not_allocate | PASS | Y | cargo_test…log + tests.txt |
| T029 | Rust | catalog_contracts_fit_admitted_storage | PASS | Y | cargo_test…log + tests.txt |
| T030 | Rust | properties_are_reversible_and_allocation_free | PASS | Y | cargo_test…log + tests.txt |
| T031 | Menu | File open / direct switch | PASS | Y | menuFile |
| T032 | File | New Project… | NOT_IMPLEMENTED | N | disabledFile L159 |
| T033 | File | New Graph… (Ctrl+N) | NOT_IMPLEMENTED | N | disabledFile L160 |
| T034 | File | Open Graph / Project… (Ctrl+O) | NOT_IMPLEMENTED | N | disabledFile L161 |
| T035 | File | Open Recent… | NOT_IMPLEMENTED | N | disabledFile L162 |
| T036 | File | Save (Ctrl+S) | NOT_IMPLEMENTED | N | disabledFile L164 |
| T037 | File | Save All (Ctrl+Shift+S) | NOT_IMPLEMENTED | N | disabledFile L165 |
| T038 | File | Save As… | NOT_IMPLEMENTED | N | disabledFile L166 |
| T039 | File | Revert to Saved… | NOT_IMPLEMENTED | N | disabledFile L167 |
| T040 | File | Project Settings… | NOT_IMPLEMENTED | N | disabledFile L170 |
| T041 | File | Preferences… (Ctrl+,) | NOT_IMPLEMENTED | N | disabledFile L171 |
| T042 | File | Close Tab (Ctrl+W) | PASS | Y | closeMenu L172 |
| T043 | File | Close Project… | NOT_IMPLEMENTED | N | disabledFile L173 |
| T044 | Menu | Edit open / direct switch | PASS | Y | menuEdit |
| T045 | Edit | Undo (Ctrl+Z) | PASS | Y | edUndo L176 |
| T046 | Edit | Redo (Ctrl+Shift+Z) | PASS | Y | edRedo L177 |
| T047 | Edit | Cut (Ctrl+X) | PASS | Y | cutReal L179 |
| T048 | Edit | Copy (Ctrl+C) | PASS | Y | edCopy → edPaste L180 |
| T049 | Edit | Paste (Ctrl+V) | PASS | Y | edPaste L181 |
| T050 | Edit | Duplicate (Ctrl+D) | PASS | Y | duplicateReal L182 |
| T051 | Edit | Delete (Del) | PASS | Y | deleteReal L183 |
| T052 | Edit | Select All (Ctrl+A) | PASS | Y | edAll L184 |
| T053 | Edit | Find… (Ctrl+F) | PASS | Y | findMenu L186 |
| T054 | Edit | Command Palette… | NOT_IMPLEMENTED | N | disabledEdit L187 |
| T055 | Edit | Keyboard Shortcuts… | NOT_IMPLEMENTED | N | disabledEdit L188 |
| T056 | Edit | Preferences… | NOT_IMPLEMENTED | N | disabledEdit L189 |
| T057 | Menu | Graph open / direct switch | PASS | Y | menuGraph |
| T058 | Graph | Add Node… (Space) | PASS | Y | addMenu L192 |
| T059 | Graph | Add Variable… | NOT_IMPLEMENTED | N | disabledGraph L193 |
| T060 | Graph | Add Function… | NOT_IMPLEMENTED | N | disabledGraph L194 |
| T061 | Graph | Add Macro… | NOT_IMPLEMENTED | N | disabledGraph L195 |
| T062 | Graph | Add Signal… | NOT_IMPLEMENTED | N | disabledGraph L196 |
| T063 | Graph | Add Comment Frame (C) | PASS | Y | commentMenu L197 |
| T064 | Graph | Insert Reroute (R) | NOT_IMPLEMENTED | N | disabledGraph L198 |
| T065 | Graph | Collapse to Function… | NOT_IMPLEMENTED | N | disabledGraph L200 |
| T066 | Graph | Collapse to Macro… | NOT_IMPLEMENTED | N | disabledGraph L201 |
| T067 | Graph | Expand Node | NOT_IMPLEMENTED | N | disabledGraph L202 |
| T068 | Graph | Auto Arrange | NOT_IMPLEMENTED | N | disabledGraph L204 |
| T069 | Graph | Frame Selection | PASS | Y | frameSelected13 L205 |
| T070 | Graph | Frame All | PASS | Y | frameAll L210 |
| T071 | Graph | Validate Graph | PARTIAL | Y | validate L213 |
| T072 | Graph | Graph Settings… | NOT_IMPLEMENTED | N | disabledGraph L214 |
| T073 | Menu | Refactor open / direct switch | PASS | Y | menuRefactor |
| T074 | Refactor | Rename… | PASS | Y | renameMenu L217 |
| T075 | Refactor | Find References | PARTIAL | Y | refs L218 |
| T076 | Refactor | Go to Definition (F12) | NOT_IMPLEMENTED | N | disabledRefactor L219 |
| T077 | Refactor | Promote to Variable… | NOT_IMPLEMENTED | N | disabledRefactor L220 |
| T078 | Refactor | Change Signature… | NOT_IMPLEMENTED | N | disabledRefactor L221 |
| T079 | Refactor | Replace Node… | NOT_IMPLEMENTED | N | disabledRefactor L222 |
| T080 | Refactor | Extract Function… | NOT_IMPLEMENTED | N | disabledRefactor L223 |
| T081 | Refactor | Inline / Expand | NOT_IMPLEMENTED | N | disabledRefactor L224 |
| T082 | Menu | Build open / direct switch | PASS | Y | menuBuild |
| T083 | Build | Check Graph | PARTIAL | Y | check L227 |
| T084 | Build | Compile (Ctrl+B) | NOT_IMPLEMENTED | N | disabledBuild L228 |
| T085 | Build | Build Debug | NOT_IMPLEMENTED | N | disabledBuild L229 |
| T086 | Build | Build Release | NOT_IMPLEMENTED | N | disabledBuild L230 |
| T087 | Build | Cancel Build | NOT_IMPLEMENTED | N | disabledBuild L231 |
| T088 | Build | Show Generated Rust | PASS | Y | source L233 |
| T089 | Build | Build Settings… | NOT_IMPLEMENTED | N | disabledBuild L234 |
| T090 | Menu | Debug open / direct switch | PASS | Y | menuDebug |
| T091 | Debug | Run (F5) | NOT_IMPLEMENTED | N | disabledDebug L237 |
| T092 | Debug | Stop (Shift+F5) | NOT_IMPLEMENTED | N | disabledDebug L238 |
| T093 | Debug | Pause (F6) | NOT_IMPLEMENTED | N | disabledDebug L239 |
| T094 | Debug | Continue | NOT_IMPLEMENTED | N | disabledDebug L240 |
| T095 | Debug | Step Into (F11) | NOT_IMPLEMENTED | N | disabledDebug L242 |
| T096 | Debug | Step Over (F10) | NOT_IMPLEMENTED | N | disabledDebug L243 |
| T097 | Debug | Step Out (Shift+F11) | NOT_IMPLEMENTED | N | disabledDebug L244 |
| T098 | Debug | Toggle Breakpoint (F9) | PASS | Y | debugBP L245 |
| T099 | Debug | Clear Breakpoints | NOT_IMPLEMENTED | N | disabledDebug L246 |
| T100 | Debug | Watches… | NOT_IMPLEMENTED | N | disabledDebug L248 |
| T101 | Debug | Instances… | NOT_IMPLEMENTED | N | disabledDebug L249 |
| T102 | Debug | Call Stack | NOT_IMPLEMENTED | N | disabledDebug L250 |
| T103 | Debug | Profiler… | NOT_IMPLEMENTED | N | disabledDebug L251 |
| T104 | Menu | View open / direct switch | PASS | Y | menuView |
| T105 | View | Project Explorer | BUG | Y | before5 / R01 L254 |
| T106 | View | Inspector | PASS | Y | inspector L255 |
| T107 | View | Diagnostics | PASS | Y | diag L256 |
| T108 | View | Find References | PASS | Y | references L257 |
| T109 | View | Generated Source | PASS | Y | generated L258 |
| T110 | View | Debugger | PASS | Y | debugger L259 |
| T111 | View | Output | PASS | Y | output L260 |
| T112 | View | Minimap | PASS | Y | mapOff L261 |
| T113 | View | Focus Mode | PASS | Y | focus L262 |
| T114 | View | Snap to Grid | PASS | Y | snap L264 |
| T115 | View | Reset Workspace | NOT_IMPLEMENTED | N | disabledView L265 |
| T116 | View | Dark High Contrast | NOT_IMPLEMENTED | N | disabledView L266 |
| T117 | Menu | Tools open / direct switch | PASS | Y | menuTools |
| T118 | Tools | Godot Scene Picker… | NOT_IMPLEMENTED | N | disabledTools L269 |
| T119 | Tools | Resource Picker… | NOT_IMPLEMENTED | N | disabledTools L270 |
| T120 | Tools | Open in Godot… | NOT_IMPLEMENTED | N | disabledTools L271 |
| T121 | Tools | Sync Project Catalog | NOT_IMPLEMENTED | N | disabledTools L272 |
| T122 | Tools | Dependency Inspector… | NOT_IMPLEMENTED | N | disabledTools L273 |
| T123 | Tools | Validate Project | NOT_IMPLEMENTED | N | disabledTools L274 |
| T124 | Tools | GAS_Core Browser… | NOT_IMPLEMENTED | N | disabledTools L275 |
| T125 | Tools | Connection Settings… | NOT_IMPLEMENTED | N | disabledTools L276 |
| T126 | Menu | Help open / direct switch | PASS | Y | menuHelp |
| T127 | Help | Documentation (F1) | NOT_IMPLEMENTED | N | disabledHelp L279 |
| T128 | Help | Keyboard Shortcuts… | NOT_IMPLEMENTED | N | disabledHelp L280 |
| T129 | Help | Report Issue… | NOT_IMPLEMENTED | N | disabledHelp L281 |
| T130 | Help | About Frameworks… | PARTIAL | Y | about → diag L282 |
| T131 | Help | Environment Info… | NOT_IMPLEMENTED | N | disabledHelp L283 |
| T132 | Align | Align Left | PASS | Y | arr0 L297 |
| T133 | Align | Align Center | PASS | Y | arr1 L298 |
| T134 | Align | Align Right | PASS | Y | arr2 L299 |
| T135 | Align | Align Top | PASS | Y | arr3 L300 |
| T136 | Align | Align Middle | PASS | Y | arr4 L301 |
| T137 | Align | Align Bottom | PASS | Y | arr5 L302 |
| T138 | Align | Distribute Horizontally | PASS | Y | arr6 L303 |
| T139 | Align | Distribute Vertically | PASS | Y | arr7 L308 |
| T140 | Connections | Connect Pins… | NOT_IMPLEMENTED | N | connections L315 |
| T141 | Connections | Disconnect Selection | NOT_IMPLEMENTED | N | connections L316 |
| T142 | Connections | Disconnect All Selected Pins | PASS | Y | disconnectAll L317 |
| T143 | Zoom | Zoom In | PASS | Y | zoom58 L324 |
| T144 | Zoom | Zoom Out | PASS | Y | zoom88 L325 |
| T145 | Zoom | Reset Zoom | PARTIAL | Y | zoom118 L326 |
| T146 | Zoom | Frame All | PASS | Y | zoomAll13 L327 |
| T147 | Menu | Export submenu route | PASS | Y | export |
| T148 | Menu | Align submenu route | PASS | Y | nested11 |
| T149 | Menu | Connections submenu route | PASS | Y | connections |
| T150 | Menu | Zoom submenu route | PASS | Y | zoom58 |
| T151 | Export | Rust Native Debug | NOT_IMPLEMENTED | N | export / menu.rs:290–295 |
| T152 | Export | Rust Native Release | NOT_IMPLEMENTED | N | export / menu.rs:290–295 |
| T153 | Export | Rust Source | NOT_IMPLEMENTED | N | export / menu.rs:290–295 |
| T154 | Export | Graph Document | NOT_IMPLEMENTED | N | export / menu.rs:290–295 |
| T155 | Menu | File disabled-row sequence leaves menu unchanged | PASS | Y | menuFile vs disabledFile / checks.txt |
| T156 | Menu | Edit disabled-row sequence leaves menu unchanged | PASS | Y | menuEdit vs disabledEdit / checks.txt |
| T157 | Menu | Graph disabled-row sequence leaves menu unchanged | PASS | Y | menuGraph vs disabledGraph / checks.txt |
| T158 | Menu | Refactor disabled-row sequence leaves menu unchanged | PASS | Y | menuRefactor vs disabledRefactor / checks.txt |
| T159 | Menu | Build disabled-row sequence leaves menu unchanged | PASS | Y | menuBuild vs disabledBuild / checks.txt |
| T160 | Menu | Debug disabled-row sequence leaves menu unchanged | PASS | Y | menuDebug vs disabledDebug / checks.txt |
| T161 | Menu | View disabled-row sequence leaves menu unchanged | PASS | Y | menuView vs disabledView / checks.txt |
| T162 | Menu | Tools disabled-row sequence leaves menu unchanged | PASS | Y | menuTools vs disabledTools / checks.txt |
| T163 | Menu | Help disabled-row sequence leaves menu unchanged | PASS | Y | menuHelp vs disabledHelp / checks.txt |
| T164 | Dismiss | Node | PASS | Y | outside800 |
| T165 | Dismiss | Inspector | PASS | Y | outside1560 |
| T166 | Dismiss | Explorer | PASS | Y | outside70 |
| T167 | Dismiss | Footer | PASS | Y | outside500 |
| T168 | Dismiss | Empty canvas | PASS | Y | outside960 |
| T169 | Dismiss | Unused header | PASS | Y | outside999 |
| T170 | Dismiss | Uncovered toolbar | PASS | Y | toolbar |
| T171 | Dismiss | Escape | PASS | Y | esc |
| T172 | Palette | On Damage Received creation • increment revision and select | PASS | Y | catalog1 |
| T173 | Palette | Get Health creation • increment revision and select | PASS | Y | catalog2 |
| T174 | Palette | Subtract creation • increment revision and select | PASS | Y | catalog3 |
| T175 | Palette | Set Health creation • increment revision and select | PASS | Y | catalog4 |
| T176 | Palette | Health ≤ 0 creation • increment revision and select | PASS | Y | catalog5 |
| T177 | Palette | Branch creation • increment revision and select | PASS | Y | catalog6 |
| T178 | Palette | Handle Death creation • increment revision and select | PASS | Y | catalog7 |
| T179 | Palette | Print creation • increment revision and select | PASS | Y | catalog8 |
| T180 | Palette | Float Constant creation • increment revision and select | PASS | Y | catalog9 |
| T181 | Palette | Add creation • increment revision and select | PASS | Y | catalog10 |
| T182 | Palette | Multiply creation • increment revision and select | PASS | Y | catalog11 |
| T183 | Palette | Boolean creation • increment revision and select | PASS | Y | catalog12 |
| T184 | Palette | Await Timer creation • increment revision and select | PASS | Y | catalog13 |
| T185 | Palette | Reroute creation • increment revision and select | PASS | Y | catalog14 |
| T186 | Palette | Function creation • increment revision and select | PASS | Y | catalog16 |
| T187 | Palette | Macro creation • increment revision and select | PASS | Y | catalog17 |
| T188 | Window | Native launch and one internal brand, chrome controls | PASS | Y | title start |
| T189 | Clipboard | Graph copy and paste leave OS clipboard sequence unchanged | PASS | Y | pasteOS actions.txt |
| T190 | Selection | Shift marquee adds two nodes to one | PASS | Y | additive |
| T191 | Frame | Second frame shares three members and replays | PASS | Y | twoFrames undoFrame redoFrame |
| T192 | Frame | Copy cut duplicate shortcuts leave frame untouched | PASS | Y | frameCopy frameCut frameDup |
| T193 | Window | Maximize and restore using system API | PASS | Y | maximized restored13 |
| T194 | Context | Lower corner and nested menu at 1280 | PASS | Y | smallEdge smallNested |
| T195 | Window | Minimize / restore with popup | PASS | Y | base8 restored8 |
| T196 | Window | Resize sequence at 96 DPI | PASS | Y | small medium large normal |
| T197 | Menu | Rapid 36-click switch then Escape | PASS | Y | fastMenu fastEsc |
| T198 | Menu | Toggle nested group closed | PASS | Y | nested11 nestedOff |
| T199 | Menu | Export leaves inert | PASS | Y | export |
| T200 | Context | Empty canvas and lower right clamp | PASS | Y | ctxRepeat ctxedge |
| T201 | Context | Frame member node | PASS | Y | rightsetter |
| T202 | Context | Group retains selection | PASS | Y | ctxmulti |
| T203 | Context | Input and output | PASS | Y | rightin rightout |
| T204 | Context | Wire | PASS | Y | rightcable |
| T205 | Context | Frame with active node | PASS | Y | rightheader |
| T206 | Context | Add at right-click location | PASS | Y | addCtx addPal added |
| T207 | Camera | Wheel upper clamp | PASS | Y | max |
| T208 | Camera | Wheel lower clamp | PASS | Y | min |
| T209 | Camera | Middle drag at 20% | PASS | Y | min pan |
| T210 | Camera | Home fit | PASS | Y | returnHome |
| T211 | Camera | Minimap jump | PASS | Y | pasteAt mapClick |
| T212 | Camera | Plus and minus buttons from ordinary scale | PASS | Y | homeAgain zIn zOut |
| T213 | Camera | Ctrl+= and Ctrl+- | PASS | Y | keyPlus keyMinus |
| T214 | Camera | F single and group | PARTIAL | Y | fkey groupF |
| T215 | Camera | 100 percent readout | BUG | Y | zero9 zeroLater Z01 |
| T216 | Camera | Zoom after reset | BUG | Y | run9.log R02 |
| T217 | Selection | Click and clear | PASS | Y | selected11 none11 |
| T218 | Selection | Ctrl click then Shift click | PASS | Y | multi17 multi16 |
| T219 | Selection | Marquee | PASS | Y | marquee |
| T220 | Selection | Group movement then undo | PASS | Y | group13 undoGroup13 |
| T221 | Selection | Four directions | PASS | Y | arrows |
| T222 | Selection | Escape during move | PASS | Y | pendingMove canceled |
| T223 | Selection | Focus loss during move | PASS | Y | focusLoss canvas.txt |
| T224 | Selection | Tab shortcut during move then escape | PASS | Y | dragTab escaped11 |
| T225 | Node | F2 rename and undo / Ctrl+Y | PASS | Y | namefocus name2 nameUndo nameRedo |
| T226 | Node | Empty and 81 character refusal | PASS | Y | blankName over81 |
| T227 | Node | Error visibility with source dock | BUG | Y | hiddenError shownError U02 |
| T228 | Node | 80 wide characters fit | BUG | Y | long80 U03 |
| T229 | Node | Unicode input | PASS | Y | unicode |
| T230 | Node | Target select | PASS | Y | targets targetChanged |
| T231 | Node | Enabled toggle | PASS | Y | bp11 enable11 |
| T232 | Node | F9 metadata | PASS | Y | breakOn bp11 |
| T233 | Node | Move and incident wires | PASS | Y | move13 undoMove13 |
| T234 | Node | Delete connected and restore | PASS | Y | deleteConnected restoreConnected |
| T235 | Wiring | Data replacement output first | PASS | Y | link1 |
| T236 | Wiring | Data replacement input first | PASS | Y | link2 |
| T237 | Wiring | Exec replacement and undo | PASS | Y | execReplace execUndo |
| T238 | Wiring | Incompatible type visible graph unchanged | PASS | Y | badType |
| T239 | Wiring | Same node visible graph unchanged | PASS | Y | self1 |
| T240 | Wiring | Duplicate visible graph unchanged | PASS | Y | dupe1 |
| T241 | Wiring | Release on blank | PASS | Y | invalid1 |
| T242 | Wiring | Float fan-out | PASS | Y | freeInput |
| T243 | Wiring | Escape while linking | PASS | Y | linkEsc |
| T244 | Wiring | Cycle refusal twice and undo previous edit | PASS | Y | cycleFirst cycleRejected cycleRepeat cycleUndo cycleRedo |
| T245 | Wiring | Single cable disconnect and history | PASS | Y | oneOff oneBack |
| T246 | Wiring | Output disconnect and history | PASS | Y | bulkPin pinBack |
| T247 | Clipboard | Empty Ctrl+V | PASS | Y | emptyPaste |
| T248 | Clipboard | Ctrl+C across documents | PASS | Y | init cross |
| T249 | Clipboard | Ctrl+X then Ctrl+V group | PASS | Y | cutKeys pasteKeys |
| T250 | Clipboard | Second ordinary paste remains distinguishable | PARTIAL | Y | pasteTwice C01 |
| T251 | Clipboard | Two distinct context positions | PASS | Y | pastedHere pastedOther |
| T252 | Clipboard | Grouped duplication Ctrl+D | PASS | Y | clonedGroup selected14 |
| T253 | Clipboard | Group delete and undo | PASS | Y | groupDeleted groupBack |
| T254 | Clipboard | Cross-document group copy | PASS | Y | crossGroup persisted |
| T255 | History | Repeated undo | PASS | Y | tripleUndo |
| T256 | History | 4096 limit and refusal | PASS | Y | hist40 exhausted |
| T257 | History | Undo then new edit invalidates redo | PASS | Y | histUndo branch lostRedo |
| T258 | History | Independent tabs | PASS | Y | separate persisted other11 |
| T259 | Frame | C empty | PASS | Y | emptyFrame |
| T260 | Frame | C around selection | PASS | Y | frameKey |
| T261 | Frame | Single Reroute auto bounds | BUG | Y | rr rrFrame rrFrame2 F01 |
| T262 | Frame | Detach and move leaves nonmember fixed | PASS | Y | detach frameMoved frameUndo |
| T263 | Frame | Reattach and select contents | PASS | Y | attach contents |
| T264 | Frame | F2 rename | PASS | Y | frameName |
| T265 | Frame | Delete preserving nodes then undo | PASS | Y | frameDel frameBack |
| T266 | Frame | Resize without moving members | PASS | Y | resizedFrame |
| T267 | Workspace | Collapse / expand Graphs | PASS | Y | collapse expand |
| T268 | Workspace | Inspect symbol | PASS | Y | symbol |
| T269 | Workspace | Ctrl+F and typing without edit | PASS | Y | search |
| T270 | Workspace | Ctrl+K | PASS | Y | ctrlK |
| T271 | Workspace | Space and Ctrl+Shift+P | PASS | Y | space commandP |
| T272 | Workspace | Tab / Shift+Tab traversal | PASS | Y | tab backtab |
| T273 | Workspace | Ctrl+Tab forward and reverse | PASS | Y | cycle backCycle |
| T274 | Workspace | Ctrl+W | PASS | Y | closeKey |
| T275 | Workspace | Library presentation | PARTIAL | Y | library |
| T276 | Workspace | Shift+F12 and scrolling full references | BUG | Y | keyRef refsBefore refsAfter U01 |
| T277 | Workspace | F7 and toolbar admission message | PARTIAL | Y | validation status11 |
| T278 | Stress | 100 selected nodes present | PASS | Y | count100 |
| T279 | Stress | 1000 selected nodes present | PASS | Y | count1000 |
| T280 | Stress | 10000 selected nodes present | PASS | Y | load10 |
| T281 | Stress | Double beyond capacity, verify unchanged display | PARTIAL | Y | cap undo9 |
| T282 | Stress | 10k mixed interaction survives | FAIL | Y | run7.log R03 |
| T283 | Workspace | Disk recovery | NOT_IMPLEMENTED | N | editor-design.md / native scope |
| T284 | Workspace | Resizable docks | NOT_IMPLEMENTED | N | editor-design.md / native scope |
| T285 | Workspace | Full keyboard menu traversal | NOT_IMPLEMENTED | N | editor-design.md / native scope |
| T286 | Workspace | High level semantic lowering | NOT_IMPLEMENTED | N | editor-design.md / native scope |
| T287 | Workspace | Attached debugger | NOT_IMPLEMENTED | N | editor-design.md / native scope |
| T288 | Workspace | Editable pin defaults | NOT_IMPLEMENTED | N | editor-design.md / native scope |
| T289 | Frame | Frame clipboard | NOT_IMPLEMENTED | N | editor-design.md / native scope |
| T290 | Frame | Nested frame ownership | NOT_IMPLEMENTED | N | editor-design.md / native scope |
| T291 | Stress | Full FPS and p50/p95/p99 for 100 | NOT_RUN | N | §16 |
| T292 | Stress | Full FPS and p50/p95/p99 for 1000 | NOT_RUN | N | §16 |
| T293 | Stress | Full FPS and p50/p95/p99 for 10000 | NOT_RUN | N | §16 |
| T294 | Stress | GPU counters and event to photon latency | NOT_RUN | N | §16 |
| T295 | Stress | Sustained fixed-size leak run | NOT_RUN | N | §16 |
| T296 | Stress | Large connected graphs at three densities | NOT_RUN | N | §16 |
| T297 | Camera | Extreme signed coordinates in GUI | NOT_RUN | N | §16 |
| T298 | Camera | Cursor anchoring subpixel error | NOT_RUN | N | §16 |
| T299 | Camera | Culling draw-call counters | NOT_RUN | N | §16 |
| T300 | Camera | Hit accuracy across all scales | NOT_RUN | N | §16 |
| T301 | Window | Multiple DPI settings (requirement removed by the owner, 2026-12-22) | REMOVED | N | §16 |
| T302 | Window | Screen reader and contrast certification | NOT_RUN | N | §16 |
| T303 | Window | Maximize control interaction | NOT_RUN | N | §16 |
| T304 | Window | Pixel diff against browser | NOT_RUN | N | §16 |
| T305 | Frame | Extreme frame size via GUI | NOT_RUN | N | §16 |
| T306 | Frame | Membership across all zoom levels | NOT_RUN | N | §16 |
| T307 | Node | Every edit on every kind | NOT_RUN | N | §16 |
| T308 | Node | Runtime semantics by kind | NOT_RUN | N | §16 |
| T309 | Node | Exhaust all 16384 individual identities | NOT_RUN | N | §16 |
| T310 | Selection | Exact all alignment coordinates and redo | NOT_RUN | N | §16 |
| T311 | History | Inject stale identity via GUI | NOT_RUN | N | §16 |
| T312 | History | Inspect hidden id counters after every rejection | NOT_RUN | N | §16 |
| T313 | Workspace | All shortcut conflicts in every text field | NOT_RUN | N | §16 |
| T314 | Workspace | System key autorepeat across layouts | NOT_RUN | N | §16 |
| T315 | Workspace | All disabled accelerators via keyboard | NOT_RUN | N | §16 |
| T316 | Workspace | All group filters | NOT_RUN | N | §16 |
| T317 | Workspace | Every control at all four sizes | NOT_RUN | N | §16 |
| T318 | Workspace | Godot bridge and export | NOT_RUN | N | §16 |
| T319 | Architecture | Formal panic freedom and allocation proof | NOT_RUN | N | §16 |
| T320 | Architecture | Clean parent binary comparison | NOT_RUN | N | §16 |

## 10. Visual and UX Findings

The approved HTML line 4 specifies canvas #151515, shell #1c1c1d, panel #232324, accent #d4a86a, text #f2f0ec, muted #b5b2ad and a 258/310/250 px left/right/bottom layout. Native theme.rs:4–13 matches those tokens. The 1648×928 capture shows the intended hierarchy, thin separators, compact command icons, rounded nodes, typed circular data pins, triangular execution pins and curved leads. Main uses Segoe UI rather than the first CSS choice Segoe UI Variable. Native widget sizes vary from 10–14 px and the source uses Consolas. No browser pixel or font-metric equivalence claim.

- [Startup](../artifacts/audit/start.png) and [decorations](../artifacts/audit/title.png) show a single internal brand. Gold marks selected tabs and active controls. Hover, subdued disabled labels and the focused name-field border can be compared in catalog1, disabledFile and namefocus. No automated accessibility certification.
- [1280×720](../artifacts/audit/small.png) leaves roughly 702×279 px for the graph. Rightmost and lower sample content falls outside the viewport without an automatic refit. The minimap covers part of the working area. The Graph menu remains visible in smallGraph. The first y447 context click landed below the canvas. A corrected y429 retest showed the clamped popup and the nested alignment menu stayed within bounds (smallEdge, smallNested). 1920×1080 and 2560×1440 provide more workspace without proportionally enlarging fixed panels (medium, large). These are client sizes on one monitor, not four hardware modes.
- [Long label](../artifacts/audit/long80.png), [zoom readout](../artifacts/audit/zeroLater.png), [references](../artifacts/audit/refsAfter.png) document the main legibility and reachability defects. The inspector retains Unicode input in unicode. The node width estimate caps at 228 while full names remain editable.
- Reference HTML line 44 is broader than the native menu. Disabled accelerator labels such as Ctrl+N/O/S, Ctrl+Shift+S, Ctrl+B, F5, F6, F10, F11, F12 and F1 have no equivalent enabled native command. Conversely Ctrl+Y, Ctrl+Shift+P, Home, F and multiple zoom bindings are implemented without uniform menu hints. Reroute can be authored through Palette although Graph → Insert Reroute is disabled. About updates a status visible in Output/Diagnostics. Full keyboard menu traversal remains pending.

## 11. Architectural Compliance

Source and manifest inspection, with map.txt and hits.txt as review aids. Static observations do not count as runtime PASS.

| Canon rule | Evidence and limit |
|---|---|
| HEX-ARCH / NO-ENGINE-DOMAIN | Cargo.toml and crate manifests place visual below editor. Visual graph sources do not import Iced or Godot. Unsafe extension registration sits in crates/godot/src/lib.rs:12 outside core. |
| DATA-FLOW / IMMUTABILITY | Studio messages route to a single active session. Scene is a projection keyed by tab and revision. Selection, search, drafts and camera are mutable UI state. A rejected draft diverges visibly from the model in U02. |
| TYPE-SAFETY / OWNERSHIP | Typed NodeId, FrameId, Pin, Endpoint and Revision. Input slots own links. Fragment capture owns templates. Titles cloned for editing/transfer have an ownership purpose. No proven redundant graph clone. |
| NO-CYCLES | No workspace dependency loop visible. Data cycles checked before displacement in crates/visual/src/graph/session.rs:281–315, demonstrated in cycleRejected. Execution topology is a different contract. |
| LOC-450 | Largest scanned editor source graph/paint.rs 444 physical lines, visual graph/session.rs 432. Source limit stage passed before Clippy. No violation found in scoped Rust. |
| NO-UNSAFE-CORE / NO-PANIC-CORE | Both roots forbid unsafe. No direct unwrap(), expect(), panic!, unreachable! or prohibited formatting macro hit in scoped production source. Not a proof against indirect panic. Renderer dependency panics are evidenced separately. |
| NO-RUNTIME-VM | No VM or interpreter in audited editing path. Integer source emission tests are unrelated to complete graph compilation. |
| NO-SILENT-FAILURE | Typed errors reach status but can be invisible (U02). Scene sync failure falls back to red canvas without forwarding the specific cause at graph/paint.rs:136–140. Static risk, no induced sync failure. |
| NO-REGRESSION | No tests removed. Previous verification receipt in editor-design.md:136–140 and checks.txt isolate a changed conversion. No equivalent parent binary run here. Counts deliberately contain zero confirmed regressions. |
| UI-PREMIUM | Blocked by R01–R03, F01 and visible readout, feedback and dock defects. High contrast and accessibility gates open. |

**Additional review.** No phase identifiers found in scanned implementation/test symbols. graph/shapes.rs:22,64–83,137–176 owns text on geometry rebuild. graph/paint.rs:38–124 prepares both detail levels, then scans wires/nodes and minimap on draws at 231–295. This is visibility filtering, not a spatial index. studio/view/panels/dock.rs:73–87 constructs a row per edited node when source is shown. studio/commands.rs:122–156 and graph/arrangement.rs:32–42 reserve move vectors. These paths warrant profiling. No evidence that each allocation is avoidable. Key and menu bindings duplicate display knowledge, while command admission is shared. Static sample labels and status strings are presentation data. No demonstrated magic-string identity lookup in gesture dispatch. Branch truncation follows toggle in crates/visual/src/graph/session.rs:393–423. Tests support specific refusals, without proving every exceptional path atomic.

## 12. Performance and Memory Findings

Development profile, 1648×928, 96 DPI, same process run 7. In Death Flow select the one node and copy. Duplicate the full selection three times, reselecting all each time. Paste the original four times to reach 12, double and paste one to reach 25. Double twice to 100. Copy all, paste nine times to 1,000. Copy all again, paste nine batches of 1,000. Reselect and inspect counts. Other documents remained resident. Repeated positions overlap heavily. No connections in the stress document. The catalog sweep had already occurred in Event Graph. These measurements describe the whole process, including rendering resources and retained history.

| Selected | Working set MiB | Private MiB | Cumulative CPU seconds | Capture |
|---|---|---|---|---|
| 100 | 192.3 | 357.5 | 1.78125 | count100 |
| 1000 | 259.6 | 986.1 | 4.890625 | count1000 |
| 2000 | 340.1 | 1567.1 | 7.4375 | load2 |
| 3000 | 422.2 | 2149.1 | 10.046875 | load3 |
| 4000 | 495.7 | 2737.6 | 12.6875 | load4 |
| 5000 | 564.9 | 3306.0 | 15.40625 | load5 |
| 6000 | 627.3 | 3868.7 | 18.03125 | load6 |
| 7000 | 691.1 | 4430.8 | 20.734375 | load7 |
| 8000 | 748.5 | 5001.8 | 23.40625 | load8 |
| 9000 | 814.6 | 5566.1 | 26.140625 | load9 |
| 10000 | 883.9 | 6134.2 | 28.890625 | load10 |

Private bytes rose by about 5.40 GB between 1k and 10k. This is neither a GPU memory figure nor proof of leakage. The 10k selection dropped to 9k after undo, then returned to 10k on a later frame. redo10 still shows 9k and pan10 shows 10k. Fixed sleeps and input queues preclude latency conclusions. The 16,384 identity and 4,096 history limits are in studio/workspace.rs:5–6. The failed 20k attempt did not visibly increase the count. Internal counters were not instrumented.

Canon lines 1186–1202 require stable 60 FPS and 16.7 ms p95 at 100/1,000, 33.3 ms stressed p95 at 10k, ≤50 ms interaction/edit feedback and ≤100 ms warm search. **All timing budgets remain unverified.** No p50, p95, p99, dropped-frame, GPU utilization, allocation-per-frame or steady-state leak claim. Warmed allocator tests cover domain edits only. The snapshots cannot isolate renderer, driver, history, or dock costs.

## 13. Adversarial Test Results

- Four rapid sweeps across nine roots ended on Help, then Escape closed it. Gesture cancellation and focus loss returned the selected graph raster (canvas.txt). Ctrl+Tab during a live move was suppressed. Real switching mid-gesture remains unverified.
- In Death Flow with Output visible, 42 batches of 50 Right/Left pairs submitted 4,200 edits. Hist10/20/30/40 (lowercase filenames) show revision 1,000 through 4,000. exhausted shows 4,096 and explicit refusal. Ctrl+Z → 4,097, Down → 4,098, Ctrl+Y unchanged. This demonstrates the limit, recovery and branch behavior.
- Cycle reproduction uses context Add at (886,536), Add (Pure), Subtract Result → Add A, then Add Result → Subtract A twice. Both refused. Undo/redo operated on the previously accepted edge. Invalid type, self, duplicate and missed drag retained the fresh canvas hash and displayed revision 4 after two prior replacement/undo pairs.
- No separate verified data corruption or sustained deadlock. Process aborts invalidate continuity. No automatic recovery was available.

- In run 13 the seven-node starting canvas was restored after every individual arrangement via Edit → Undo. All eight backArr0–7 raster hashes equal alignBase. arr0–7 show the independent results in menu order. Distribution may overlap when graph/arrangement.rs:58–75 computes a negative gap. This is not classified as a regression. Single and group moves also restored their respective starting rasters. Shift marquee selected three nodes. A second frame reported three members. Frame-only Ctrl+C/X/D left revision 21 and the raster unchanged.
- The OS clipboard sequence number stayed unchanged across Ctrl+C and Ctrl+V with all nodes selected. Clipboard contents were never read. The window also maximized to 5120×1417 and restored via the native window API. Direct clicks on the maximize control were not tested.

## 14. Bugs and Regressions

All steps use the local build and default sample unless specified. Paths beginning studio/ or graph/ are relative to crates/editor/src/. The common panic signature is counted once per reproduction family, not once per log.

### R01 · P0 · BUG · Renderer / Explorer visibility

- **Preconditions and reproduction** — Fresh 1648×928 Event Graph. Click View at (580,19), then Project Explorer at (655,58) once. Wait three seconds without further input.
- **Expected** — Side panel hides and the graph remains interactive.
- **Observed** — Process aborted even with one toggle. Earlier captures left1 and hideLeft still show the old frame. No second click required.
- **Evidence and source** — before5, run3–5.log lines 4–16 and final line. studio/view.rs:289–303, studio/update.rs:228–230, main.rs:16
- **Cause assessment** — Confirmed wgpu 27.0.1 Queue::submit validation failure on a still-mapped StagingBelt buffer. Secondary Vulkan semaphore panic during unwind. Changed widget tree and cache lifetime are investigation leads only.
- **Impact** — All unsaved edits in the process are at risk.
- **Recommended correction** — Trace resource reuse across layout changes and isolate a minimal renderer reproduction. Preserve validation.
- **Future acceptance** — Complete 100 hide/show cycles with edited documents and clean teardown on this backend, no panic or missing edits.
- **Later status** — Closed: PASS on 2026-12-16, 100 hide/show cycles on an edited document.

### R02 · P0 · BUG · Renderer / zoom transitions

- **Preconditions and reproduction** — Fresh Event Graph. Select Set Health (770,295), Ctrl+0, wait, click + (1310,137). Also try View → Zoom → Reset, then Frame All.
- **Expected** — Scale changes and all controls continue responding.
- **Observed** — Run 9 aborted before the plus result could be captured. Runs 6 and 8 aborted during related transitions.
- **Evidence and source** — zero9, zeroLater, plus, zoom118, run6/8/9 logs. studio/view/zoom.rs:13–83, graph/mod.rs:126–150
- **Cause assessment** — Same validation signature as R01. Hypothesis of repeated geometry reuse needs testing, including the repeated zero glyph. Shared root cause unproven.
- **Impact** — Ordinary navigation terminates an unsaved session.
- **Recommended correction** — Trace glyph and geometry buffers across 100% redraws and remove invalid lifetime overlap.
- **Future acceptance** — 100 repetitions of reset, plus, minus and frame commands with correct labels and clean exit.
- **Later status** — Closed: PASS on 2026-12-16, 100 sequences of reset, zoom in, zoom out and frame all.

### R03 · P0 · FAIL · Stress / session survival

- **Preconditions and reproduction** — Follow §12 up to 10k. Ctrl+D, Ctrl+Z, Ctrl+A, Ctrl+Shift+Z, Ctrl+A, middle-drag (890,500) to (920,536), wheel +120 over (750,400), Delete. Allow queued events to finish.
- **Expected** — Application survives and results settle.
- **Observed** — Last captured frame still shows 10k selected at revision 31. Process then exited with the same validation failure. Single stress run.
- **Evidence and source** — load10 through clear10, actions.txt, run7.log. graph/paint.rs:38–124,231–295, studio/commands.rs:65–98
- **Cause assessment** — Fault confirmed in wgpu submission. Last triggering input unknown. Neither an out-of-memory diagnosis nor a separate root cause is established.
- **Impact** — High-volume work cannot be trusted.
- **Recommended correction** — Replay with a synchronization point and memory sample after each step. Bisect input order before optimizing.
- **Future acceptance** — Three complete 10k runs with verified counts, delete, undo and normal exit.
- **Later status** — Closed: PASS 3/3 on 2026-12-16; the tree that followed was run once ("The ten original findings on this tree").

### Q01 · P1 · FAIL · Verification / strict lint

- **Preconditions and reproduction** — From root on this tree run cargo xtask visual and cargo lint.
- **Expected** — Both succeed with unchanged lint policy.
- **Observed** — Each exits 1, inner Clippy 101. Redundant Element conversion prevents scoped tests from starting.
- **Evidence and source** — cargo_xtask_visual.log, cargo_lint.log, checks.txt. studio/menu.rs:398, xtask/src/main.rs:36–91
- **Cause assessment** — Confirmed opaque already returns the required Element. HEAD line 311 introduced this expression in b4ae739. Parent used a container.
- **Impact** — Both verification routes blocked.
- **Recommended correction** — Remove only the redundant conversion in a future fix.
- **Future acceptance** — Both commands exit zero, scoped tests actually run, no lint allowances.
- **Later status** — Closed: format check, visual gate, strict lint and locked build passed on 2026-12-16.

### F01 · P2 · BUG · Frame / automatic bounds

- **Preconditions and reproduction** — Open Output. Palette → Reroute, then Comment with that node alone selected. Repeat Comment.
- **Expected** — A valid padded frame contains the reroute.
- **Observed** — Both clicks reject computed bounds. Revision also stays at 14 for catalog14 to catalog15.
- **Evidence and source** — rr, rrFrame, rrFrame2, rrInspector. graph/geometry.rs:8–22, graph/frames.rs:51–68, crates/visual/src/graph/frame.rs:18–32
- **Cause assessment** — Confirmed width 100 + 48 = 148, below FrameRect minimum 158.
- **Impact** — Normal framing fails for a valid catalog entry.
- **Recommended correction** — Clamp automatic bounds to model minima while retaining padding and coordinate checks.
- **Future acceptance** — All 16 single-kind selections frame successfully and undo in one step.
- **Later status** — Closed: PASS on 2026-12-16; a lone reroute frames and undoes in one step, and `every_kind_fits_a_valid_comment_frame` covers the kinds.

### U01 · P2 · BUG · References / inaccessible rows

- **Preconditions and reproduction** — On intact seven-node Event Graph select all and open Find References. Wheel down over (537,809).
- **Expected** — Reach all eight connected references.
- **Observed** — Six rows visible. The two PNG hashes are identical after wheel input.
- **Evidence and source** — refsBefore, refsAfter, refsAll. studio/view/panels/dock.rs:151–196, studio/workspace.rs:156–184
- **Cause assessment** — Confirmed plain column in fixed 250 px dock, without a references scrollable.
- **Impact** — Users can miss dependencies.
- **Recommended correction** — Make results scrollable with keyboard access.
- **Future acceptance** — All eight rows reachable and activatable at 1280×720 and 1648×928.
- **Later status** — Closed: PASS on 2026-12-16, scrolled to the last connection at both sizes.

### U02 · P2 · BUG · Inspector / rejection feedback

- **Preconditions and reproduction** — Keep Generated Rust open. Select Set Health, F2, Ctrl+A, Backspace, Enter. Inspect the field and then open Output.
- **Expected** — Inline refusal or visible receipt explaining how to recover.
- **Observed** — Field remains blank while header retains the old title. Only switching docks exposes the 1–80 character error.
- **Evidence and source** — hiddenError, shownError, blankName. studio/update.rs:219–237, studio/view.rs:311–330, studio/view/panels/dock.rs:121–185
- **Cause assessment** — Confirmed status is routed to selected dock content. Diagnostics count is literal.
- **Impact** — Failure can look like a successful edit.
- **Recommended correction** — Surface local validation in the inspector and expose durable diagnostic context.
- **Future acceptance** — Empty and 81-character inputs show the error immediately in every dock state, with unchanged graph.
- **Later status** — Closed: PASS on 2026-12-16, inline error with Generated Rust and with Output active, revision unchanged.

### U03 · P3 · BUG · Canvas / long label

- **Preconditions and reproduction** — Frame All on Event Graph. Rename Set Health to 80 uppercase W characters and submit.
- **Expected** — Display a bounded, legible label and preserve the full title.
- **Observed** — The text runs into the adjacent Branch header.
- **Evidence and source** — long80, unicode. graph/geometry.rs:8–22, graph/shapes.rs:64–83
- **Cause assessment** — Width capped at 228 with a UTF-16 estimate. Label submitted in full without measured ellipsis.
- **Impact** — Ambiguous ownership of text.
- **Recommended correction** — Measure available space and elide display only.
- **Future acceptance** — No spill for wide Latin and Unicode text across zoom levels.
- **Later status** — Closed: PASS on 2026-12-16, an 80 `W` title shows a measured ellipsis and keeps the full title.

### Z01 · P3 · BUG · Zoom / percentage glyphs

- **Preconditions and reproduction** — Focus canvas at startup and press Ctrl+0. Inspect toolbar and footer after redraw.
- **Expected** — Both read 100%.
- **Observed** — Both read as 1, gap, 0%. The missing digit persists.
- **Evidence and source** — zero9, zeroLater, resetWait, zoom118. studio/view/zoom.rs:9–16,51–83
- **Cause assessment** — Digit formula represents 100. Reusing one cache per digit twice is a hypothesis for the missing glyph.
- **Impact** — Misleading scale and poor readability.
- **Recommended correction** — Isolate repeated-digit draws and correct glyph rendering.
- **Future acceptance** — Both labels show every digit at 100, 110, 200 and bounds.
- **Later status** — Closed: PASS on 2026-12-16, both readouts from 20 to 250%.

### C01 · P3 · PARTIAL · Clipboard / repeated paste

- **Preconditions and reproduction** — Marquee the two left nodes, Ctrl+X, Ctrl+V twice without moving.
- **Expected** — Each inserted selection can be located independently.
- **Observed** — Revision advances 22 to 23 but successive pastes occupy exactly the same positions.
- **Evidence and source** — pasteKeys, pasteTwice, pastedHere, pastedOther. studio/commands.rs:30–62
- **Cause assessment** — Confirmed fixed fragment origin plus 35 on each axis. No successive offset.
- **Impact** — Hidden duplicates. This is an ergonomics risk, no documented requirement to cascade.
- **Recommended correction** — Offer predictable successive placement or explicit overlap feedback.
- **Future acceptance** — Each insertion distinguishable while preserving relative positions and context coordinates.
- **Later status** — Closed: PASS on 2026-12-16, repeated pastes cascade with relative positions preserved.

## 15. Missing and Partial Functionality

Disabled entries are individually classified above. They are roadmap gaps, not broken implementations. File persistence, autosave/recovery, frame clipboard/nesting, dock resize, semantic build, debugger, high contrast, engine tools, complete refactoring and graph-document export remain open. The active sample graph is a real editing session. The initial source body is a static presentation and changes to a topology list after revision changes. Reference lookup is incident-edge enumeration, not a symbol index. Validation is a statement about admitted structural links. Library currently reuses the same creation surface as Palette. The toolbar profile and disconnected engine labels do not establish a running integration.

## 16. Blocked and Unexecuted Tests

The matrix lists explicit residual cases. Run 6 ended before Zoom → Frame All could be observed reliably. A fresh run 13 successfully exercised that command after Frame Selection. Crashes interrupted stress response measurements. Timing instrumentation and alternate DPI environments were unavailable in the exercised workflow. No extra dependencies, new test platform or changed settings were used. Complete per-kind combinations, every invalid transaction's hidden counters, repeated-key differences across layouts, formal allocation guarantees and a clean-revision comparison remain open. A single case may cover a sequence, never every permutation of that feature. Raw action logs include exploratory misses, such as clicking within File over the toolbar, using keyboard shortcuts while a menu had removed canvas focus, and targeting assumed pin positions after a camera shift. Only corrected runs or bounded observations are used for acceptance.

## 17. Prioritized Remediation Backlog

1. Reproduce R01 and R02 on the recorded backend before any renderer change. Keep the original validation signal and isolate the first bad submission. Then replay R03 and verify shutdown.
2. Clear Q01 with no policy changes and rerun both gates. Preserve all 26 existing tests and add focused regression coverage in a later authorized implementation batch.
3. Correct F01, U01 and U02. Retest with both small and default clients. Keep rejection receipts visible with any dock active.
4. Address Z01, U03 and C01, then repeat representative connected graph trials with measured frame timings and controlled memory baselines. Resolve persistence and recovery obligations before acceptance.

## 18. Evidence References

The 400 PNG captures include exploratory intermediate states. The evidence directory is [artifacts/audit](../artifacts/audit/). The Desktop file is a byte-identical convenience copy. Its relative links resolve from the master under docs. From the desktop use Documents/Projectos/Frameworks/artifacts/audit under the user profile. No executable, dependency cache, screenshot of other applications or personal path is required.

- [Chronological input and process samples](../artifacts/audit/actions.txt), [gate timings](../artifacts/audit/results.txt), [scoped log](../artifacts/audit/cargo_xtask_visual.log), [lint](../artifacts/audit/cargo_lint.log), [test output](../artifacts/audit/cargo_test_--locked_-p_editor_-p_visual_-p_xtask.log).
- [Minimal Explorer failure](../artifacts/audit/run5.log), [zoom failure](../artifacts/audit/run9.log), [stress failure](../artifacts/audit/run7.log), [10k selection](../artifacts/audit/load10.png). run.log is launch 1, run2.log through run13.log identify later launches.
- [Source map](../artifacts/audit/map.txt), [pattern review](../artifacts/audit/hits.txt), [test index](../artifacts/audit/tests.txt), [history](../artifacts/audit/history.txt), [initial changes](../artifacts/audit/initial.txt), [line delta](../artifacts/audit/delta.txt), [verification checks](../artifacts/audit/checks.txt).
- canvas.txt hashes a re-encoded PNG crop at client x263 y158 width 1070 height 487. Matching pixels do not establish internal identity equality. SHA256.txt indexes evidence files excluding itself.

## 19. Roadmap Status

Canon lines 1256–1264 require professional editing, transactional behavior, initial real persistence and measured GUI performance. Authoring is operational in a substantial subset. Persistence is absent, strict gates fail and renderer survival is unresolved. The current exit criteria are unmet. No roadmap advancement, compiler or GAS_Core work performed.

## 20. Final Acceptance Assessment

**HOLD.** The popup/title correction is supported for tested routes on this working tree. Do not treat this as release approval. Reopen acceptance only with crash-free reproduction loops, green unchanged gates, verified recovery, corrected editor defects, measured performance budgets and an explicit disposition for the residual matrix. No confirmed regression count should be inferred from prior receipts alone.
