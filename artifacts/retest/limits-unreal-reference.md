# Manual limitations: how Unreal 5.9 solves them

Date 2026-12-25, base `ee24ac0` with local changes. Unreal paths are under `Engine/Source` at ref `5.9`
unless stated; canon lines are in `docs/Frameworks_Canon.md`. Verdicts and sizes (S under 150 lines,
M under 600, L more) come from read-only research and are estimates until implemented.

## Designers, animation, scene

| Limitation | Unreal | Canon | Way here | Verdict |
|---|---|---|---|---|
| Widget preview draws no textures, icons, exact shadows or outlines | Real preview widget in the designer (`Editor/UMGEditor/Private/WidgetBlueprintEditor.cpp:1761`) | Required (1083, 1248) | Godot renders offscreen, editor shows the pixels in an Iced `shader` widget; no `image` feature | `DO_NOW` (M) |
| Blend spaces: no grid, no smoothing | `Runtime/Engine/Classes/Animation/BlendSpace.h:139-143,909` | Required (1244) | Grid snap in the point editor; smoothing time on the parameter | `DO_NOW` (S, M) |
| Layers filter whole tracks | `AnimGraphRuntime` `AnimNode_LayeredBoneBlend.h:49-52` branch filters and blend masks | Required (1244) | "Bone and descendants" helper over Godot filters; mesh-space rotation blend has no Godot equivalent | `DO_NOW` (M), gap stays open |
| No sync groups | Marker sync in `AnimationAsset.h:333-513` | Required (1244) | Expose Godot sync on blend spaces and Blend2/Add2 | `DO_NOW` (S) |
| No linked layers or cross-layer groups | `AnimNode_LinkedAnimLayer.h` | Required to inventory (1244) | Run-time subtree swapping | `BIG` |
| No 2D/3D scene viewport | `Editor/Kismet/Private/SSCSEditorViewport.cpp:32,111` | Required (602, 1079, 1240) | First orbit/pan/zoom in the preview window; then an embedded viewport with picking | `BIG`, first step M |
| Clips authored in Godot | Persona/Sequencer key their own | Adapt AnimationPlayer, do not rewrite Godot (1244) | At most "open clip in Godot" | `OUT_OF_SCOPE` |
| No material or behavior tree graphs | Separate editors, not Blueprint | Extra scope needing a decision (1092, 523) | Godot VisualShader; state trees | `OUT_OF_SCOPE` |
| A library cannot be reloaded while the game runs | Live Coding patches the process (`Developer/Windows/LiveCoding`) | Disabling it with an explanation is allowed (350, 1024) | A stop, build, run command | Command `DO_NOW` (S); real reload `OWNER_DECISION` |
| Static and variadic extension functions unavailable | Statics are ordinary call nodes; `meta=Variadic` (`CoreUObject/Public/UObject/ObjectMacros.h:1071`) | Not excluded | `ClassDb::class_call_static`; variadics as engine vararg nodes do | `DO_NOW` (S) |
| Construction preview without autoloads | Also without a GameInstance (`UnrealEd/Private/PlayLevel.cpp:1648`); Unreal does show project classes | Isolation required (1240) | Report the omitted nodes | Same as Unreal for autoloads; game classes `OWNER_DECISION` |

## Menus, shortcuts, debugger, compiler

| Limitation | Unreal | Canon | Way here | Verdict |
|---|---|---|---|---|
| Build Settings disabled | Build and packaging settings (not checked in source) | Dialog left open; in the mockup and `editor-design.md:66` | Dialog over the existing Debug/Release choice | `DO_NOW` (S) |
| Project Settings disabled | `Editor/MainFrame/Private/Menus/MainMenu.cpp:238-251` | The manifest holds no settings (970); they stay in `project.godot` | A `project.godot` editor | `OWNER_DECISION` |
| Insert Reroute disabled in the top menu | Double-click spawns a knot (`EdGraphSchema_K2.cpp:7631`) | Menu or double-click (695), already met by the wire menu | Menu and `R` act on the hovered wire | `DO_NOW` (S, M) |
| Report Issue disabled | Opens a URL (`MainFrameActions.cpp:681-686`) | Silent | A local report draft; no address is configured | `DO_NOW` (S) |
| No Rust source export | No Blueprint to C++ export (not checked in source) | Generated Rust is an owned artifact (62, 1007) | Copy the last generated crate, saying when it is stale | `DO_NOW` (S) |
| No graph document export | Asset export (`AssetTools.cpp:3518`), node text (`EdGraphUtilities.cpp:459`) | Fragment import and export (850) | Write a copy without retargeting the tab | `DO_NOW` (S) |
| Shortcuts cannot be changed | User chords and conflict lookup (`InputBindingManager.cpp:433,742`) | Required (570, 605, 643) | One chord table for keys, menus and help; overrides in preferences | `DO_NOW` (M) |
| Debugger cannot change values | Watch tree appears read-only (`SKismetDebugTreeView.cpp`) | No mutation through observation (1234) | None | Same as Unreal |
| Breakpoint conditions read flags and numbers | Breakpoints carry no condition (`Breakpoint.h`) | Typed safe expressions (1205, 1232) | Optional enum or text comparison | Exceeds Unreal |
| Engine allocations not measured | Wraps its own allocator (`MemoryTrace.cpp:799`) | "When measurable" (1215) | Not possible on stock Godot | `OUT_OF_SCOPE` |
| No remote game | Trace over the network (`TraceAuxiliary.cpp:1983`) | Required (1214, 1234) | An authenticated agent on the other machine | `OWNER_DECISION` (L) |
| A node may have no line for a breakpoint | Only impure nodes with code (`KismetDebugUtilities.cpp:983-999`) | Mark invalid, never reassign (1224) | None; correct the manual wording (pure nodes) | Same as Unreal |
| One compiler error per function | All errors in one log, per node and pin (`CompilerResultsLog.h:172`) | A diagnostic per violation (989) | Recover at each execution branch and gather | `DO_NOW` (M) |


