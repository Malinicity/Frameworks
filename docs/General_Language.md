# General visual language and Godot integration

Internal engineering record. It is not part of the product documentation.

Implementation order for the delivery the canon calls "General visual language and catalog" (§21). It replaces every earlier version of this order. It says what exists, what has to change, in which file, how, in which order and what proves it.

**Source baseline:** commit `4ca2f6de7577d4636a222a95fbfb99c62ce4cab2`, canon 5.6. Paths are relative to the repository root. Before starting on a newer checkout, compare the contracts named here with the code, keep what is already done and report only real differences. Never reset to the baseline.

**How claims are marked.** *Verified* means it was read in this code or executed with the pinned engine and binding while this document was written (§22). *To prove* means the block that needs it must demonstrate it before building on it.

**Reading it today.** The order below is kept as it was given. **Now**, "today", "does not exist" and the line counts describe the code it was written against, not the current checkout. A **Since** paragraph states what the source at commit `a3577a5` does; it is not a trial or an acceptance record, which are in [Editor_Retest.md](Editor_Retest.md). A statement without one has not been checked again. The OpenRPG sandbox named here is frozen at present (`CLAUDE.md` §17).

## Contents

1. Authority, limits and how to work
2. Owner decisions already taken
3. What exists and must be preserved
4. Delivery in six blocks
5. Numbers: `Float` becomes `f64`
6. Document format: schema 8
7. Native members in documents
8. The catalog of real signatures
9. Values and the native boundary
10. References and ownership
11. The project as one unit of compilation
12. Classes, inheritance, interfaces and lifecycle
13. Flow, state and functions
14. Signals, waits and timelines
15. Exported properties and their evolution
16. Scenes, construction and data authoring
17. Standard library and curated nodes
18. Networking and editor-only operations
19. Editor
20. Build, export, headless use and debugging
21. Acceptance: scenarios, parity table, gates and performance
22. Evidence behind this document

---

## 1. Authority, limits and how to work

1. [Frameworks_Canon.md](Frameworks_Canon.md) governs. [Compiler_Semantics_ADR.md](Compiler_Semantics_ADR.md) settles executable details under it. This document adds no authority: where it disagrees with the canon, the canon wins and the disagreement is reported. Applicable chapters: 1–4, 5.2–5.3, 12–15, 17.1–17.2, 18.1, 20 and phase 6 of 21.
2. `CLAUDE.md` governs how the work is done: one agent, no subagents unless the owner asks for them, no extra worktrees, no Python, no new CI, no commits or pushes unless the owner asks. Code, documentation and tests in English; communication with the owner in Spanish.
3. Pinned and not to be changed: Windows x86_64 MSVC, Rust 1.100.1, edition 2024, Iced 0.14, Godot 4.8 stable, gdext 0.5.6, wgpu. The one authorized change is a feature of the same gdext version (§2, decision 4).
4. Out of this delivery: GAS_Core and everything that needs it, specialized pose, widget and utility workspaces, advanced debugger (watches, call stack view, profiler), MCP, packaging and distribution certification. General animation, UI, networking, editor operations, timelines, scene authoring and basic debugging are **in**.
5. Engineering rules that apply to every change: 450 physical lines per production file and shipped template; no `unwrap`, `expect`, `panic!` or `format!`; no `unsafe` in core crates; no lint exceptions; no engine, Iced or filesystem dependency in `crates/visual` or `crates/compiler`; no VM, interpreter or run-time dispatch by node identity; no silent failure; no phase names in files, modules, functions or tests.
6. Never invent a signature, a behavior of a reference or a result. If the binding cannot express something required, isolate the smallest failing case, record it, mark the row *blocked* and continue with independent work. A similar node, a placeholder or an instruction to write code by hand is not an equivalent.
7. Implement and test in this repository first, without a game. Then redeploy the copy in the OpenRPG sandbox and test there with the real game (`CLAUDE.md` §17). Nothing is ever fixed in the sandbox: a failure is fixed here, tested here, redeployed and tested again.
8. Keep `docs/Editor_Retest.md` current during the work, with evidence under `artifacts/retest/`. Preserve earlier evidence.

### Files that must be split before they grow

These files are close to the limit and this delivery extends all of them. Split by responsibility in the same change that first needs the room; do not squeeze code to stay under the number.

| File (lines) | First split |
|---|---|
| `crates/visual/src/document/mod.rs` (413) | dialect and schema selection into `document/dialect.rs` |
| `crates/visual/src/document/encode.rs` (389), `decode.rs` (351) | declarations into `encode/symbols.rs`; `decode/` already exists |
| `crates/visual/src/graph/kind.rs` (383) | labels, categories and descriptions into `graph/kind/text.rs` |
| `crates/visual/src/graph/value.rs` (381) | engine value types into `graph/value/builtin.rs` |
| `crates/visual/src/graph/session.rs` (393), `authoring/mod.rs` (397), `authoring/diagnostics.rs` (417) | by command and by rule family |
| `crates/compiler/src/lower/function.rs` (403), `lower/shared.rs` (407) | `node_term` into `lower/step.rs` |
| `crates/compiler/src/emit/classes.rs` (407) | lifecycle and `resume_due` into `emit/lifecycle.rs` |
| `crates/compiler/src/emit/stmt.rs` (396) | native calls into `emit/native.rs` |
| `crates/compiler/src/emit/templates/support.rs.tmpl` | references into `refs.rs.tmpl`, numbers into `numbers.rs.tmpl` |
| `crates/builder/src/store.rs` (402), `install.rs` (345) | by operation |
| `crates/editor/src/studio/files.rs` (433), `run.rs` (403), `declare.rs` (396) | by command |

---

## 2. Owner decisions already taken

The owner accepted these. Do not reopen them.

| # | Decision | Consequence |
|---|---|---|
| 1 | `Float` is `f64` | §5. Changed now because no user document depends on `f32` |
| 2 | A visual class that derives from another visual class **contains** what it inherits; the generated Godot classes are siblings under the same engine base | §12.2. gdext 0.5.6 admits only engine classes as `base`, *verified*. Visual code sees the relation; Godot and GDScript do not. Recorded in the parity table as an *expressly accepted difference* for BP-01, never as verified and never as blocked |
| 3 | One library per project, made of all the documents of the project | §11 |
| 4 | The gdext feature `experimental-godot-api` is enabled, in the same version 0.5.6 | §8.4. Without it the navigation classes do not exist in the binding, *verified* |
| 5 | Delivery in six blocks, each with its own exit | §4 |

The following language rules were undefined. They are fixed here and recorded in the ADR when the feature lands (§13, §14): a path inside `Sequence` or a loop that waits delays what follows it; loop bounds are start inclusive, end exclusive; mutable state at document level does not exist.

`experimental-threads` stays off. Consequence, *verified*: `ResourceLoader::load_threaded_*` is not in the binding. Threaded loading is a *blocked* row unless a checked dynamic call is proven; it is not a reason to enable the feature.

---

## 3. What exists and must be preserved

| Area | Where | Keep |
|---|---|---|
| Environment checks (AF-01 to AF-03) | `crates/builder/src/environment/` | TOML read with `toml_edit`, complete toolchain identity, no inherited flags. Do not redo. Two defects remain: §20.5 |
| Per-profile installation (AF-04) | `crates/builder/src/install/formats.rs`, `store/build.rs` | `Record`, `Slot`, `Origin`; `windows.editor.debug` is the last installed, `windows.debug` and `windows.release` only their own |
| Filesystem errors (AF-05) | `paths.rs`, `install/transaction.rs`, `install/list.rs` | Operation and path in every message. The cause of `os error 5` is unknown: no blind retries |
| Debugger honesty (AF-06) | `crates/compiler/src/origin.rs`, `crates/debugger` | `ReceiverRole::Unavailable` stays honest. §20.6 says what may improve |
| AF-07, AF-08 | `docs/Editor_Retest.md` | Editor distribution and the iteration sample count are known limits, not work of this delivery |
| Compiler | `lower::program → verify::program → emit::program` in `crates/compiler/src/lib.rs` | Same three stages, same IR. No second compiler, IR or backend |
| Editor | `crates/editor/src/studio`, `storage` | Commands, plans, sessions, history, workspace, recovery, merge, accessibility |

Independent bounds, not to be confused: 16 documents per compilation (changes in §11), 16 documents in an inheritance chain (`authoring/imports.rs`), 16 pending continuations per wait and instance, 32 ports per side, 4 nested collections, 4,096 symbols, 64 graphs and 16,384 nodes per document. Except the first, they stay.

What does **not** exist, although earlier orders assumed it: a `NodeDefinition` type, a descriptor registry, language interfaces, constants, timelines, exported-property metadata, engine value types, bookmarks, project-wide compilation and any export command.

**Since.** Constants, timelines, exported properties, engine value types, bookmarks, project-wide compilation and export exist, as do classes that keep interfaces (§§9, 11–15, 19, 20). The bound of 16 documents per compilation is now 256 (`visual/src/authoring/imports.rs`), and the two builder defects of §20.5 are corrected.

---

## 4. Delivery in six blocks

Each block leaves the product buildable and is closed only by its exit. Later blocks may start only on closed ones. Within a block, the order given is the order of work.

### Block 1. Foundations

No new user-visible node. It removes everything that would have to be redone later.

1. `Float` to `f64` (§5) and its ADR change.
2. Schema 8 (§6) with room for the records of §7, §9, §12, §13 and §15.
3. Native records in `semantic` (§7).
4. Catalog extraction, descriptors and index (§8), the gdext feature, exact numbers in the JSON reader.
5. Reference representation (§10).
6. Project-wide compilation (§11).
7. The two builder fixes (§20.5).

**Exit:** every existing document opens, saves and compiles with the same observable behavior except the precision of floats; a project with three documents that import each other builds one library with the classes of all three while only one is open; the catalog is generated from the installed engine and the conformance build of §8.5 passes; all gates of §21.4 pass.

### Block 2. First playable result

Native base class, merged lifecycle, calls, properties, singletons, `Vector2`, input, `move_and_slide`, one exported property, one signal, contextual search by receiver and dragged pin.

**Exit:** scenario A, 2D part (§21.1), built in the real editor in a clean project without handwritten code; editing the property of an instance in Godot starts no Cargo build.

### Block 3. Complete language

§9 complete, §12.2–12.4, §13, §14.1–14.3: value types, collections, flow, stateful nodes, constants, imports of functions, macros, structures, enumerations and interfaces, inheritance, interfaces, signals of other objects.

