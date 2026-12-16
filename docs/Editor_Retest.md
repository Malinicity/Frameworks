# Native editor remediation — evidence and acceptance ledger

**Status: HOLD.** Evidence recovered from the interrupted Codex session and subsequent owner verification. This is a continuation ledger, not a fabricated completed native certification.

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
