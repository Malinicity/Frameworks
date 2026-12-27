# Linux parity checklist

What the Windows tree (branch `main`) has that the Linux branch lacks, as of
2026-12-26. Compared with `origin/Frameworks-Linux` at `3704f73`, which is
`dda6ab4` plus two commits. The evidence for the Windows side is in
[Editor_Retest.md](Editor_Retest.md), from "Windows parity with the Linux branch
and the machine interface" to the end. Nothing below has been run on Linux.

## Before rebooting into Linux

- [ ] **The owner commits and pushes this tree.** What is listed up to "A row of
  a menu or popup" is on `origin/main` (`40a0aa1`). The two `Help` items and the
  installer items that follow it are uncommitted and in no branch; include the
  untracked `crates/editor/src/studio/view/dialog/about.rs`,
  `crates/editor/src/studio/authoring/installer.rs`,
  `crates/editor/src/bin/launch.rs`, `installer/`, `xtask/src/installer.rs` and
  `xtask/src/package/`.

## Merging into `Frameworks-Linux`

- Linux canon 5.20 keeps no Windows code, test or configuration on that branch.
  Do not let the merge bring any in.
- Keep the Linux files for what was ported from Linux to Windows, which that
  branch already does: the export warning told in any language, the refusal of a
  save set or a tool undo over a read-only file, the check of the locked file
  (`storage/held.rs`), the caller lines of the call stack and `NoSymbols`.
- Do not take the Windows debugger: `crates/debugger/src/sys.rs`,
  `sys/symbols.rs`, `sys/unwind.rs`, `sys/fixtures.rs` and
  `session/stack_tests.rs`.
- In `storage/`, start from the Linux files and add only what the items below
  need: `recover_within` and `within` (`journal.rs`, `journal/recover.rs`) and
  `draft::peek`.
- `docs/manual/index.html` of this tree covers both systems: **it replaces the
  Linux branch's copy**.
- Both sides changed `docs/llms.md`, `docs/Editor_Retest.md` (keep both sets of
  entries), `welcome/open.rs`, `welcome/publish.rs`, `welcome/templates.rs` and
  `builder/tests/routes.rs`, among others. Merge these by hand.
- `crates/editor/src/api/tests/project.rs` imports
  `std::os::windows::fs::OpenOptionsExt` and does not compile on Linux. Its case
  of a save cut off holds a file with `share_mode(1)`: make the second
  replacement fail in a Linux way, keeping the assertions.

## Items

Paths are under `crates/`. Test filters run as
`cargo test --locked -p <package> <filter>`; check that the named tests ran.

### Machine interface: 23 verbs to 40

- [ ] **Search and impact**: `search_project`, `trace_impact`, `find_path`.
  Files: `editor/src/api/graph/`, `editor/src/studio/navigate/search.rs`.
  Linux: no platform difference known.
  Check: `-p editor search_and_impact_follow_what_the_documents_hold`.
- [ ] **`edit_documents`**: several documents saved as one or not at all.
  Files: `editor/src/api/edit/`. Linux: the set is published by the Linux
  journal, and the test needs the change described above.
  Check: `-p editor several_documents_are_saved_as_one_or_not_at_all`.
- [ ] **`recover`**: settles the cut-off saves of this project only, and leaves
  what it cannot prove it wrote. Files: `editor/src/api/recover.rs`,
  `editor/src/storage/journal.rs`, `journal/recover.rs`. Linux: the journal
  differs, so write `within` and `recover_within` over it.
  Check: `-p editor a_save_that_was_cut_off_is_finished_by_recover`.
- [ ] **`delete_document`, `move_document`** and `--allow-delete`: confirmed,
  refused while another document needs the file or when it is read-only, not
  journaled. Files: `editor/src/api/files.rs`. Linux: removing a file ignores
  its write bits, so the explicit read-only check must stay.
  Check: `-p editor a_document_another_needs_stays` and
  `-p editor a_read_only_document_is_neither_deleted_nor_moved`.