**Exit:** scenario E and the class part of F (inheritance, interface, resource class, handwritten Rust in both directions); every language case compared with independently written, checked Rust in both profiles.

### Block 4. Game objects, properties and export

§15, §16, physics, resources, timers and debug rows of §17, export and headless commands (§20.2–20.4).

**Exit:** scenarios B and J, the rest of F and the 3D part of A; both profiles exported from the editor and from the command line, running outside the checkout.

### Block 5. Services

Animation, audio, UI, persistence, navigation, timelines (§14.4) and data tables.

**Exit:** scenarios C, D, G and K.

### Block 6. Networking, editor operations, maintenance and parity

§18, the rest of §19 and the parity table.

**Exit:** scenarios H and I; the table of §21.2 complete with a state and evidence per row; final gates; the canon's phase 6 exit checked clause by clause.

---

## 5. Numbers: `Float` becomes `f64`

**Now.** `Float` is `f32` in the literal, the IR, the emitted code, the support template, the facade and the document words. Godot's `float` is 64 bits: GDScript, `Variant`, `_process(delta)` and saved scenes use it. With `f32`, a GDScript `0.1` returns from compiled code as `0.10000000149…`.

**Since.** `Float` is `f64`. The `SCHEMA` of `compiler/src/identity.rs` has moved on to 7.

**Change.** One numeric type `Float`, stored and computed as `f64`. There is no second float type in the language. `f32` exists only at the edge, where an engine signature or a vector component is single precision.

| File | What to change |
|---|---|
| `crates/visual/src/graph/literal.rs` | `Float(u64)`; `new(f64)`, `get() -> f64`, bits with `to_bits`; parsing and printing as `f64` |
| `crates/visual/src/graph/value.rs` | `DataType::label()`: `"f32"` becomes `"f64"` |
| `crates/visual/src/graph/{kind,contract,relation}.rs`, `graph/session/error.rs`, `semantic/values.rs` | descriptions, pin labels and messages that say `f32` |
| `crates/visual/src/document/{names,values}.rs` | §6.2 |
| `crates/compiler/src/ir.rs` | `Atom::Float(f64)`, `Const::Float(f64)` |
| `crates/compiler/src/lower/number.rs` | `float_faults`, `fits`, `rounded`; the limits stay `-2^63 .. 2^63`, both exact in `f64` |
| `crates/compiler/src/emit/{ty,number,facade,classes}.rs` | type spelling, constants through `f64` bits, `as f64`, `engine_ty` returns `"f64"` |
| `emit/templates/support.rs.tmpl` | `divide_float`, `remainder_float`, `divide_or_float`, `to_int`, `finite` |
| `emit/templates/waits.rs.tmpl`, `emit/classes.rs::lifecycle` | `Pending::Time(f64)`, `advance(delta: f64)`; the line `let delta = delta as f32;` and the range test against `f32::MAX` become a finite, non-negative test |
| `crates/editor/src/studio/{wires,assist/tests}.rs` | type names only. The `f32` of layout, zoom and widgets is not the language: leave it |

Both `emit` output and its identity change: raise `SCHEMA` in `crates/compiler/src/identity.rs` to 5.

**The single-precision edge.** One support function, `narrow(value: f64, site) -> Outcome<f32>`: rounds to nearest and faults `NotFinite` when a finite `f64` becomes infinite. It is used when a native argument has `meta: float` and when a vector, color or transform is built. Reading a component widens exactly. The editor shows on the pin that the native parameter is single precision. This is the only implicit numeric change of representation and it belongs to the boundary; the ADR says so.

**ADR.** Rewrite decision 3 and every mention of `f32` in decisions 1–8 and in the implementation notes. New acceptance values: `f64::MAX * 2.0` faults at the multiplication; `ToFloat` of `9_007_199_254_740_993` yields `9_007_199_254_740_992.0`; `9.3e18` to integer still faults; `-0.0` converts to `0`; the largest admitted value below `2^63` is `9_223_372_036_854_774_784`; `1.0e39` assigned to a vector component faults `NotFinite`. Keep the rest: finite only, explicit conversions, no floats as keys, no fast-math.

**Proof.** The numeric cases of `crates/compiler/tests/cases/{numbers,numeric}.rs` with the new values, in both profiles; a round trip of `0.1` through the engine from handwritten Rust that returns exactly `0.1`; a `Delay` accumulated over many steps compared with handwritten Rust.

---

## 6. Document format: schema 8

### 6.1 Rules

`SCHEMA_VERSION` becomes 8 in `crates/visual/src/document/mod.rs`. If a newer checkout already uses 8, take the next number. `CATALOG_VERSION` stays 1 unless the meaning of an existing core word changes; native signatures never change it, they carry their own revision.

**Since.** `SCHEMA_VERSION` lives in `crates/visual/src/document/dialect.rs` and is 13; `CATALOG_VERSION` is 1. After 8, the schema of this delivery, came: 9, nodes that only a Debug build runs; 10, members not to be used any more; 11, a dialogue act that trades two items; 12, state trees; 13, what a state tree says beyond its first form and the identities of a query that its places do not tell. Spatial queries need 12 too. State trees are designed in [States_Core_Design_ADR.md](States_Core_Design_ADR.md), not here.

All additions of this delivery share schema 8, so its grammar is designed complete in block 1: every record below has a reader, a writer, a merge rule and a round-trip test before any of them is written by the editor.

| Record or word | Used by |
|---|---|
| type words `f64`, `name`, `path`, `rid`, `vector2`…, `weak=`, `interface=` | §5, §9, §10, §12 |
| `native` … `end native` | §7 |
| `interface`, `implements`, `constant`, `timeline`, `table` | §12.4, §13.4, §14.4, §16.4 |
| `library "<Name>"` and `excluded` of the document | §11 |
| `export` line of a class variable, `remote` line of a function | §15, §18.1 |
| new core node words and pin words | §13, §14 |
| `unknown` | §6.3 |

Keep: content is written in the oldest schema that can hold it, opening never rewrites, encoding the same document twice gives the same bytes, all bounds are checked before allocation. Zoom, tabs, bookmarks and preferences stay out of the document. Layout stays out of the compile identity.

### 6.2 Floats in older documents

A document of schema 7 or older says `f32`. Read the word as `Float` and parse its decimal text **as `f64`**: the text is what the author typed, so `0.1` becomes exactly the `0.1` they meant. Never go through `f32`. The words `literal-f32`, `to-f32`, `divide-f32`, `remainder-f32`, `divide-or-f32`, `truncate-f32`, `floor-f32`, `ceiling-f32` and `round-f32` remain readable and have an `-f64` form that is the only one written. A document whose content mentions `Float` needs schema 8 when it is next saved. Implement it as a table per dialect in `document/names.rs`, not as a special case in the reader.

### 6.3 Unknown content

**Now.** `decode.rs::node` and `endpoint` fail with `Problem::UnknownName`, so one unknown word makes the whole document unreadable, while canon 12.4 requires unknown nodes to be preserved. Missing *declarations* are already preserved by `graph/session/unresolved.rs`.

**Since.** An unknown node is read and kept as `Kind::Unknown`.

**Change.**

- A missing native class or member is not unknown content: the record of §7 carries its name and signature, so the node keeps its pins and is reported as unavailable.
- Within schema 8, an unknown node word is kept as `Kind::Unknown(SymbolId)`, pointing to an `unknown` record of the document that holds the word, the rest of the line and the pin words, at most 4 KiB per node. It is written back byte for byte, shows as an unresolved node, can be moved, disconnected or deleted, and blocks compilation with its name.
- A document of a newer **schema** or newer **catalog** is refused with the existing message and its file is not touched. Never open it partially and never save an approximation.

**Proof.** Round trip of a document with unknown nodes connected on both sides; hostile sizes refused before allocation; the two existing `.fwdoc` files of the repository (`crates/editor/src/studio/authoring/proof.fwdoc`, `crates/editor/src/studio/build/tests/iteration/demo.fwdoc`) used as compatibility inputs on copies.

### 6.4 Merge

Extend `crates/visual/src/document/merge/` and `crates/editor/src/studio/files/merge.rs` to every new record, by identity and with the base delta. Report as conflicts: both sides rename the same symbol differently, delete against edit, incompatible type of the same member, duplicate table key, and a signature taken at two different revisions. Reordered execution outputs are never resolved alphabetically.

---

## 7. Native members in documents

**Now.** `semantic/interface.rs` already solves the same problem for classes of other documents: an `Import` keeps `Taken` members with their signature, and `taken_contract` resolves `Get`, `Set`, `Call`, `Emit` and `Handler` without the source being open. `DataType::Object` can only name a class declared in or imported by the document.

**Since.** `Symbols::natives` holds `Native` and `NativeMember` records (`semantic/native.rs`).

**Change.** Reuse that mechanism. Do not add one `Kind` per engine method and do not add a parallel node system.

1. In `crates/visual/src/semantic/types.rs` add

   ```rust
   pub struct Native {
       pub id: SymbolId,
       pub name: Box<str>,            // "CharacterBody2D", "Input", "Vector2", script class name
       pub sort: NativeSort,          // Class, Singleton, Builtin, Utility, Script { uid, path }
       pub lineage: Box<[Box<str>]>,  // engine ancestors, nearest first
       pub holding: Holding,          // Identity or Counted (§10)
       pub members: Vec<NativeMember>,
   }
   pub struct NativeMember {
       pub id: SymbolId,
       pub name: Box<str>,
       pub revision: u64,             // digest of the signature as it was taken
       pub shape: Shape,
   }
   ```

   and `natives: Vec<Native>` in `Symbols`. Only members the document uses are stored.
2. Extend `Shape` with `Constant(Literal)` and `Enumeration { cases, flags }`, and `Shape::Function` with `receiver: Instance | Static | None`, `overridable`, `context` and, per port, whether it has an engine default and whether it is single precision or a narrow integer. Documents' own imports use the same shape with neutral values.
3. Split the body of `taken_contract` into a function over `(title, id, &Shape)` and call it for both `Taken` and `NativeMember`. One resolver, one set of tests.
4. `DataType::Object(id)` and `DataType::Enum(id)` may name a `Native` or a native enumeration. `Symbols::inherits`, `superclass`, `target_pin`, `access`, `purity` and `instance_of` consult `natives` too.
5. `authoring/interfaces.rs` already computes and applies the update of taken members as a plan. Add natives to it: same identities for members that keep their name, preserved orphan ports for what disappeared, nothing rewired silently.
6. Choosing a native member in the palette adds or extends the `Native` record and creates the node in **one** undoable transaction (`authoring/plan.rs`).