## Gameplay systems, resource tools, export

| Limitation | Unreal | Canon | Way here | Verdict |
|---|---|---|---|---|
| Ability logic is not a graph | `GameplayAbility.h:92-116`: activation and end are Blueprint events | Required: abilities work from Rust and from a compiled graph (1196) | A graph ability class that implements `gas_core`'s `Ability` | `BIG` (L) |
| No world or sound cores | Engine subsystems | Out of scope (502) | None | `OUT_OF_SCOPE` |
| Dialogue session values only typed text | Blackboard-style typed keys (not checked in source) | `RPG_Cores_Plan.md:243` plans typed session values | Set and add a session number; test it | `DO_NOW` (M) |
| State authored state holds tags, not effects | `StateTreeEditorNode.h:159,162` | ADR line 117: infinite, non-periodic, tag-only effects | Scoped effects granted on entry, removed on exit | `DO_NOW` (M); effects with modifiers `OWNER_DECISION` |
| A tag condition cannot nest | `GameplayTagContainer.h:902-914` expression tree | Not excluded | Lower nested groups to `TagQuery` | `DO_NOW` (M) |
| A moved file's references are not rewritten | `AssetRenameManager.cpp:406,962,1617` rewrites referencers | Transactional asset rename (1252) | Rewrite exact quoted paths and relative paths; refuse binary and imported files | `DO_NOW` (M) |
| Tools cannot add or remove nodes | `SubobjectDataSubsystem.h:252,264` | Not excluded | Plan add, remove, rename and reparent with the same preview | `DO_NOW` (M) |
| Tools that use cores cannot open scenes with game classes | The editor loads the game's modules | Isolation required (1240) | Load the game library in the tool host | `BIG` |
| Exports from the Godot window not checked | Editor packaging is the engine's own route | No EditorPlugin (1015) | None | `OUT_OF_SCOPE` |

## Result (2026-12-25)

The verdicts above are the research estimate. This is what was built. "Tried" means on screen in the
editor on a disposable project; otherwise the change rests on tests alone.

| Limitation | Result |
|---|---|
| Widget preview | Godot's own pixels in the editor. Tried; the editor keeps the keyboard |
| Blend space grid and smoothing | Done. Grid and snapping tried |
| Layer filtering, sync | Bone branches and sync settings. Fields tried; no clip played |
| 2D/3D viewport | Orbit, pan and zoom in the preview window. Not tried. Embedded viewport not built (`BIG`) |
| Library reload | `Stop, Build and Run`. Not tried. Real reload not built (`OWNER_DECISION`) |
| Static and variadic extension functions | Done. Not compiled into a game with such an extension |
| Construction preview | Omitted nodes are reported |
| Build Settings, Report Issue, both exports | Done and tried. A graph document copy is refused inside the project |
| Insert Reroute | Menu and `R` on the hovered wire. The menu entry and its key tried; inserting on a wire not tried |
| Shortcuts | Can be changed, removed and reset. Tried |
| One compile error per function | One per execution path. Tests only |
| Dialogue session numbers, `happen` | Done. The action list tried; names with declared events not tried |
| State effects and nested tags | Done. Typed in the editor |
| Moved files, tool node changes | Done. Builder and engine tests only |
| Project Settings, remote game, real reload, game classes in previews | Not built: owner decisions |
| Graph abilities, linked layers, embedded viewport, tools opening game-class scenes | Not built: `BIG` |
