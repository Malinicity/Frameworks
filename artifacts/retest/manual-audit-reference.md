# Manual audit, items 1-13: reference check (canon §2.5)

Base `ee24ac0`. Unreal Engine branch `5.9`, read and not copied. Orchestrator
`92d72754989e5367a470b29718b46c2d6ed12033`.

| Items | Reference | Behaviour there | Difference here | Decision |
|---|---|---|---|---|
| 1-3 | None: kits and quest tables are game content of the cores | No Blueprint/Slate or Orchestrator equivalent | - | Refuse at compile time what the game would drop or refuse |
| 4 | None: a query is not a Blueprint/Slate feature; EQS source not checked | - | - | The States design record governs: refuse, never truncate |
| 5 | Unreal `Editor/UnrealEd/Private/MergeUtils.cpp:1066-1089` | The merge base is the source-control base revision of the file | The recovered draft was taken as the base | The base is the file the draft started from |
| 6 | Not consulted: an engine test already states the contract | - | - | Run that test |
| 7 | Unreal `Editor/Kismet/Private/BlueprintEditor.cpp:9821-9824` | No *New Variable* in function libraries, interfaces or macro libraries. In Orchestrator every script extends a class | A document variable could be made writable | A document value is a constant |
| 8 | Unreal `BlueprintEditor.cpp:9865-9872` | No *New Event Dispatcher* in interfaces, macro libraries or function libraries | A document signal could be created | Signals are offered only with a class |
| 9 | Unreal `BlueprintEditor.cpp:4923,9143` (`FKismetNameValidator`) | Names are checked where they are typed. Signature types are reflected types | Type limits come from GDExtension signals: no equivalent | Refuse name and type at the declaration |
| 10 | None: Unreal derives its list from reflection | - | A hand-kept list | Correct the list |
| 11, 12 | Unreal `Editor/UnrealEd/Private/Kismet2/BlueprintEditorUtils.cpp:3503-3513` | Timelines only in actor blueprints with event graphs; Orchestrator has none | Offered for every class | Offer them only to node classes; the refusal names the timeline |
| 13 | Unreal `Engine/Config/BaseEditorPerProjectUserSettings.ini:801` | `P` makes `ReceiveBeginPlay`, an event that admits latent nodes | `P` makes `Override _ready`, which cannot wait | `P` leads to `On ready` (decided by the owner). An event that exists is reused, not made twice, as `BlueprintEventNodeSpawner.cpp:161-173` does |
| 14 | Unreal `Runtime/Engine/Private/KismetSystemLibrary.cpp:1684` | An overlap filters by class, then answers whether any remain | `Found` and `Count` counted every class | Both cover only the asked class |
| 15 | Unreal `StateTreeExecutionContext.cpp:1783` | `Start` stops a running tree and resets its instance data | A finished tree needed `stop()` first | `start()` stops an ended run first |
| 16 | Unreal `EnvQueryInstance.cpp:223`, `EnvQueryTest_Distance.cpp:76` | An empty context affects only the test that needs it | Every query asked for its target group | A query that reads no target asks for none |
| 17, 18 | Unreal `StateTreeComponent.cpp:190-211` | A tree whose required context is missing does not start | Without a bag or a journal, conditions read 0, as documented in code | Owner decision: keep, or refuse to start |
| 19 | Unreal `DataTableCustomization.cpp:102` | A row is picked by name from a list | Typed numbers, counted from 1 or 0 | Name pickers in the state tree; stored numbers unchanged |
| 20 | Same | Same | An event was typed as 100 plus its row | Events are picked by name |
| 21 | `RPG_Cores_Plan.md:235` | Asks for a visited set; no Unreal equivalent checked | A line is recorded under the state it leads to | Owner decision: recording the line changes saved bits |
| 22 | `quest_core/src/log/input.rs:62` | The core ignores a quantity of zero or less | The journal answered true | It answers false |
| 23 | `RPG_Cores_Plan.md:166` | Hidden objectives are allowed | Nothing reads `hidden` | Owner decision: a public method that reads it |
| 24 | Unreal `DataTableEditorUtils.cpp:589-609` | Renames only the row | Text cells kept the old name | Differs on purpose: cells follow in the same undo step, as dialogues already do |
| 25 | Unreal `AbilitySystemGlobals.cpp:578` | A default table loads only when one is configured | Filler rows needed to link the cores, as the plan states | Owner decision |
| 26 | GAS_Engine `89d8295` `ability_query_runtime.gd:108-116` | Lookup by script takes the first grant | `has_ability` answered false with two grants | True; acting by name still refuses and says to pick a grant |
| 27 | GAS_Engine `ability_runtime.gd:250-262`, guide `activation-and-input.md:131`; Unreal `AbilitySystemComponent_Abilities.cpp` | The original's code never starts an idle `NonInstanced` ability on press; its guide and Unreal do | Same as the original's code | Owner decision; unchanged |
| 28, 29 | GAS_Engine `gameplay_net_transport_multiplayer.gd:44-57` | Binds the game's `SceneMultiplayer`; packets arrive by engine signal | Replaced it; advanced only from a component | Uses the game's object, refuses a live network of the game; advances without components |
| 30 | GAS_Engine `gas_debug_overlay.gd:176-183` | An unknown page is ignored | Showed the attributes page | The overlay names the unknown page and lists the pages |
| 31 | GAS_Engine `gameplay_cue_notify.gd:116` | The handler is private | Offered to graphs as a method | Not a method |
| 32 | GAS_Engine `gameplay_effect_document.gd:289`; Unreal `GameplayEffect.cpp:304` | Definitions are validated where they are edited or saved | Nothing called the validation | Said when the library is installed: errors fail the load check, warnings appear in the game's output |