The compiler reads only the document. It never needs the catalog, so a compilation is a function of its input. That a record still matches the installed engine is checked by the build (§20.1); what was taken from another extension is compared with the catalog stored for the project, without starting Godot. A `Script` sort in an older document is read and refused (`FC0034`).

**Proof.** Create, undo, redo, copy and paste between documents, merge and round trip of nodes over natives; a record whose member changed in the catalog is reported, keeps its wires and recovers when the member returns.

---

## 8. The catalog of real signatures

### 8.1 Where it lives

| Piece | Place | Dependency |
|---|---|---|
| Descriptor types, immutable snapshot, search index | `crates/visual/src/catalog/` | none |
| Running the engine, reading its dump, joining the binding's exclusions, caching | `crates/builder/src/catalog/` | process, disk |
| Showing, refreshing, offering | `crates/editor/src/studio/assist.rs`, `wires.rs`, `view/panels.rs` | Iced |

### 8.2 Extraction

Run the validated engine with `--headless --dump-extension-api-with-docs` in an empty directory owned by the program, with the process handling of `crates/builder/src/run.rs` (argument list, time limit, cancellation, bounded output). Without `-with-docs` the dump has no descriptions. Do it on explicit setup or refresh, never when a document is opened, searched or hovered. Cache the resulting snapshot by engine digest, binding version and reader version, in the store the builder already owns. Publish a snapshot only when complete; on failure keep the previous one, marked with its engine. The raw JSON is not committed, distributed or required at run time.

What the dump has, *verified*: classes, methods with argument types, defaults and width (`meta`), `is_const`, `is_static`, `is_virtual`, `is_vararg`, properties with getter, setter and index, signals, enumerations, constants, singletons, utility functions, builtin types. What it lacks, and where to get it:

| Missing | Rule |
|---|---|
| Whether a returned object can be null | 701 of 739 methods that return objects have no mark. Treat every unmarked one as nullable |
| Deprecated, experimental | `--doctool` XML of the same engine |
| Property hints | not needed to call; §15 defines the hints of exported properties |
| Thread safety | unknown: everything runs on the main thread |
| What the binding really offers | §8.4 and §8.5 |

### 8.3 Exact numbers

**Since.** `Json::Number` keeps the text of the number.

`crates/builder/src/json.rs` holds numbers as `Json::Number(f64)` (*verified*, line 11). Integers beyond `2^53` and 64-bit flags lose digits. Change the variant to keep the number's text and convert when a typed value is asked for, so the one reader serves Cargo messages and the dump. Test `-9223372036854775808`, `9223372036854775807`, `9007199254740993` and a flag in bit 63. Measure reading the 12 MB dump; it runs off the interface thread and can be cancelled.

Default values come as text such as `Vector2(0, 0)` or `&"Master"`. Parse the closed set of forms that occur, into `Literal`. Never evaluate them. A default that is not understood does not disable the method: the pin is shown as "engine default" and the argument is omitted (§9.4).

### 8.4 The binding

Add `"experimental-godot-api"` to `features` in **two** places, which must stay equal: `[workspace.dependencies]` of `Cargo.toml` and `crates/compiler/src/emit/templates/Cargo.toml.tmpl`. *Verified*: it compiles with the approved lock unchanged, offline, with warnings denied.

Not every dumped method exists in Rust. Keep the exclusions as data in `crates/builder/src/catalog/binding.rs`, transcribed from the special cases of the pinned `godot-codegen` 0.5.6 with the reason of each:

- removed or private: `Object.get_instance_id`, `Node.get_node` (use `get_node_or_null`), `Thread`, `Mutex`, `Semaphore`, the 62 methods with raw pointers;
- deprecated in Rust, and therefore an error in the generated crate because it denies warnings: `Node::duplicate`, `Resource::duplicate` and their variants. Lower them to `Gd::duplicate_node` and `Gd::duplicate_resource`, *verified*;
- only with `experimental-threads`: `ResourceLoader.load_threaded_*`.

An excluded member stays searchable, disabled, with its reason.

The engine's scripting classes (`Script`, `GDScript`, `Expression` and the others) are excluded by the Rust-only ruling (canon 1.1). A document that takes one still opens and is refused with `FC0034`.

### 8.5 Conformance build

The statement "the catalog is exact" needs one proof: generate a crate that mentions every available member once with the spelling the emitter would use, and `cargo check` it against the pinned binding. It is a native test of `crates/builder/tests`, run when the engine, the binding or the spelling rules change and at the end of blocks 1 and 6; it is not part of each edit's tests. A member that fails is an error in the exclusions or the spelling, not something to skip.

### 8.6 Descriptor

| Field | Content |
|---|---|
| Identity | provider (engine, extension), owner, member sort, canonical name; signature revision apart |
| Signature | receiver, ordered ports with type, nullability, default, width, enumeration or flag domain |
| Behavior | reads state, has effects, can run other code, may wait; evaluation per arrival. `is_const` in Godot means "does not modify the object", not "pure": such a method is a state read and is never cached between arrivals |
| Availability | engine version, editor-only, physics step only, reason if unavailable, replacement if deprecated |
| Authoring | category, title, search words, help, example, license |
| Proof | the contract case that exercises its lowering |

A method whose effects are unknown has effects. A member is not offered as available until it has analysis, lowering, emission and an executed case of its family.

### 8.7 Extensions

Extensions are read from the project's `.gdextension` files and the classes the engine registers for them, by the engine, in a scratch project, in an action the user authorizes for that project, because loading an extension executes code. A refusal keeps the known signatures and marks them unrefreshed. Scripts are not read: Rust is the only authoring language (canon 1.1), and a project that holds scripts, enabled editor plugins or binary `.scn`/`.res` files, which cannot be verified, is refused before the engine starts on it. The project's classes are asked of Godot only on an explicit refresh and kept; builds use what was kept.

A member without static types and an engine vararg such as `Node.rpc` or `Object.call` are called through a **checked dynamic call** (`Gd::try_call`, *verified*): arguments converted from known types, result converted to the declared type, distinct faults for a missing method, a wrong result type and a freed object. The author declares the signature where the member has none. The descriptor states that the call is dynamic and the node shows it.

### 8.8 Search

One index per published snapshot, built off the interface thread, with normalized titles, canonical names and search words. Rank by fit with the dragged pin, receiver and context, then by text. First result within 100 ms at the 95th percentile with the complete catalog. Do not iterate the catalog per key press as `wires.rs:172` and `view/panels.rs:112` do today over `Kind::ALL` and `Kind::GENERAL`.

**Proof.** Two extractions give identical snapshots; a truncated or altered dump is refused and the previous snapshot stays; inherited and indexed properties; an extension class whose signature changes; one real extension updated with an incompatible change; search times with raw samples.

`cargo xtask visual` runs without the engine. Give it a small fixture of descriptors written as Rust values in the tests, not a second JSON.

---

## 9. Values and the native boundary

### 9.1 Types to add

Add one variant, `DataType::Builtin(Builtin)`, with `Builtin` a closed `Copy` enumeration: `StringName`, `NodePath`, `Rid`, `Vector2`, `Vector2i`, `Vector3`, `Vector3i`, `Vector4`, `Vector4i`, `Rect2`, `Rect2i`, `Transform2D`, `Transform3D`, `Basis`, `Quaternion`, `Aabb`, `Plane`, `Projection`, `Color`, `Callable` and the packed arrays. One variant keeps the many `match` statements small. Engine enumerations and flags use `DataType::Enum` over a native record.

**Since.** `Builtin` holds these except the packed arrays (`graph/builtin.rs`).

For each type, in the same change: default, validation, literal and editor, document word, equality, copy rule, pin color, IR, emitted spelling, crossing in both directions, engine check, round trip. A type with a missing column is not offered.

| Place | Change |
|---|---|
| `graph/value.rs` | variant, `Element`, `Key`, `label`, `nominals`, `renamed` |
| `graph/literal.rs` | `Literal::Builtin` with finite `f64` or `i64` components inside `MAX_VALUES`; keys in canonical order |
| `document/{names,values}.rs` | words and bodies |
| `compiler/src/ir.rs` | `Ty::Builtin`, `is_plain`, constants |
| `emit/ty.rs`, `emit/facade.rs` | Rust spelling. `engine_ty` ends in `_ => "GString"` (*verified*): replace the fallback with an exhaustive match, so a type without a mapping is a compile error of Frameworks and a refusal for the user, never text. Correct the header comment, which says references do not cross while `crossing` admits `Object` |
| `emit/contract.rs`, `builder/src/probe/load.rs` | `BoundaryType` and the engine's type numbers |

`Key` gains `StringName`, native enumerations and the integer vectors. Floats, float vectors, objects and collections are not keys.

### 9.2 Rules

- Components of vectors, colors and transforms are `f32` in the engine: building one goes through `narrow`, so a component is always finite. A native result with a non-finite component faults at the node.
- Integers narrower than 64 bits: check the range, fault `OutOfRange`. Unsigned 64-bit values that do not fit in `i64` fault.
- An engine enumeration value without a case faults `InvalidEnum`; flags keep known bits and fault on unknown ones.
- Text compares by Unicode scalar values.
- Only objects may be null. *Verified*: the binding cannot even return an optional vector from a registered function. A result that may be absent has two outputs, the value and `found`, as `Collection(Get)` already has.
- No implicit conversions between value types. The editor offers to insert the explicit node.

### 9.3 Collections

Value semantics (ADR 8) also at the boundary: a typed `Array` or `Dictionary` is copied in and out. A native method that fills an array it receives gets a working copy and the node returns the changed value as an output. Sets have no native form: they cross as an array in order and a duplicate on entry is refused. Nested collections cross only where the engine's typed form can state them; otherwise the function stays internal and the editor says so.

### 9.4 Calling the engine

- Emit a typed call of the binding. Arguments left at the engine default are omitted through the `_ex()` builder, so the engine's own default applies and changes with the engine.
- A property is read and written through its getter and setter, with the constant index when it has one. A read is a state read, evaluated per arrival.
- No borrow of an instance is held across a call. After the call the owner is checked, as after an emission (ADR 6).
- Destroying is always deferred: the catalog's `free` is not exposed; `Queue free` is.
- A null or freed receiver, or one of another class, faults at the node before the call.

### 9.5 Calls every frame