- [ ] **`run_game`, `debug_game`**: the game runs or is debugged for a set time
  and is gone afterwards; refusal `launch_failed`. Files:
  `editor/src/api/play.rs`, `editor/src/studio/run/unattended.rs`,
  `studio/run.rs`, `studio/run/values.rs`, `studio/build/release.rs` (keeps the
  source a debugger reads lines against). Linux: the debugger is its own
  (ptrace, DWARF).
  Check: `-p editor the_game_is_run_and_debugged_for_a_time_and_is_gone`, then
  `debug_game` on the real engine with a breakpoint reached through a signal:
  the stack must name the calling node.
- [ ] **`sync_catalog`**: the sync of the editor, `engine_only` included. Files:
  `editor/src/api/sync.rs`, `editor/src/studio/reference/fetch.rs`. Linux: no
  platform difference known. Check: run it on the real engine.
- [ ] **Sources, settings, assets and drafts**: `read_source`, `write_source`
  (only in the Rust module folder, from a revision), `read_settings`,
  `change_settings`, `list_assets`, `read_drafts` (refusal `in_use`). Files:
  `editor/src/api/source.rs`, `workshop.rs`,
  `editor/src/studio/project_settings.rs`, `editor/src/storage/draft.rs`
  (`peek`). Linux: path rules and file locks are those of the Linux tree.
  Check: `-p editor api::tests::dialogs`.
- [ ] **`create_project`** and `--allow-create`: a new project beside the open
  one, with no trust. Files: `editor/src/api/making.rs`,
  `editor/src/studio/welcome/create.rs`, `publish.rs`. Linux: keep the `Linux`
  export preset of its templates.
  Check: `-p editor a_project_is_created_beside_without_trust`.
- [ ] **Permissions, schemas and help**: `--allow-all` (every `--allow-` flag,
  never `--trust`), and each MCP tool schema saying what its verb takes and
  needs. Files: `editor/src/api/{access,cli,contract,params,refusal,verb}.rs`,
  `editor/src/mcp/`, `docs/llms.md`, `docs/SKILL.md`.
  Check: `-p editor every_permission_at_once_is_not_trust`, `-p editor mcp`,
  and `editor mcp` by hand: `tools/list` gives 40 tools.

### Editor

- [ ] **Automatic import of new files**: when the window is focused again or the
  Scene panel opens, files copied into the project are imported and listed. Not
  in Safe Mode or while a game, build, export or resource change works; a failed
  import waits for a source or the engine to change. Files:
  `editor/src/studio/assets/intake.rs`, `intake/`, `studio/assets.rs`,
  `studio/run/worker.rs` (one import at a time), `studio/build/release.rs`,
  `studio/resource_tools/apply.rs`, `compose/flow.rs`,
  `builder/src/project/import.rs` (`import_mark`). Every look also lists the
  project again, so a file deleted outside leaves the lists. Linux: regaining focus must
  be tried by hand on Wayland and on X11.
  Check: `-p editor intake`, then copy a picture into an open project.
- [ ] **A file deleted outside Godot** is no longer offered. Files:
  `builder/src/project/imported.rs`. Linux: no platform difference known.
  Check: `-p builder a_record_whose_file_is_gone_is_no_resource`.
- [ ] **File list of a resource property** offers only the classes it takes and
  their subclasses. Files:
  `godot/src/development/tool/compose/property.rs`,
  `editor/src/studio/resource_tools/compose/properties.rs`,
  `studio/view/panels/scene_tree/properties.rs`. Linux: rebuild the development
  library. Check: `-p editor only_files_of_a_class_the_property_takes_are_offered`
  and `-p builder --test native compose` with `GDRUST_GODOT_BIN` set.
- [ ] **New projects hold `assets/images` and `assets/audio`**, the form names
  them, and a creation cut short is still recognized. Files:
  `editor/src/studio/welcome/{templates,create,publish,open}.rs`,
  `welcome/view/new.rs`. Linux: merge with its own changes to these files.
  Check: `-p editor welcome`.
- [ ] **Status line outside node code**: a pause there says "Stopped · the game
  is held outside the code of a node", not "before the node acts". Files:
  `editor/src/studio/run/report.rs`.
  Check: `-p editor a_stop_outside_the_code_of_a_node_is_not_reported_before_a_node`,
  then Pause an idle game.