## Pending decisions (2026-12-25)

The owner asked for each to be settled as Unreal does it, without breaking the
canon or `CLAUDE.md`. Unreal Engine branch `5.9`, GAS_Engine `89d8295`, both read
and not copied. Where the canon and Unreal differ, the canon wins.

| Item | Reference | Behaviour there | Decision |
|---|---|---|---|
| 10 `GasGrant.number` | `K2Node_CallFunction.cpp:2968-3020` `ReconnectPureExecPins` | A call that becomes pure has its incoming execution reconnected to what followed it | Offer it as a read; updating the member splices the execution the same way |
| 17, 18 no bag or journal | `StateTreeComponent.cpp:190-211`; States ADR §5 | A tree missing required context does not start; a failed start leaves it stopped | A tree that reads items or quests refuses to start without the node that answers |
| 21 `has_visited` | None in Unreal; `RPG_Cores_Plan.md:235` | A visited set per dialogue | Record the beat that was presented and ask by the number the editor shows |
| 23 hidden objective | `RPG_Cores_Plan.md:166` | Hidden objectives are allowed | A read-only `objective_hidden` on the journal, for the interface to filter |
| 25 core tables | `AbilitySystemGlobals.cpp:578` | A default table loads only when one is configured | A document installs the cores it has content for |
| 26 two grants by name | `ability_query_runtime.gd:108-116`; `AbilitySystemComponent_Abilities.cpp:989-1004` | "By class" is the first grant, in both | By name acts on the first grant |
| 27 press on idle `NonInstanced` | `ability_runtime.gd:250-262`; canon §6.4, §6.6 | The original's code does not start it; its guide and Unreal do | **Unchanged**: the original's code is the authority. A different behaviour needs the owner to approve it as a discrepancy |
| Project Settings | `Frameworks_Mockup.html` `projectSettings`; Unreal default map | The mockup edits the project name | A dialog with the name and the main scene |
| Game classes in a construction preview | Unreal viewport | Components show as what they are | A node of a generated class shows as the engine class it extends; no project code enters the copy |
| Remote machine debugging | `KismetDebugUtilities.cpp`: no network transport; canon DBG-11 | Blueprint debugging reads instances of the editor's own process | Not built: the local sessions cover several peers |
| Live library reload | Canon line 350 and §5.3 | - | Not built: the canon forbids promising that live instances survive; `Stop, Build and Run` stays |
| State effects with modifiers | States ADR §4.1 | - | Not built: the ADR excludes modifiers from what a state holds |