`Input.is_action_pressed("jump")` converts text to a `StringName` on every call if emitted naively. Rules:

- constant `StringName`, `NodePath` and `GString` arguments are converted once and kept with the instance, built in its initializer;
- physics queries use the variants that fill a reusable result: `intersect_ray_into`, with the query and result objects held by the instance, *verified* in the binding, instead of `intersect_ray`, which builds a `Dictionary` per call;
- a node whose native signature allocates by nature (returns an array or dictionary, dynamic call, signal emission) says so in its help. Do not claim zero allocation for it;
- a lowering test counts allocations of the character, projectile and health scenarios per tick against handwritten Rust.

---

## 10. References and ownership

**Now.** Every reference is `support::Ref(Option<InstanceId>)`, `Copy`, resolved as a `Node`. It does not keep a `Resource` alive. ADR 6 promises that it does.

**Since.** Generated code has `Ref`, by identity and `Copy`, and `Held`, which holds a count of a `RefCounted` (`emit/templates/refs.rs.tmpl`).

**Change.**

1. Two representations chosen by type: **identity** for `Object` and `Node` classes (today's `Ref`), **counted** for `RefCounted` and `Resource` classes: `Held<T>(Option<Gd<T>>)`, cloned on copy, not `Copy`. `Native.holding` and the engine base of a visual class decide.
2. `crates/compiler/src/ir.rs`: `Ty::Object` carries the holding; `is_plain()` is false for counted. Every use of `is_plain` is revisited: captures in `lower/split.rs`, moves in `live.rs`, `emit/stores.rs`.
3. `support.rs.tmpl`: `resolve` is bounded by `Inherits<Node>` and looks the instance up as `Node`. Look it up as `Object` and cast, so it serves any class. Keep the distinct faults `Null`, `Freed`, `WrongClass`.
4. `facade.rs::engine_ty` and `incoming`/`outgoing`: `Option<Gd<T>>` of the declared class, not always `Node`. A wrong class is refused at the boundary.
5. Continuations own a count of what they captured.
6. Weak references: `DataType::Weak(SymbolId)`, stored as identity, read with `Resolve weak`, which gives the object and whether it was found. The analysis warns about a cycle of counted references it can see between members and offers the change.
7. Lazy references: a member of type "path to a resource of class X" stores UID and path and is read with the explicit `Load` node. There is no hidden load on access.

Extend ADR 6 and replace the implementation note that calls every reference an instance id.

**Proof.** ADR 6 acceptance test 3 for a resource held only by a compiled member, by a continuation and inside a collection; release after the owner is freed; a weak reference after the last holder is gone; instance counts stable after a repeated scene.

---

## 11. The project as one unit of compilation

**Now.** `Input::capture(main, open)` follows the imports of one document, at most 16 documents. The editor supplies only **open** documents (`studio/build/request.rs`, `worker.rs::compiled`). `Functions` exposes the free functions of the main document. Building document B replaces the library of document A, so scenes that use A's classes break.

**Since.** `Input::project` compiles every document of the project except those marked excluded, up to 256; tool documents (§18.2) are left out of the game library.

**Change.**

1. **Membership.** All `.fwdoc` files under the project directory chosen in Settings, except in directories with `.gdignore`, hidden directories and `frameworks_generated`. Paths are confined to the project after resolving links and junctions, and compared without case, as Windows does. Two files with the same document identity stop the build and name both. A document can be marked `excluded`, which is stored in it; a document that an included one imports cannot be excluded. A document outside any project compiles alone with its imports, as today, into the sandbox.
2. **Versions.** The open session wins over the file. A closed document is read and validated off the interface thread, with its content digest. `Source`/`Held` in `request.rs` gains an entry for a file (path, digest) next to the one for a session, and `unchanged`/`matches` check both before publication, so an external edit during the build rejects the result.
3. **Compiler.** Add `Input::project(documents, open)`; `capture` stays for the single case and both end in the same admission. Replace the notion of a main document where it is used: `facade.rs:28`, `emit/mod.rs:191` and the identity, which must sort all documents. Raise `MAX_DOCUMENTS` to 256. The budgets of `limits.rs` per function stay; totals (`blocks`, `locals`, `statements`, `visits`) become per document, with a bound for the whole project set from a measured project of 50 documents.
4. **Free functions.** They are exposed by one class per document. The document stores its name in `library`; documents without it use `Functions`, so existing callers keep working (a document of editor tools uses `ToolFunctions`, since its library is loaded beside the game's); new documents get a name from the file. Two documents with the same class name, of a library or of a class, stop the build with both places. `fault_kind` and `fault_site` stay on every library class.
5. **Imports between documents.** Today only classes can be imported. Admit functions of a library, macros, structures, enumerations, constants, interfaces and signals' types. `Import` gains its sort; structures and enumerations are taken with their fields and cases as classes are taken with their members. Then the members withheld today because their types are private to their document can be taken by importing the type too, as one plan.
6. **Cycles.** Two classes may refer to each other across documents. Cycles of inheritance, of structures by value and of macro expansion are refused with the whole chain. So is a cycle of constants or defaults that need each other to be computed; a reference between classes is not such a cycle.
7. **Failure.** One invalid document stops the build of the project and names it, the graph and the node. Nothing is published, and the previous library stays active and labelled as old.
8. **Removing.** When a class or document disappears, find its uses in scenes and resources first (§15.4; a project with scripts is not admitted) and stop for a decision if there are any.

Keep one crate and one generation per project. Do not add a cache: Cargo's incremental build and the existing store are the cache. Measure warm builds with 1, 10 and 50 documents against the 5 s and 15 s targets; split files per document in the emitter only if those measures ask for it.

**Proof.** Three documents, one open; change a closed one on disk during a build; duplicate identity; excluded document; a class of document A used in a scene survives building from document B.

---

## 12. Classes, inheritance, interfaces and lifecycle

### 12.1 Native base

**Now.** `emit/classes.rs` writes `base=Node`, `Base<Node>` and `impl INode` for every class, and `semantic::Class.base` can only name a visual class.

**Since.** A class is emitted under the engine base of its lineage (`emit/classes.rs`).

**Change.** `Class.base` may name a `Native` of sort `Class` or a visual class. No base means `Node`, which keeps old documents. The engine base of a class is the first native in its lineage and decides: the `base=`, the `I…` trait, the available callbacks, the holding (§10), and whether the class can wait. Only classes that inherit `Node` have a processing step, so `Delay` and waits are refused elsewhere with that reason. Classes that cannot be instantiated or inherited are not offered as base.

`Export::Class` carries the base and `probe/load.rs` already compares it with `ClassDB.get_parent_class`: stop writing `Node` there.

### 12.2 Inheritance between visual classes

Each concrete class is generated whole: its own members and those of every ancestor, under the engine base of the lineage.

- **Lowering.** In `lower/mod.rs`, lower each inherited method, handler and lifecycle body once per concrete class. `Qual` of a method gains the concrete class. Sites keep the origin in the base document; one node may have several positions, as macros already produce, and a breakpoint sets them all.
- **Members.** Base defaults first, then derived ones. A derived class may change the default of an inherited exported property; that is stored in the derived class.
- **Dispatch.** `Call` on a reference of type Base reaches the override of the instance's class. The project is closed (§11), so emit a function that tries the known descendants, most derived first, and faults `WrongClass` if none matches. No strings and no table at run time.
- **`Call parent`** names the replaced implementation statically.
- **Tests of type.** `Is a` and `Cast` to a visual class accept its descendants with the same closed set.
- **Abstract.** A class may be marked abstract: it is not registered and cannot be created.
- Remove refusal `FC0010` and its two places, `lower/classes.rs:17` and `lower/mod.rs:89`.

**What Godot sees, to be told to the user where they choose a base:** `Derived is Base` is false in GDScript; `ClassDB` shows both under the engine base; an exported reference of type Base cannot name Base in the Inspector, because it would reject instances of Derived. Register such a property with the engine base and the names of the admitted classes as hint — *to prove* that the Inspector accepts several names — and check the class when the value enters.

### 12.3 Lifecycle and events

**Now.** The generated class owns `ready` (connects handlers) and `process` (advances waits). An author's `_ready` or `_process` would collide.

**Since.** `emit/lifecycle.rs` writes `ready`, `process` and `physics_process` for the class, with the internal work in them.

**Change.** A virtual of the engine base is a native member marked `overridable`. Implementing it is a `Function` whose `overrides` names that member. The emitter writes **one** method per virtual that does the internal work and then calls the author's function:

| Virtual | Internal work first |
|---|---|
| `_ready` | connect handlers, enable the processing the class needs |
| `_process` | advance waits and timelines of the idle step |
| `_physics_process` | advance timelines set to the physics step |
| others | none |

Use the form that receives the object and holds no borrow, `#[func(gd_self)]` inside the `I…` implementation: *verified* for `ready` and `physics_process` on a `CharacterBody2D`, running in the engine. Check the fault, depth and stack at the boundary as `facade::method` does. A derived class that overrides `_ready` without `Call parent` replaces the author's base code and never the internal work; the editor offers the parent call.

Classes that run inside the editor (`tool`) are not generated by default (§18.2).

### 12.4 Interfaces

In the code, "interface" today means the taken members of an import. A **language interface** is a new declaration: `Interface { id, name, functions }`, only signatures, importable. `Class.implements` lists them; the analysis demands every function with the same signature and offers to create the missing ones. A value of interface type is a reference; a call dispatches over the classes of the project that implement it, as in 12.2, and faults `WrongClass` otherwise. `Implements` tests without faulting. Objects written by hand take part through a checked dynamic call only where the author says so.

### 12.5 Names and access

- With real bases, check every exposed name against the methods, properties and signals of the engine base and its ancestors. The ADR notes that this is not done (it now records the refusal at the declaration). A collision is `FC0015` at the declaration. Class names are checked against the engine, other extensions and the rest of the project.
- Private and protected are rules of the visual compiler, not protection against code that reaches a registered class by name. Say so in the help.
- **Scopes:** local, parameter, instance, class constant, document constant. Add `constant` declarations, of any value type, evaluated when compiling. Variables of a document without class stay refused (`FC0011`, `FC0012`), because there is no instance to own them: the message offers "Move to a class", and new documents do not offer to create them. State shared by the game belongs to a class registered as autoload.
- Shadowing is reported and the outer name is reachable by qualifying it.

### 12.6 Interoperation

| Direction | How |
|---|---|
| Handwritten Rust to visual | registered classes, methods, properties, signals; library classes |
| Visual to other extensions | §8.7 |
| Handwritten Rust in the same game | its own extension, seen through the engine; and the typed `Result` API of the generated crate for a Rust consumer, as `examples/action_sample` does. Manual files are never written |

Scripts are not an interoperation route (canon 1.1): nothing in another language is generated, read or admitted.

**Proof.** Base and derived with overridden and inherited members in one and in two documents; call through Base; `Call parent`; default changed in the derived class; two implementers of an interface, a wrong object, a missing function; author's `_process` together with `Delay` in one instance; a class whose base is `Resource`, saved and loaded as `.tres`; collision with a name of the base; a handwritten Rust caller in each direction.

---

## 13. Flow, state and functions

### 13.1 What follows when a path ends

**Now.** `lower/function.rs` keys blocks by `At { frame, node, entry }`, and `follow` goes to `end_block` when an output is not connected. There is no notion of returning to a node, so `Sequence` and loops cannot be lowered.

**Since.** `At` carries what is pending when the path ends, and sequences and loops are lowered.

**Change.** Add to `At` the pending return, an interned identifier of "what to do when this path ends": the next output of a `Sequence`, the header of a loop, or the end of the function. `follow` without connection goes there. `Return` ignores it. A node reached from two branches of a `Sequence` yields two blocks; the budget bounds it, and macros already work this way.

A wire that leaves a branch or loop body and re-enters the same `Sequence` or loop from outside, while it is pending, would need an unbounded stack of returns. The analysis refuses it, with the wire, and suggests a loop. Cycles made of wires outside such nodes keep working.

**Waits inside.** Continuations are cut from the flow graph (`lower/split.rs`), so a wait in a branch carries the pending return in its captured state: the next output of `Sequence`, or the next turn of the loop, runs when the wait ends. This is what `await` does in GDScript and in handwritten code. Blueprint differs: there, what follows runs at once. Write it in the ADR, the help of `Sequence`, the loops and `Delay`, and the parity table. To start work without waiting, the author emits an event.

### 13.2 Nodes to add

The rules of ADR 4 hold for every new node: inputs in the order of their pins, a pure producer at most once per arrival, only what is needed is evaluated, and an operation on constants that always faults is an error when nothing can skip it and a warning otherwise.

Core nodes are `Kind` variants with words in `document/names.rs`. Outputs that the author can add are counted in the variant, `Sequence(u8)` from 2 to 32, with ports identified by position.

| Node | Semantics |
|---|---|
| `Sequence` | outputs in order; one that returns or faults ends the rest |
| `Switch` on integer, text, name | compared values as ports, plus a default that must be connected or acknowledged. The enumeration `Switch` exists and stays exhaustive |
| `Select` of any type | today only primitives; evaluates only the chosen input |
| `For` | first inclusive, last exclusive, step not zero (a zero step faults). Bounds evaluated once. Checked arithmetic. Pins `Body`, `Index`, `Completed`, inputs `Break`, `Continue` |
| `While` | condition evaluated before each turn |
| `For each` over list, set, map | iterates the value as it was on entry, in order; changing the variable does not change the traversal |
| `Assert`, `Fail` | a fault with the author's message |
| `Is valid`, `Cast`, `Is a` | §12.2; `Cast` has a failure path |

`Break` and `Continue` are input pins of their loop, so there is no "nearest loop" to guess. A path that ends inside the body also continues. Entering `Break` from outside the body is refused. Loops have no hidden yield and no hidden iteration limit.

### 13.3 Nodes with state

Record these in the ADR before implementing them. State lives in the instance, one per node, per expansion of the macro that contains it and per concrete class, in generated fields next to the waits. In a function without instance they are refused. The state changes **before** what follows runs, so a nested entry sees it.

| Node | Start and step | Reset or end |
|---|---|---|
| `Gate` | open or closed as authored; `Open`, `Close`, `Toggle`; passes only when open | `Reset` returns to the authored state |
| `Do once` | passes the first time; may start closed | `Reset` arms it |
| `Do N` | counts from zero, passes while the count is below N, gives the count; N of zero or less never passes | `Reset` |
| `Flip flop` | A first, then alternates; tells which | `Reset` selects A |
| `Multi gate` | next output in order, or random without repetition with an explicit seed; optional loop and start | stops when exhausted unless looping; `Reset` |
| `Debounce`, `Retriggerable delay` | a new arrival restarts the time. Separate nodes: `Delay` keeps one continuation per arrival (ADR 7) | `Cancel waits` |

### 13.4 Functions, macros, operators

- **Math.** Min, max, clamp, absolute, sign, power, root, logarithm, trigonometry, interpolation, remap, wrap, snap; vector, quaternion, transform and color operations. Scalar ones are one IR operation with a table and a finite check. Vector ones use the binding's own types. Random numbers come from an explicit `RandomNumberGenerator` with a seed, and noise from `FastNoiseLite`: both are observable inputs, never cached.
- **Text.** Join, split, find, replace, slice by characters, case, pad, parse with `found`, convert to text, templates with named ports.
- **Collections.** Find, reverse, slice, sort, shuffle with generator, keys, values, clear, concatenate, first, last; map, filter, reduce, any, all and sort by key taking a **pure** function of the project as parameter. Sorting is stable, and an inconsistent comparison cannot fail to terminate or lose elements. They compile to loops; a fault inside leaves no partial result.
- **Callable.** A typed reference to a function or method with its signature, for `connect` and the operations above.
- **Overloads.** A name identifies one function in its scope (ADR): keep it. Engine calls with optional arguments are one node with optional pins, not candidates to resolve.
- **Type parameters.** A polymorphic core node takes its type from its first connection and is stored with it, as `Collection(operation, type)` already is. No wildcard reaches the IR. Conflicts name the pins.
- **Static functions.** `semantic::Function` has an owner and no way to say that it needs no instance. Add `receiver: Instance | Static`. A static function of a class has no self, cannot use instance members, state or waits, is called without target and is registered as a static method. Functions of a document remain the libraries.
- **Macros.** Already expand hygienically. Add libraries (§11, point 5), latent nodes inside, and state per use (13.3). Function and collapsed graph already exist: extend their conversions to the new nodes.
- **Async functions.** A function that contains a wait can only be called from a path that may wait. Show it in the title and refuse it elsewhere, as the analysis does today for handlers. Extending waits from handlers to functions called by handlers keeps the same storage: the continuation belongs to the instance. Waiting with results across calls is *to prove* in block 3; if the storage of ADR 7 cannot hold it without allocation, it stays refused and the row says why.

**Proof.** Each flow node at zero, one and many turns; nested loops with break and continue; a wait in each position; two instances and two expansions of a macro with state; re-entry; fault in the body; every program compared with handwritten checked Rust in both profiles, never with the lowering itself.

---

## 14. Signals, waits and timelines

### 14.1 Signals

ADR 5 stays: emission is synchronous, listeners in connection order.

- Parameters: every type that crosses (§9), counted references included. Remove `FC0013` in `lower/classes.rs` and `lower/object.rs`; collections are copies.
- `Connect`, `Disconnect` and `Is connected` between a signal of any object, native or visual, and a handler or method with a compatible signature, checked by the compiler; on dynamic objects, checked when connecting. Connecting twice is reported, not repeated. Options: deferred, once.
- Connections end with the receiver (the engine does it) and with explicit `Disconnect`. A handler whose owner is gone does nothing.
- Names must still be snake case ASCII: gdext registers a signal by its Rust name.

### 14.2 Waits

**Now.** `Await` accepts only signals of the same class and without payload. `waits.rs.tmpl` has `Pending::{Time, Signal, Due}`.

**Since.** `Await` takes a source object and a limit of time, gives what the signal carries and leaves by `Completed`, `Timed out` or `Source lost`. State trees have tasks of their own, apart from these waits ([States_Core_Design_ADR.md](States_Core_Design_ADR.md)).

**Change.** `Await` takes an optional target object, gives the payload as outputs and can have a time limit:

- register the connection before anything can emit; the payload is stored in the slot when the signal arrives;
- outcomes are separate paths: completed, timed out, source freed. Exactly one runs, once. Cancelling runs none. A source that is freed is found by a check in the owner's processing step, because the engine does not announce it;
- the connection is dropped on every outcome, when the owner is freed and by `Cancel waits`;
- the creation order of a continuation is its identity, so a late notification cannot resume a reused slot;
- capacity stays at 16 per wait and instance; the seventeenth faults and leaves the others alone.

The same mechanism serves animation finished, tween finished, timer timeout, HTTP and navigation, which are signals. There is no general task system.

### 14.3 Time

`Delay` measures the owner's processing step (ADR 7): it stops with pause and disabled processing. Replacing it with `SceneTreeTimer` was measured and rejected, because the timer fires while its owner cannot process. `Timer` nodes and `create_timer` are catalog members with their own clock; never lower `Delay` to them.

### 14.4 Timelines

A new declaration, `Timeline`, of a class: length, loop, clock (idle or physics) and tracks of float, vector, color and event. Keys have identity, time, value and interpolation: constant, linear or cubic with tangents. Two value keys cannot share a time; events at the same time run in stored order.

**Compiled form.** State in the instance, advanced in the merged lifecycle (§12.3), with keys as constant data. It does not add an `AnimationPlayer` to the user's scene. `AnimationPlayer`, `AnimationTree` and `Tween` are catalog members with curated nodes (§17), not the implementation of this one.

**Playing.** `Play`, `Play from start`, `Reverse`, `Stop`, `Set time`, `Set rate`; outputs `Update`, one per event track, `Finished`. Going forward from `old` to `new` fires the events in `(old, new]`; backward, those in `[new, old)`. The first step after playing from the start also fires the events at the start. A step longer than the loop crosses each turn in order. `Set time` updates values and fires nothing. `Finished` fires once and never when looping or stopped. A loop of length zero is refused. A timeline of length zero without loop sets its values, fires its events and finishes in one step.

**Editor.** A panel with tracks, keys, tangents, scrubbing and preview of values only. It is not in the approved mockup: propose its layout from the existing docks, colors and controls and get the owner's approval **before** building it. The rest of block 5 does not wait for that answer.

**Proof.** Two waits of the same instance ending in the same step; signal that arrives while arming; timeout against completion; free the owner and free the source; remove from the tree and return; timeline with large steps, reversal, seeking and looping compared with a table of expected crossings.

---

## 15. Exported properties and their evolution

### 15.1 Declaration

**Now.** `semantic::Variable` has default, access, scope and visibility. `emit::contract::Export` knows classes, methods and signals. The load check compares only those.

**Since.** A variable can be exported; `emit::contract::Export` has `Property`, and the load check compares it.

**Change.** Add `export: Option<Exported>` to `Variable`, for variables of a class:

```rust
pub struct Exported {
    pub name: Box<str>,       // what Godot sees and scenes store
    pub hint: Hint,           // None, Range{min,max,step,suffix,open}, Multiline, File, Dir, Layers, Easing …
    pub group: Option<Box<str>>,
    pub subgroup: Option<Box<str>>,
    pub help: Box<str>,
    pub accessors: Accessors, // plain, or functions of the class
}
```

Types: boolean, integer, float, text, name, path, vectors, color, enumerations, flags, nodes, scenes, resources, and lists and maps of them. The analysis refuses a range with a non-positive step, reversed or non-finite limits, a hint that does not fit the type, duplicate names and names of the engine base.

### 15.2 Emission

`#[export(...)]`, `#[export_group]` and `#[export_subgroup]` of the binding, *verified* in the engine: range with suffix, enumeration, file filter, scene, typed list, node reference and group appear in the property list with the expected type, hint and usage. There is no attribute for categories: use groups and say so. Properties keep the order of declaration.

Setting a property from Godot goes through the same checks as a call: a float must be finite, an enumeration must have a case, an object must be of the class. A refused value leaves the old one and reports the property.

Add `Export::Property { class, name, type, hint, hint_text, usage, default }` to `emit/contract.rs`, a row `P` to `expected.tsv` in `crates/builder/src/probe.rs`, and its comparison in the `contract` operation of the development library with `ClassDB.class_get_property_list` and `class_get_property_default_value`. Emitted text is not evidence.

### 15.3 Defaults and instances

- The default belongs to the document; changing it is a semantic change and builds. The value of an instance belongs to the scene; it never builds.
- Godot stores an instance value only when it differs from the default, *verified*: an instance at the default saves nothing. So if the default was 10, one instance kept it and another chose 14, changing the default to 20 gives 20 and 14. An instance that "chose" 10 cannot be told from one that never chose. Show this where the default is edited, with the number of scenes that use the class.
- Mutable defaults (lists, resources) are per instance.

### 15.4 Rename, retype, remove

This applies to properties and also to classes and whole documents: a scene names the class of each node, so renaming or removing a class, or moving the only document that declares it out of the project, breaks every scene that uses it. Signals and methods named in the connections of a scene count as uses.

Compare the published contract with the new one by symbol identity before replacing the library.

1. Find users: text scenes and resources (`.tscn`, `.tres`) by reading them as data, including inherited scenes and `project.godot` autoloads. Binary files (`.scn`, `.res`) are listed as not inspected.
2. Show file, node, stored value, proposed value and what cannot be read. For a rename, propose the new name; for a retype, the value through the language's explicit conversion if it exists; for a removal, the loss.
3. The user chooses: migrate, or keep the old library and stop. Without a decision nothing is published.
4. Migrate only text files, only the affected property lines, with the rest byte-identical. Record preimages and digests; check again before writing that nobody changed them; back up.
5. Files and library are not one atomic transaction, and this must not be claimed. Order: write the migrated files with their journal (`crates/editor/src/storage/journal.rs`), publish the library, close the journal. After an interruption, the next start completes or reverts before Run or Export. If Godot has the project open, ask to save and close those scenes first.
6. If any step cannot be done safely, stop and list the files for the user to fix in Godot, then check again.

**Proof.** Cases `property_change` and `rename_class` of canon 20.5 with saved scenes, inherited scenes and an interrupted migration; the 10, 14 and 20 experiment with a generated class in a new process; undo in Godot's Inspector; duplicate and instantiate.

---

## 16. Scenes, construction and data authoring

### 16.1 Scenes

Godot's scene editor and Inspector are the tools for layout, hierarchy and instance values: open them from Frameworks and refresh on return. Frameworks adds what they cannot give: create a class from a scene root, see which scenes use a class, drag a node of a scene into a graph as a typed reference, choose scenes and resources by UID and path with their type checked. A stored reference keeps both: resolve the UID first, use the path only if the UID is unknown, and report it when they point to different files instead of choosing.

Read scenes as data. Frameworks reads them itself, and asks a headless Godot only for what needs the engine. There is no channel to a running Godot editor.

Runtime nodes: instantiate, add, remove, move in the tree, find by path, unique name and group, change scene, `Queue free`. `Spawn` creates the scene, checks its root class, sets properties, adds it to the parent and returns it; if the class is wrong, the created object is freed and the failure path runs. Adding to the tree during physics callbacks follows the engine's rule of deferring, offered as an option of the node.

### 16.2 Construction

A class may have one `Construction` function. It runs in the game before `_ready` logic and, in the editor, only when the author asks for a preview. The compiler checks everything it can reach: it may read its properties, create and change nodes it owns and duplicate resources; it may not use files, network, waits, time, other scenes or dynamic calls. Running it again first removes what it created. The preview runs in a separate scratch scene with copies; the user's scene and shared resources are not touched. If isolation cannot be shown for a node, that node is not admitted in construction.

### 16.3 Loading and unloading

`reloadable = false` stays. The engine keeps the library until restart: after a build, tell the user that the engine keeps the library until the game starts again. Two generations of a class are never registered at once. Do not promise hot reload.

### 16.4 Data

- A **data class** is a visual class whose base is `Resource`: its instances are `.tres` files edited in Godot, with the properties of §15.
- A **table** is a declaration: a structure, and rows with a unique name. It is edited in a grid built with the existing controls, read with `Get row`, which gives `found`, and compiled as constant data. Adding a field gives existing rows its default. Changing the type of a field or removing it shows each affected cell first.
- Import from CSV as a plan: types checked per cell, errors by row and column, duplicates refused, nothing applied until confirmed, one undo step. References to resources are stored by UID and path and checked.

**Proof.** Scenario F for scenes and construction, K for data; an inherited scene; a shared resource unchanged after ten previews; a missing scene; a spawn whose parent disappears in a callback.

---

## 17. Standard library and curated nodes

Two layers over the same descriptors, types and lowering: the catalog gives breadth, curated nodes give a good face to frequent operations. A curated node is a composition the compiler expands, with its origin kept. It is never a second implementation.

| Family | What must work | What proves it |
|---|---|---|
| Control | §13 | nested loops, state per instance, waits in branches |
| Math | §13.4 | results against handwritten Rust, non-finite results, fixed seed |
| Data and text | §9, §13.4, dates read as external input | Unicode, failed parse, unknown enumeration |
| Collections | §9.3, §13.4 | empty, limits, duplicates, change during iteration, copies, fault in a callback |
| Input | actions, strength, axis and vector; input events by virtual; keyboard, mouse, controller; focus | movement with real actions, an event consumed by the interface, an unknown action |
| Objects, scenes | §16.1 | missing path, wrong class, freed owner, scene change |
| Signals, events | §14 | several listeners, re-entry, disconnection, freed receiver |
| Physics | `CharacterBody2D/3D`, collisions, areas, rays and shapes with masks and exclusions, 2D and 3D, only in the physics step | movement and impact in 2D and 3D, miss, query outside the step refused, freed collider |
| Resources | load by type with UID and path, properties, explicit duplicate; threaded load per §2 | missing, wrong type, shared identity |
| Timers, debug | `Delay`, `Timer`, print, warning, error, assertion, draw lines, measured sections | pause, cancellation, node named in the message, no cost in release when disabled |
| Animation | `AnimationPlayer`, `AnimationTree` parameters and transitions, `Tween` with steps, curves, timelines | play, reverse, seek, stop, finished once, owner freed |
| Audio | players 1D, 2D, 3D, streams, pause, seek, buses, volume in decibels and linear | unknown bus, finished, freed while playing |
| UI | `Control` values, containers, focus, theme values, text, events | health bar, menu by keyboard and controller, resize, freed control |
| Persistence | §17.1 | scenario D |
| Navigation | agents, regions, obstacles, path queries and avoidance, 2D and 3D | reaches the target, unreachable target, map not ready, freed agent |
| Networking | §18.1 | scenario H |
| Editor operations | §18.2 | scenario H |

Curated nodes to deliver with their family, with words a game developer would type:

- **Move and slide** — `velocity` is a property and the call returns whether it collided. The node takes the velocity, sets it, calls and gives the velocity left, whether it touched and the collisions. The velocity is in units per second: do not multiply it by the step.
- **Input action, Input vector** — offer the actions of `project.godot`, read as data. An action that does not exist is a warning when compiling.
- **Get node** — path chosen from the scene, type checked, failure path.
- **Spawn scene, Queue free** — §16.1.
- **Raycast, Overlap** — hit, point, normal, collider; reusable query objects (§9.5).
- **Connect, Emit, Await** — §14.
- **Play animation, Tween property, Play sound, Navigate to** — wait for the end as an option.
- **Set UI value** — writes only when the value changed; bound to a signal, not to every frame.
- **Save, Load** — §17.1.

Sample nodes of the first editor (`Damage`, `Health`, `SetHealth`, `Death`, `Compare`, `Constant`, `Boolean`, `Function`, `Macro`) are still offered and the compiler refuses them with `FC0003` to `FC0006`. Remove them from the palette and the context menu (`view/panels.rs:112`, `wires.rs:172`), keep them readable so old documents open, and offer replacements where one exists: `Compare` to a relation, `Constant` and `Boolean` to a literal, as an undoable change. `Subtract`, `Add`, `Multiply`, `Branch`, `Print`, `Delay` and `Reroute` are real and stay. The workspace sample (`studio/workspace/sample.rs`) must not use the removed ones.

**Since.** The palette and the context menu offer only `Kind::OFFERED` of the first catalog, beside `Kind::GENERAL`; the others are read so that old documents open and are not compiled.

### 17.1 Saving and loading

`Save` and `Load` work on a structure of the project. The file carries a format number, the identity and version of the structure and a checksum, and the values as an engine `Variant` without objects, so loading can never create an object or run code. Only `user://`, checked after normalization. Writing: temporary file beside the target, flush, read back and verify, replace keeping the previous as backup. Reading: size limit, checksum, types and ranges checked before any variable changes. Outcomes are separate: loaded, missing, damaged, other version. A newer version is refused; for an older one, added fields take their default and the author may convert with a function. Do not claim protection against power loss.

Other file access goes through the catalog's `FileAccess` and `DirAccess` with the same rule of paths: the game reads `res://` and reads and writes `user://`. Writing in the project is an editor operation (§18.2). A path built while running is normalized and checked before use; one that leaves its root faults.

---

## 18. Networking and editor-only operations

### 18.1 Networking

On Godot's `MultiplayerAPI` with ENet, and WebSocket as provided by the engine. No transport, prediction or replication framework of our own.

- A function of a class whose base is a `Node` may be **remote**: who may call it (authority or anyone), whether it also runs locally, reliable, unreliable or ordered, channel. Emitted with `#[rpc(...)]`, *verified*: the engine reports the configured mode, transfer, locality and channel.
- `Call remote` sends to everyone or to one peer. Its result says whether it was sent, not whether it was applied.
- Arguments: values that cross, no objects. They are checked on arrival before the body runs. The sender comes from the engine, never from an argument. An optional check function of the class accepts or refuses; a refusal has no effects and is reported. A message for an object that no longer exists, or from a session already closed, is discarded and reported.
- Curated: host, join, leave, peer connected and disconnected, connection failed, is authority, set authority. `MultiplayerSpawner` and `MultiplayerSynchronizer` are configured in the scene and used through the catalog.

**Proof.** Two local processes of the exported game: connect, change a value from the authority, refuse one without it, refuse a malformed argument, change authority, disconnect, reconnect and converge.

### 18.2 Editor operations

They cannot be in the game library. Today there is one descriptor with game profiles.

**Since.** A document marked as a tool is compiled to a library of its own, and an export refuses a game that carries `frameworks_tools`.

- A document or class marked **editor** compiles to a second library with its own crate, `frameworks_tools`, with the binding's editor classes. Runtime code that reaches an editor-only member, directly or through functions, macros, interfaces or imports, is refused with the whole chain. The check belongs to `compiler/src/verify`.
- Install it in a directory of the project with `.gdignore`, so Godot neither scans nor exports it, and load it from the process the application starts for each operation. *Verified*: a library in such a directory is not listed by the engine on its own and loads when asked. An entry in the game descriptor instead would make every export warn about a missing library and the game try to load it.
- Operations: read the selection, validate, change properties, rename assets. Tools run from the application in a scratch copy of the project, show what they would change, and publish exactly that with recovery and one Undo (canon 5.15; nothing is loaded into an open Godot editor). A tool may load a resource: the files it names are copied to the scratch project with what they name, and what it sets on them is planned like any other change. Loading changes nothing by itself, though a resource with code of its own runs it in the scratch copy. Nothing runs when a document, scene or project opens: only when the user starts it. A selection that changed since it was read is refused.

**Proof.** Select, preview, apply, undo and redo from the application; a runtime graph that reaches an editor member through a macro is refused; the exported game contains neither the library nor its classes.

---

## 19. Editor

The approved mockup and the chapters 8 to 10 of the canon govern appearance and behavior. Everything new uses existing docks, controls, colors and messages. Anything without a place in the mockup (timeline panel, table grid, difference view) is proposed to the owner before it is built.

1. **Search and creation.** §8.8. Dragging a pin offers what fits its type, receiver and direction. Each entry shows owner, effects, whether it needs a target, whether it is deprecated and, if disabled, why. If a conversion is needed, say so and insert it with the node in one step.
2. **Transactions.** Every change is prepared against a revision, shown if it affects more than its place, validated again and applied once. Canceling or a stale plan changes nothing. `Cut` deletes only after the clipboard has the content.
3. **Declarations.** Panels for interfaces, constants, exported properties, tables, timelines and remote functions, in `view/panels/declared/` and `studio/declare/`.
4. **Search in the project.** Definitions and uses also in closed documents, reading them as data; rename across documents as one recoverable operation with the existing journal.
5. **Bookmarks.** They do not exist. Named marks on a node or place with a list to jump, personal and stored in the workspace, plus shared ones stored in the document (UX-N09).
6. **Differences.** `document/merge.rs` already computes `differences`. Show them without merging: against the saved version and against a file, semantic changes apart from moves.
7. **Accessibility.** Keyboard for everything, focus restored, names for assistive technology, 100 to 200 % scale.

### Menu entries without action

`studio/menu.rs` and `menu/submenus.rs` have about thirty entries whose action is `None`. Canon phase 6 does not allow a mandatory capability behind a placeholder:

| Deliver here | Entry |
|---|---|
| Block 1 | Sync Project Catalog, Validate Project |
| Block 2 | New Project…, Open Project…, Open Folder…, Import Godot Project…, Close Project… |
| Block 4 | Rust Native Debug…, Rust Native Release…, Godot Scene Picker…, Resource Picker…, Run Tool, Tool History… |
| Block 6 | Dependency Inspector… (uses of classes and resources), Clear Breakpoints, Documentation (help of the selected node), Environment Info… |

A Frameworks project is an engine project with a `<Name>.fwks` manifest beside `project.godot` (canon §12.6). The editor starts on the welcome hub.

- *New Project* asks for a name, a parent folder and Blank 2D or Blank 3D. It writes five files into an absent or empty folder, the manifest last, and never overwrites: `graphs/main.fwdoc` with the class `MainController`, `scenes/main.tscn`, `export_presets.cfg`, `project.godot` and the manifest.
- *Open Project* takes a manifest or a `project.godot`; *File > Open Folder* takes a folder. All end in one resolution: the declared document is opened; an engine project with documents and no manifest is offered *Upgrade*; a manifest whose startup document is missing or unfit is offered *Repair*; anything ambiguous is shown with its cause and nothing is chosen for the user.
- *Import Godot Project* shows a review of an engine project without documents. On confirmation it writes the manifest and, if chosen, a document with class skeletons and `FRAMEWORKS_MIGRATION.md`. It changes no existing file and writes no script.
- *Set as Startup Document* changes the document the manifest names. Saving documents never writes the manifest.
- *Close Project* returns to the hub. A project without main scene can be built; Run says what is missing.

Opening runs neither the engine nor the project; §20.4 and canon §13.2 govern what does.

The rest stays disabled and is listed as pending: it is either of a later delivery (Watches, Call Stack, Profiler, GAS_Core Browser) or not required by this one.

**Since.** Bookmarks exist (`studio/navigate/marks.rs`). The menu entries without action are *Project Settings…*, *Insert Reroute*, *Build Settings…*, *Profiler…*, *Report Issue…*, *Rust Source…* and *Graph Document…*.

---

## 20. Build, export, headless use and debugging

### 20.1 Building

Keep the stages and the gate of `studio/build`. Add:

- before Cargo, compare every `Native` record with the catalog of the engine that will be used; a member that is missing or has another revision stops with the node, before rustc reports an error nobody can read;
- the key of the generation includes the digests of all the documents of the project, the catalog revision and the binding features. A refresh of the catalog that changes nothing used does not build;
- the load check instantiates nothing of the user: it reads `ClassDB`;
- a newer request wins even if the text went back to the same content; an old answer never publishes.

| Change | Result |
|---|---|
| Pan, zoom, layout, comments, bookmarks, instance values | no Cargo |
| Logic, declaration, default, export data, used native signature | build |
| Engine, binding, toolchain, lock, profile | new key |
| Scene or asset without effect on code | no Cargo; scene references validated |

### 20.2 Export

**Now.** `menu/submenus.rs` has the entries without action. Exporting an unbuilt profile from Godot ends with code 0, a warning "No x86_64 library found" and a game without library.

**Change.** New `crates/builder/src/export.rs`, used by the menu and by the command line:

1. Read the project, the preset from `export_presets.cfg` and the templates (`lacking_templates` in `environment/check.rs`), of the same version as the engine. Never edit the preset.
2. Ask to save the project's unsaved documents: an export is made from what is on disk, so that the menu and the command line give the same game. Make sure the library installed **for that profile** is of those sources. If not, offer to build it. Canceling leaves everything as it was.
3. Run `--headless --export-debug` or `--export-release` into a staging directory beside the target, with time limit and cancellation.
4. Code 0 is not enough. Fail on a missing-library warning; check that the exported library is byte for byte the admitted one and that `frameworks_tools` is absent.
5. Replace the previous export only after that, after asking if it exists, without touching unrelated files. Give a receipt: profile, preset, generation, path, checks.

**Since.** `crates/builder/src/export.rs` exists. It refuses a project that is not admitted (§8.7) or that holds a development library, and a game that carries an editor or development library. A game written by hand, without documents, must hold the libraries its `.gdextension` files declare for the profile, byte for byte.

Godot can be started by hand to export without these checks: say so in the README. The existing tests in `crates/builder/tests/export.rs` cover both orders of installation; extend them.

### 20.3 Without interface

Canon row BP-24 asks for compilation and export without UI. `crates/editor/src/main.rs` always starts Iced. Before that, read the arguments:

**Since.** It reads them first; `compile` and `export` run from `crates/editor/src/headless.rs` without a window.

```text
editor compile --project DIR --godot EXE --profile debug|release
editor export  --project DIR --godot EXE --profile debug|release --preset NAME --output FILE
```

Put it in `crates/editor/src/headless.rs`, over the same functions as the buttons: no second path. It builds the project as §11. Errors name document, graph and node as text. Any refusal or failure ends with a code other than 0 and it never asks. Building runs code of the project's dependencies, so it needs the project's recorded trust or an explicit `--trust`. The flag holds for that invocation and is never written to preferences. Neither command creates or updates a project manifest.

The graphical application takes one argument, the manifest of a project:

```text
editor "D:\Games\Garden Demo\Garden Demo.fwks"
```

It opens the welcome hub on that project, resolving a relative path against the directory of the process. A file or a version that cannot be read is shown with its cause, and no other project is opened instead. The argument grants no execution authority (canon §12.6). Without arguments the application opens its welcome hub. Any other argument is a command of the two above, or an error.

### 20.4 Trust

**Now.** The editor asks for consent only to install tools (`studio/authoring.rs`). Nothing records trust in a project.

**Since.** Trust is recorded for each place a project is at (`studio/trust.rs`); a session without it is in Safe Mode.

Opening, reading, searching and validating execute nothing. Building, loading, importing, running and exporting do: ask once per project, record it with the project's identity, and ask again if it moves. Accepting the installation of tools is not accepting the execution of a project. Canon §12.6 and §13.2 settle how the desktop application asks: once, in the welcome hub, with Trust and Open or Open in Safe Mode, and in the Safe Mode bar with Trust Project.

### 20.5 Two defects of the builder

**Since.** Both are corrected in `builder/src/environment/config.rs`: Cargo's folder is made absolute, and a configuration that cannot be read is reported as such with its cause.

**Relative `CARGO_HOME`.** `environment/config.rs::cargo_home` returns `CARGO_HOME` as it is. If it is relative, the check reads the configuration relative to the editor's directory, and Cargo reads the one relative to the directory of the build: *verified* that Cargo applied the flags of the second. A configuration with forbidden flags would pass unnoticed. Resolve it once against the directory of the build, use that path in `configurations` and `toolchain.rs:56`, and pass it as an absolute path to every child in `Tools::cargo`. Test with two directories, each with its own `config.toml`.

**Unreadable configuration.** `changes_the_build` answers `"unreadable"` when the TOML does not parse, and `options` builds with it the message "… sets unreadable, which changes how a game library is built". The refusal is right and the reason is false. Return a separate case and say that the file cannot be read, with the line and cause that `toml_edit` gives.

`Tools::current` reuses the tools validated in the session while their bytes are the same. That is documented and intended, not a defect. Show in *Environment Info* which ones are used, and which inherited variables are ignored.

### 20.6 Debugging

**Since.** `Origin::Node` carries the input at fault, where one caused it.

- `Origin::Node` has no pin (*verified*). Add it where the operation knows it, so a fault caused by an input names the input. It enters the map and the identity.
- Breakpoints on function entry and on `Return` nodes without their own position, and filtering by instance where the method never reads it (AF-06): emit a position that can stop if it does not change the program or the cost in release; if not, keep the stated reason in the editor.
- A node with several positions, because of inheritance or macros, stops in all of them and shows which one.
- Verify that the values shown are right for `f64`, vectors, counted references and captured values.
- Stop before a write, inspect without evaluating again, continue, and check it was written once.
- Messages say what failed, where, what it prevents and what to do. Example: "Spawn scene expected a CharacterBody2D. The scene enemy.tscn has a Node2D root. Choose another scene or change the type."

---

## 21. Acceptance

### 21.1 Scenarios

In a clean project and with the real editor; afterwards, what applies, in the OpenRPG sandbox. A to D are built visually without handwritten code; scenes, actions and presets are set in Godot. Tests may build the same documents through the authoring API, but that does not replace the demonstration. Each has a negative case and a recovery.

| Scenario | What must be seen |
|---|---|
| A Character | moves with actions, diagonal no faster, collides and slides; exported speed with range, 200 by default and 320 in one instance, kept after reopening; two instances differ; no Cargo when editing the instance; a removed signature keeps the wires and stops the build, and recovers; then the same in 3D |
| B Projectile | spawned from an exported scene, hits once, applies damage by signal, frees itself; missing parent, wrong root, freed target in the callback |
| C Health | a bar that follows a signal, a menu by keyboard and controller, resize, freed control |
| D Save | save, change, load; missing, damaged, other version, forbidden path, interrupted write |
| E Language | flow, loops, recursion, state, collections, macros, functions, copies, against handwritten Rust in both profiles |
| F Classes and scenes | inheritance, interface, resource class, handwritten Rust in both directions, construction, changed default, rename with saved scenes |
| G Time | waits, races, cancellation, timeline, animation, audio, navigation |
| H Network and tools | two processes of the game; an editor action with undo; export without tools |
| I Maintenance | catalog changed, orphan nodes, merge, interrupted save, search in closed documents, bookmarks, differences |
| J Delivery | code only, visual only and mixed; both profiles from the menu and the command line; the game runs outside the checkout without editor or Rust; failed export leaves the previous one |
| K Data | table edited and imported, duplicate, added field, retyped field, references after reopening |

### 21.2 Parity table

One table in `docs/visual-editor-audit.md`, whose §7 today lists only initial families. Columns: reference version and source, capability and variants, equivalent, scenario and evidence, state, difference, interaction cost. States are the canon's: pending, blocked, implemented without evidence, verified, expressly accepted difference. Only *verified* counts.

**Since.** That §7 holds rows for BP-01 to BP-26 against the UE 5.9 documentation the owner approved.

The reference is UE 5.9. The granular inventory does not exist: build it for the general rows from the official documentation and, where available, a pinned build, writing which areas were not inspected. The owner approves that frozen reference before any claim of parity. Until then rows can be verified functionally, not declared equal.

| Row | Here | Left for later, or difference |
|---|---|---|
| BP-01 Classes | F | `is` between visual classes in Godot: *expressly accepted difference* (§2) |
| BP-02 Events | A, B, G | GAS events |
| BP-03 Scenes and levels | B, F | |
| BP-04 Construction | F | |
| BP-05 Variables, exports | A, F | |
| BP-06 Functions | E, F | one function per name |
| BP-07 Macros | E | |
| BP-08 Collapsed graphs | E | |
| BP-09 Interfaces | F | |
| BP-10 Dispatchers | B, C, G | |
| BP-11 Flow | E | waits inside `Sequence` and loops (§13.1) |
| BP-12 Math and data | A, E | |
| BP-13 Collections | E | |
| BP-14 References | B, F | threaded load: blocked (§2) |
| BP-15 Scene composition | F | in Godot's own editor |
| BP-16 Timelines, latent | G | GAS tasks |
| BP-17 Networking | H | GAS prediction |
| BP-18 Animation | G | specialized graphs |
| BP-19 UI | C | widget designer |
| BP-20 Editor tools | H | utility workspace |
| BP-21 Debugging | E, G, J | watches, stack, profiler |
| BP-22 Search, diff, bookmarks | I | |
| BP-23 Catalog, extensions | I, J | SDK |
| BP-24 Compile, deploy | J | distribution |
| BP-25 Data | D, K | |
| BP-26 Specialized graphs | shared contracts only | all of them |

### 21.3 Cases of canon 20.5

`stale_compile`, `publish_recover`, `rename_class`, `undo_context`, `callback_reenter`, `scope_resume`, `pause_before_write`, `deny_external`, `native_package` (visual only), `empty_suite`, `setup_missing` and `property_change` apply. Reuse the tests that exist and add the variants of this delivery: several documents, native bases, migrations.

### 21.4 Gates

During the work, the tests of the module being changed. At the end of each coherent batch:

```powershell
cargo fmt --all -- --check
cargo xtask visual
cargo lint
cargo build --locked -p editor
git diff --check
```

At the end of a block, once, on its final tree:

```powershell
cargo xtask export --godot $env:GDRUST_GODOT_BIN --templates target\templates
```

That command already runs limits, format, lint, all tests with all features, the native check and the exports: do not run the same suite again. `cargo xtask visual` skips what needs the engine and proves nothing about it. The engine on this machine is `C:\Program Files (x86)\Steam\steamapps\common\Godot Engine\godot.windows.opt.tools.64.exe`; `target\templates` has the three template files. Count and explain ignored tests. A missing prerequisite is a blocked check, not a pass. If a suite is slow, make it faster before repeating it.

Then redeploy to the sandbox and repeat there the scenarios the block touched (`CLAUDE.md` §17).

None of these open the editor. Exercise the interface, the Inspector and the exported games by hand and record what was done.

### 21.5 Performance

Targets of canon 20.3, with fixture, machine and samples fixed before measuring, and raw data kept.

| Measure | Target |
|---|---|
| First result of a warm search, whole catalog | 100 ms p95 |
| Small edit, feedback | 50 ms p95 |
| Frame with 100 and 1,000 nodes; with 10,000 | 16.7 ms p95; 33.3 ms p95 |
| Generated code against handwritten Rust | 5 % median, 10 % p95 |
| Warm build, logic; new declaration | 5 s p95; 15 s p95 |

Measure: `Get`, `Append`, `Set` on a list; a loop of native calls; the per-tick cost of scenarios A to C with their allocations; builds of 1, 10 and 50 documents; memory after repeating a scene. Four samples do not support a p95: say how many there are. Improve only what a measure shows.

### 21.6 Closing

Complete only if the scenarios are demonstrated, the general rows have a state with evidence, code-only, visual-only and mixed games export and run in both profiles, and no mandatory capability is a placeholder or a disabled entry. Update the README, the ADR and `docs/Editor_Retest.md`. Propose to the owner, without editing it, the text the canon needs for decisions 1, 2 and 4 of §2. Do not start the GAS_Core port.

---

## 22. Evidence behind this document

Executed while writing it, outside the repository, with Godot 4.8.stable.steam.6b1d9928d, gdext 0.5.6, the approved lock, offline and with warnings denied:

| Checked | Result |
|---|---|
| `experimental-godot-api` with the approved lock | compiles; `NavigationAgent2D` usable |
| Class with `base=CharacterBody2D` and `#[func(gd_self)]` in `ready` and `physics_process` | runs; velocity applied by `move_and_slide` |
| Export attributes | property list with the expected types, hints and groups; a value equal to the default is not saved in the scene |
| `#[rpc(any_peer, call_local, reliable, channel = 2)]` | reported by the engine as configured |
| Signal with a resource, resource held by a member, weak lookup by identity | work |
| `intersect_ray_into`, `duplicate_node`, `duplicate_resource`, `try_call`, typed dictionaries, packed arrays | compile. `try_call` of a missing method returns an error, not a panic |
| `Option<Vector2>` as a registered result | does not compile |
| Library in a `.gdignore` directory | not listed on import; loads on request |
| Relative `CARGO_HOME` | Cargo resolves it against its own directory |

Not executed, and therefore to prove in their block: the Inspector with several class names in one hint, export of a project with the `.gdignore` directory, waits across function calls, undo through the editor bridge, two network peers, and every performance figure.

Counts from the dump of this engine, for orientation and never as acceptance: 1,069 classes, 17,205 methods, 4,270 properties, 518 signals, 114 utility functions, 42 singletons, 38 builtin types.

**References.** Godot 4.8 [source](https://github.com/godotengine/godot/tree/4.8-stable) and [documentation](https://docs.godotengine.org/en/4.8/); [gdext](https://github.com/godot-rust/gdext), read from the pinned 0.5.6 sources; Orchestrator at [the revision the canon cites](https://github.com/CraterCrash/godot-orchestrator/tree/92d72754989e5367a470b29718b46c2d6ed12033); [Blueprint documentation](https://dev.epicgames.com/documentation/en-us/unreal-engine/blueprints-visual-scripting-in-unreal-engine). `CLAUDE.md` §7 requires consulting how both solve each problem before implementing; record what was read and what was inaccessible. Do not copy their code.