- [ ] **What can be pressed has a body**: dock, inspector and graph tabs, list
  rows and small buttons; the scene tree is a sunken list; the views of the
  debugger wrap. Files: `editor/src/theme.rs`
  (`raised`, `tab`, `well`), `studio/view.rs` (`flat` is now `chip`, renamed in
  every panel that uses it), `studio/view/panels/*`, `studio/view/tabs.rs`,
  `welcome/view/actions.rs`. Linux: no platform difference expected. Check: look
  at every dock tab.
- [ ] **What stands together is one size**: button groups take equal cells, menu
  names, toolbar buttons and dialog foot buttons share a width, trees indent
  inside the row and the Inspector has one label column. Files:
  `editor/src/uniform.rs` (new, `mod uniform` in `main.rs`), `studio/menu.rs`,
  `studio/given.rs`, `studio/view/*`, `studio/welcome/view*`. Linux: no platform
  difference expected, but the fixed widths were judged with Windows fonts.
  Check: open every dock tab, a dialog and the Project Browser.
- [ ] **One line of bottom tabs, full rows, more contrast**: the dock tabs stay
  on one line that the wheel scrolls sideways, every row of the scene tree ends
  at the edge with `⋯` over the chosen one, and the standard palette sets its
  layers further apart. Files: `editor/src/strip.rs` (new, `mod strip` in
  `main.rs`), `studio/view/panels/dock.rs`,
  `studio/view/panels/scene_tree/outline.rs`, `theme.rs`. Linux: check that the
  wheel moves the tabs there too.
  Check: `-p editor strip`, then turn the wheel over the tabs.
- [ ] **Silver instead of amber, and a soft white text**: `editor/src/theme.rs`.
  Standard: text (214,212,208), accent (228,228,233), `selected` (72,72,78),
  `selected_border` the accent, new `warning` (224,178,112), `string`
  (214,112,196) and `hover` (71,71,74). Dark High Contrast: accent and
  `selected_border` white, `warning` (240,192,122), `string` (255,150,232),
  `selected` (62,62,68), `hover` (66,66,70), text still white. `theme()` uses
  `Theme::custom_with_fn`: the palette's warning is `warning` and `primary.weak`
  is `selected` with `text`, so selected text in a field reads. Warnings take
  `warning` in `studio/view/panels/output.rs`, `findings.rs`,
  `view/dialog/resource_tools/report.rs` and `welcome/view/{new,review,steps}.rs`;
  `TEXT` pins and chips take `string` (`graph/shapes.rs`,
  `view/panels/inspector.rs`). Where the accent no longer says something by its
  hue: differing values are heavier (`view/dialog/diff.rs`; set
  `theme::strong()` only on what differs and name no font), the chosen timeline
  key is larger (`view/panels/timeline/strip/paint.rs`) and running dots have a
  canvas rim (`graph/paint/lit.rs`). Linux: no platform difference expected.
  Check: `-p editor theme::` and `-p editor a_chosen_key_is_drawn_larger`.
- [ ] **Words on light fills are inked dark**: `graph/paint/overlay.rs`
  (`band_colors`: the `ERROR`, `WARNING`, `NOTE` and `DEVELOPMENT ONLY` bands and
  the `!` mark take `canvas`), `graph/paint/trace.rs` (`center` takes the ink;
  wire captions take `text`). Linux: no platform difference expected.
  Check: `-p editor the_words_of_a_band`, then mark a node Development only.
- [ ] **What a node looks like, in every graph**: a soft shadow and a header
  that fades from 12% lighter to 22% darker with a gloss and no line of its own
  (`graph/shapes/body.rs`, new, `mod body` in `shapes.rs`; `graph/geometry.rs`
  with `SHADOW_OFFSET` (0,5), `SHADOW_BLUR` 12 and `paint_bounds`;
  `graph/paint.rs` draws the shadow as a quad). The body is `node_body`,
  (40,41,42) at 0.93, opaque in Dark High Contrast, so a wire behind it only
  hints at itself. Pins stay astride the border. Linux: the shadow is a quad
  shadow of iced_wgpu; look at it on Vulkan.
  Check: `-p editor graph::`, then look at a graph with a wire behind a node.
- [ ] **The edge under the pointer and the glow of the selection**:
  `graph/paint/halo.rs` (new), `graph/gesture.rs` (`Interaction::over`),
  `graph/gesture/hover.rs`. No edge while something is dragged or over the
  minimap. Linux: try the pointer by hand on Wayland and on X11.
  Check: `-p editor the_node_under_the_pointer`,
  `-p editor a_node_under_the_minimap_is_not_marked` and
  `-p editor a_selected_node_glows`.
- [ ] **A row of a menu or popup lights under the pointer**: `theme.rs`
  (`menu_row`), used by `studio/menu.rs`, `studio/given.rs`,
  `studio/view/panels/offer.rs` and `studio/welcome/view/list.rs`. Linux: no
  platform difference expected.
  Check: `-p editor the_row_of_a_menu`, then pass the pointer over every menu
  of the top bar and a submenu.
- [ ] **Help › Documentation (F1) opens the manual**, and the old node
  description is `Help › Selected Node Help`: `studio/help.rs` (`manual_of`,
  `open_manual`), `studio/bindings/table.rs`, `studio/menu.rs`,
  `studio/update/held.rs` (`passes_a_dialog`, moved out of `update.rs`).
  Linux: `open_outside` in `studio/authoring.rs` calls `explorer.exe`; use the
  `xdg-open` of `studio/authoring/pages.rs` there, and ship `docs/manual` in
  the package.
  Check: `-p editor studio::help` and `-p editor studio::update::held`, then
  press F1.
- [ ] **Help › About Frameworks is a window**: `studio/view/dialog/about.rs`
  (new), `Dialog::About`, `Page::Source`. Linux: the platform line reads
  `Linux (x86_64)` by itself; give `Page::Source` its address in `pages.rs`.
  Check: open it, then press its `Manual` button.

### Installer and setup

- [ ] **Setting up the toolchain does not update rustup**: `--no-self-update` in
  `builder/src/environment/setup.rs`, and what runs is now the line shown before
  consenting. Linux: the same line with its own target.
  Check: `-p builder --lib installing_the_toolchain`.
- [ ] **A check names every tool that lacks**, not only the first:
  `builder/src/environment/{tools,findings}.rs` (`both`).
  Check: `-p builder --lib a_machine_that_lacks`.
- [ ] **The package carries the manual** (`manual` in `xtask/src/package.rs`, its
  tests now in `package/tests.rs`), so `Help › Documentation` works in it.
- [ ] **An installer**: Windows has `installer/frameworks.iss` (Inno Setup, the
  owner's one exception to Rust only), `cargo xtask installer`,
  `editor requirements` (`studio/authoring/installer.rs`), the engine found in
  the `godot` folder beside the editor (`beside` in `studio/run/project.rs`) and
  `launch.exe` (`editor/src/bin/launch.rs`, Windows only: do not bring it). How
  Linux is installed, and whether it downloads what lacks, is for the owner to
  decide.


### Repository and documents

- [ ] **Test data** moved from `artifacts/retest/gas-visual/` to
  `builder/tests/data/`; the Linux tests still read the old place.
  Check: `-p builder --test graph_members` and `-p builder --test routes`.
- [ ] **Manual**: after replacing the Linux copy, try the new page "A flying game
  with art and sound" there.
- [ ] **Documentation corrections of 2026-12-26**, in the Linux copies too:
  quick start `cargo xtask editor --godot "<path>" --open` (`cargo run -p
  editor` alone builds no development library), the export preset name, the
  report jobs in `llms.md`, `gas.scopes` in `GAS_Core_API.md`, which buttons
  `Tab` reaches in `editor-design.md`, dialogues described as lines of the
  Dialogue panel (`README.md`, `Status.md`, manual), and connecting an AI agent,
  Codex, Copilot and Antigravity included, with the Linux paths.
- [ ] **The `SKILL.md` page and its test**: `editor/src/api/tests/skill.rs` fails
  when the page does not list a verb of the server; bring both together.

## Documents on `main` that still describe Windows only

Left unchanged, for the owner to decide:

- `docs/Frameworks_Canon.md` (5.19): the supported build and environment are
  Windows x86_64. The Linux branch carries revision 5.20, which makes that tree
  Linux only.
- `CLAUDE.md`: section 5 names Windows x86_64 MSVC as the environment. The Linux
  branch has its own.
