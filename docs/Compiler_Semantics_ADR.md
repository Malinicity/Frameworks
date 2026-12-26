# ADR: semantics of compiled visual programs

| | |
|---|---|
| Status | Accepted, December 17, 2026. Revised the same day after an external review and after measuring on Godot 4.8 the assumptions of decisions 5, 6 and 7 (`artifacts/retest/native-assumptions/`). Implemented by the AOT compiler; what is proven and what is not is recorded in `docs/Editor_Retest.md`, section "AOT compiler, native build and basic debugging". |
| Scope | Eight questions that decide what a compiled graph does when it runs, left open by the semantic model and required by canon 12.3.2 before compiler work. |
| Authority | [`Frameworks_Canon.md`](Frameworks_Canon.md) is the only normative source. This record refines it for implementation and adds no mandate of its own. Where the two disagree, the canon governs and this record is corrected. |
| Target | The single backend of canon 1.1: typed IR and CFG, Rust source, Cargo and rustc, native GDExtension for Godot 4.8. |

## How to read this record

Each decision states its context, the problem, what the references actually do, the alternatives that were weighed, the decision, and what an implementation must demonstrate. The acceptance tests are obligations of the compiler delivery. Which of them run, against the real engine, and which are still open is recorded in `docs/Editor_Retest.md`; none is claimed to pass without that evidence.

References were read on December 17, 2026. Godot statements were checked against the source at tag `4.8-stable`; Orchestrator statements against the revision pinned by the canon, `92d72754989e5367a470b29718b46c2d6ed12033`. Where only secondary evidence was found, that is said. No third-party code is copied or translated.

## Terms shared by all decisions

- **Language.** Games built with Frameworks are programmed in Rust, by hand and with graphs compiled to Rust, and run in Godot as a GDExtension. GDScript is neither an authoring language nor a compilation target. Where this record mentions it, it is a reference for Godot's behavior. No script of a project takes part: Frameworks refuses a project that holds scripts before it starts the engine on it (canon 1.1 and 5.2), and the cases below that name a GDScript caller or listener are exercised by handwritten Rust.
- **Activation.** One run of compiled code started from outside it: an engine callback, one handler receiving one signal, a call from handwritten Rust (or from any other code in the project), or the resumption of one wait. It ends when it completes, when it reaches a wait, or when it faults.
- **Fault.** A defined failure of one operation: overflow, a zero divisor, a non-finite result, a conversion that does not fit, a null or freed reference, or an exhausted call depth. A fault is a value in generated code (`Result`), never a Rust panic and never undefined behavior.
- **Effect of a fault.** The activation stops at the faulting node. Nothing after that node runs, in that activation or in the compiled calls that lead to it. Effects already performed stay performed; there is no rollback. The fault is reported once, through Godot's error output and to an attached debugger, with the class, document, graph, node and pin. The instance stays usable for later activations.
- **Profile independence.** Debug and release builds of the same program produce the same values, the same effects in the same order and the same faults. Generated code therefore never relies on an operator or an engine behavior that depends on a build flag, and contains no semantic `cfg(debug_assertions)`, `debug_assert!` or profile-dependent check. Instrumentation may observe; it may not change an outcome. The one exception is exhaustion of the native stack (decision 6): how deep a program can nest before it runs out depends on frame sizes, so the point at which that fault is raised may differ between builds. Two things are outside this rule, because they are not the program changing by itself: a node its author marked *Development only* is not in a release build, and a debug build records which nodes execution reached for the debugger to read. That record only observes: it is written on the line of the statement it precedes, so it adds no place to stop, and it is kept in a fixed ring whose overflow is told.

## 1. Overflow of `i64` arithmetic

**Context.** `Integer` is a signed 64-bit type. The catalog has `AddInteger`, `SubtractInteger` and `MultiplyInteger`, and will gain negation and division.

**Problem.** Define the result when the mathematical value does not fit in `i64`.

**References.**
- Rust Reference, [operator expressions](https://doc.rust-lang.org/reference/expressions/operator-expr.html): integer operators panic on overflow when overflow checks are on; `MIN / -1` and `MIN % -1` are checked even with them off.
- Cargo Book, [profiles](https://doc.rust-lang.org/cargo/reference/profiles.html): `overflow-checks` is `true` in `dev` and `false` in `release` by default. Plain `+` on `i64` is therefore a different program in each profile.
- Godot 4.8, [`core/variant/variant_op.h`](https://github.com/godotengine/godot/blob/4.8-stable/core/variant/variant_op.h): integer addition and multiplication are the C++ operators, with no overflow check.
- C2Rust, [`operators.rs`](https://github.com/immunant/c2rust/blob/master/c2rust-transpile/src/translator/operators.rs): unsigned arithmetic is emitted as wrapping method calls and signed arithmetic as plain Rust operators. A generator that emits plain operators hands this decision to the build profile.

**Alternatives evaluated.**

| Alternative | For | Against |
|---|---|---|
| Wrapping | Fastest, matches what Godot does in practice | A health or currency counter silently changes sign. Violates NO-SILENT-FAILURE |
| Saturating | No sign flips | Silently wrong, and no longer associative, so regrouping nodes changes results |
| Rust default operators | No work in the generator | Panics in debug, wraps in release: two semantics for one graph |
| Error output pin on every arithmetic node | Failure visible in the graph | Every expression grows a second wire and a branch; unusable for ordinary math |
| Checked, faulting | Never wrong silently, identical in both profiles, no extra wires | One predictable branch per operation |

**Decision.** `i64` arithmetic is checked. When the result does not fit, the operation faults. Wrapping or saturating arithmetic, if the catalog ever offers it, is a separate node with that word in its name; no setting, profile or optimization level selects it.

**Justification.** It is the only alternative that is at once deterministic across profiles, free of silently wrong values and free of extra wiring. Overflow in gameplay arithmetic is almost always a bug, so the default must surface it at its node.

**Guarantees.** An `i64` value observed by a compiled program is the mathematically exact result of the operations that produced it.

**Edge cases.** `MIN` negated, `MIN - 1`, `MIN * -1` and `MIN / -1` fault. `MIN % -1` is `0`, which is exact and does not fault (Godot's `modulo_no_overflow` returns the same). `-0` does not exist for integers.

**Architectural consequences.** Lowering emits `checked_add`, `checked_sub`, `checked_mul`, `checked_neg` and checked division. Constant folding uses the same operations and never produces a value from an operation that would fault; whether such an operation is also a compile diagnostic is decided by rule 6 of decision 4. Reassociation of integer expressions is not a permitted optimization, because it can move or remove a fault.

**Performance.** On x86-64 a checked addition is the addition and a jump on the overflow flag. Fault construction is out of line. The paired budget of canon 20.4 applies against handwritten Rust that uses the same checked operations.

**Ownership.** None: operands and results are `Copy`.

**Acceptance tests.**
1. `i64::MAX + 1` faults at the addition node; the node connected after it does not run.
2. A `Set` executed before the faulting node keeps its effect.
3. The same program yields the same fault at the same node in `dev` and `release`.
4. `i64::MIN % -1` yields `0`; `i64::MIN / -1` faults.
5. A constant expression that always overflows and is evaluated on every arrival at its consumer is reported at compile time with its node (rule 6 of decision 4).
6. After a fault, the next activation of the same instance runs normally.

## 2. Division and remainder by zero

**Context.** The catalog has no division or remainder nodes yet; it must not gain them with undefined behavior at zero. `Integer` is `i64` and `Float` is `f64`.

**Problem.** Define `a / b` and `a % b` when `b` is zero, for both types, and fix the rounding of integer division.

**References.**
- Rust Reference, [operator expressions](https://doc.rust-lang.org/reference/expressions/operator-expr.html): integer division and remainder by zero panic; integer division rounds toward zero and the remainder takes the sign of the dividend.
- Godot 4.8, [`variant_op.h`](https://github.com/godotengine/godot/blob/4.8-stable/core/variant/variant_op.h): the checked evaluator reports `Division by zero error` and `Modulo by zero error`, while the validated and pointer evaluators of the same operators do not check the divisor.
- Orchestrator, [`script_vm.cpp`](https://github.com/CraterCrash/godot-orchestrator/blob/92d72754989e5367a470b29718b46c2d6ed12033/src/script/script_vm.cpp): the VM inspects the validity of an operator result only under `DEBUG_ENABLED`, so whether the program stops depends on the build.
- Unreal Engine, [SafeDivide](https://dev.epicgames.com/documentation/en-us/unreal-engine/BlueprintAPI/Math/Float/SafeDivide): returns `0` when the denominator is zero.

**Alternatives evaluated.**

| Alternative | For | Against |
|---|---|---|
| Return `0` (Blueprint) | Never stops | Invents a value. A missing divisor becomes indistinguishable from a real zero and propagates |
| IEEE result for floats (`inf`, `NaN`) | What the hardware does | Admits non-finite values, excluded by decision 3 |
| Return the dividend, or a type extreme | Never stops | Arbitrary, and wrong silently |
| Optional result pin | Explicit | Every division needs a branch, including the ones with a constant divisor |
| Fault, plus a separate total operation | Correct by default, explicit when zero is expected | Authors who expect zero divisors must say so |

**Decision.**
- Integer `/` truncates toward zero and `%` takes the sign of the dividend. A zero divisor faults.
- Float `/` and `%` fault when the divisor is `+0.0` or `-0.0`, and when the result is not finite.
- A divisor that is a literal zero, or folds to one, is a division that always faults. It is a compile diagnostic at the node where rule 6 of decision 4 says so, and a runtime fault where that rule leaves it to run time.
- A graph that expects zero divisors says so with a distinct node that takes the value to produce in that case as an input (`Divide or`). There is no hidden fallback value.

**Justification.** One rule for both numeric types, the same as for overflow: an operation without a correct answer does not invent one. The explicit fallback node keeps the convenient case convenient without making it the default.

**Guarantees.** No division produces a value that the author did not either compute or provide.

**Edge cases.** `0 / 0` faults for both types. `MIN / -1` is an overflow (decision 1). A subnormal float divisor is not zero; if the quotient overflows `f64` the non-finite rule applies. `Divide or` produces its fallback only for a zero divisor, not for overflow.

**Architectural consequences.** Division is never emitted as a bare operator. It is not hoisted out of a branch or speculated, because that would create a fault on a path that does not divide.

**Performance.** One compare and a predictable branch before an instruction that already costs tens of cycles. A nonzero constant divisor lowers without the check.

**Ownership.** None.

**Acceptance tests.**
1. `7 / 0`, `7 % 0`, `7.0 / 0.0`, `7.0 / -0.0` and `0.0 / 0.0` fault at their node in both profiles.
2. `-7 / 2 == -3` and `-7 % 2 == -1`.
3. A literal zero divisor wired straight into a `Print` that execution reaches is reported without running the program.
4. `Divide or` with fallback `1` yields `1` for a zero divisor and the quotient otherwise.
5. A division by a variable that holds zero, feeding a node on the untaken side of a `Branch`, does not fault.

## 3. NaN, infinities and conversions between `f64` and `i64`

**Context.** `Float` is `f64`. Documents already refuse non-finite literals: `Float::new` returns `None` for NaN and both infinities. The catalog has `ToFloat` (`i64` to `f64`) and no conversion in the other direction yet.

**Problem.** Decide whether non-finite values exist while a program runs, and define both conversions.

**References.**
- Rust Reference, [casts](https://doc.rust-lang.org/reference/expressions/operator-expr.html#numeric-cast): float-to-integer `as` truncates, saturates at the bounds and maps NaN to `0`.
- Rust std, [`f64`](https://doc.rust-lang.org/std/primitive.f64.html): NaN sign and payload are unspecified and may change between versions and targets; the precision of functions such as `sin` is non-deterministic.
- Godot 4.8, [`variant_construct.h`](https://github.com/godotengine/godot/blob/4.8-stable/core/variant/variant_construct.h): `int` is constructed from `float` with a plain C++ conversion, with no check for NaN, infinity or range.

**Alternatives evaluated.**

| Alternative | For | Against |
|---|---|---|
| IEEE propagation | No checks, familiar to engine programmers | NaN makes comparisons false both ways, so `Branch` takes the wrong side silently; it breaks equality of values, cannot be saved as a default and surfaces far from its cause |
| Replace non-finite results with `0` | Never stops | Invents values |
| Saturating float-to-integer (Rust `as`) | Total | NaN becomes `0` and `1e30` becomes `i64::MAX`, both silently |
| Finite-only values, checked at the producing operation and at the boundary | The fault is reported where it is born; runtime values and saved values are the same set | A check on float results that cannot be proved finite |

**Decision.**
- Every `f64` that a compiled program holds is finite. An operation whose IEEE result is NaN or infinite faults.
- A float arriving from outside compiled code (an engine property, a signal argument, a call from GDScript or handwritten Rust) is checked where it enters. A non-finite value faults there, naming the source.
- `i64` to `f64` is total and rounds to nearest, ties to even. It stays an explicit node; no connection converts implicitly.
- There is one floating-point type. Godot's `float`, `_process(delta)` and saved scenes are 64 bits wide, so a narrower type would change values at every crossing. `f32` exists only at the edge where an engine parameter or a vector component is single precision: the value is rounded to nearest, and a finite `f64` that becomes infinite faults `NotFinite`. Reading a component widens exactly. This is the only implicit change of representation and it belongs to the boundary; the editor shows it on the pin.
- `f64` to `i64` is an explicit node, truncates toward zero and faults when the truncated value does not fit in `i64`. Floor, ceiling and round are distinct nodes with the same range rule.

**Justification.** The document model is already finite-only. Extending that invariant to runtime gives one value domain for defaults, variables, pins and saved data, and turns the hardest class of float bug (a NaN found frames later) into a diagnostic at the node that made it.

**Guarantees.** Comparisons of floats in compiled programs are total. A runtime value of type `Float` can always be written as a literal of that type.

**Edge cases.** `-0.0` is finite, compares equal to `+0.0` and converts to `0`. Subnormals are admitted and are not flushed. `f64::MAX + f64::MAX` faults. `ToFloat` of `i64::MAX` is finite (`2^63`) and inexact. Floats are not admitted as map or set keys. Transcendental functions, when added, are excluded from any claim of bit-identical results across platforms.

**Architectural consequences.** Lowering inserts `is_finite` checks after operations that can leave the finite range and at boundary reads. The IR carries finiteness so that checks after operations that cannot overflow (comparisons, `min`, `max`, negation, absolute value) are not emitted. No fast-math and no reassociation of float expressions (canon 6.6 applies the same rule to the port).

**Performance.** One compare per checked result, branch predicted not taken. A fault names the first operation that produced a non-finite value, so every operation that can produce one is checked before the next fallible operation or effect runs. That a non-finite intermediate keeps a later result non-finite is not enough to defer a check: the fault would name the wrong node, and an operand evaluated in between could fault first or be observed. A check may be merged with a later one only when the compiler proves that the fault reported, the node it names and everything observable before it are unchanged.

**Ownership.** None.

**Acceptance tests.**
1. `f64::MAX * 2.0` faults at the multiplication node in both profiles.
2. A GDScript caller passing `NAN` to a compiled method gets a reported fault naming the parameter, and the method body does not run.
3. `-1.9` converts to `-1`; `9.3e18` faults; `-0.0` converts to `0`.
4. `ToFloat` of `9_007_199_254_740_993` yields `9_007_199_254_740_992.0`.
   `9_223_372_036_854_774_784`, the largest `f64` below `2^63`, converts exactly.
5. No generated comparison of two `Float` values has a path for NaN.
6. In `(f64::MAX * 2.0) + 1.0` the fault names the multiplication, not the addition.
7. A GDScript `0.1` returned by a compiled function equals `0.1`.
8. `1.0e39` assigned to a component of an engine vector faults `NotFinite`.
9. In a call whose first argument is `f64::MAX * 2.0` and whose second argument divides an integer by zero, the fault is the non-finite multiplication.

## 4. Short circuit and evaluation order

**Context.** Execution wires order impure nodes. Data wires feed them from pure nodes (literals, reads, arithmetic, field access) which have no execution pins. `Get` reads mutable state, so when and how often a pure node is evaluated is observable.

**Problem.** Define when pure nodes are evaluated, how many times, in which order, and whether `And`, `Or` and `Select` evaluate the operands they do not need.

**References.**
- Rust Reference, [lazy boolean operators](https://doc.rust-lang.org/reference/expressions/operator-expr.html#lazy-boolean-operators): the right operand is evaluated only when the left does not decide.
- Godot 4.8, [`gdscript_byte_codegen.cpp`](https://github.com/godotengine/godot/blob/4.8-stable/modules/gdscript/gdscript_byte_codegen.cpp): `and` and `or` compile to conditional jumps over the right operand.
- Unreal Engine, [Functions](https://dev.epicgames.com/documentation/en-us/unreal-engine/functions-in-unreal-engine): a pure function is called once for each node it is connected to. That `AND`, `OR` and `Select` evaluate all their inputs is reported consistently by users ([Epic forums](https://forums.unrealengine.com/t/and-and-or-blueprint-nodes-connections-are-always-evaluated-no-short-circuit-evaluation/335079)); no official page stating it was found.

**Alternatives evaluated.**

| Alternative | For | Against |
|---|---|---|
| Evaluate every connected input eagerly | Simple to explain | A guard such as `is valid and target.health > 0` faults on the guarded read |
| Re-evaluate a pure node once per consuming pin | No sharing analysis | A diamond of pure nodes is evaluated exponentially, and two pins of one node can see two different values of one wire |
| Evaluate each pure node once per activation and cache | Cheapest | A `Get` after a `Set` in the same activation would read the old value |
| Demand-driven, once per arrival at the consuming impure node | Matches what the wires say at the moment the node runs | Lowering must place temporaries per consumer |

**Decision.**
1. When execution arrives at an impure node (including `Branch`, `Switch`, `Set`, `Call`, `Emit`, `Return` and waits), its data inputs are evaluated then, before the node acts, in the declared order of its input pins. Each input evaluates its producers depth-first, again in declared pin order.
2. Within one arrival, a pure node is evaluated at most once, and every pin that reads it in that arrival sees that value. The next arrival, at the same or another impure node, evaluates it again.
3. A value produced by an impure node is computed when that node runs and read as stored afterwards.
4. `And` and `Or` evaluate their left operand first and evaluate the right operand only if the left does not decide the result. `Select` evaluates its selector and then only the chosen input. A pure node needed only by a skipped operand is not evaluated, and cannot fault.
5. Node positions, wire shapes, creation order and identifiers never influence evaluation order.
6. An operation whose operands are constants and which always faults is a **compile error** when it is evaluated on every arrival at a reachable impure node: that node could never run. It is a **warning**, and a runtime fault if it is ever evaluated, when an operand of `And`, `Or` or `Select` that is not itself constant decides whether it is evaluated. It is **nothing** when constants alone prove it is never evaluated: it sits behind `Or(true, …)`, behind `And(false, …)`, in an input a constant `Select` does not choose, or it only feeds nodes that execution cannot reach. A `Branch` is not such a guard: both of its sides are reachable unless its condition is a constant.

**What "pure" does and does not license.** Five properties are independent, and only the last one permits fewer evaluations than rule 2 describes. They are properties the analysis computes for an expression, not subsystems.

| Property | Meaning | Example that has it | Example that lacks it |
|---|---|---|---|
| Declared pure | Changes nothing outside its own locals | A function that reads a member and returns it doubled | `Set` |
| Reads state | Its value can differ between two arrivals | `Get` of a variable; a pure function that reads a member | `Add` of two literals |
| Total | Cannot fault | Comparison of two floats | Integer division by a variable |
| Fallible | Can fault for some operands | `AddInteger` | `Is valid` |
| Reusable | A value computed for one arrival may serve another | Total, and reads no state | Anything that reads state or can fault |

Within one arrival a pure node is evaluated once whatever its properties (rule 2). Across arrivals only a reusable expression may be shared. A declaration of purity alone licenses neither sharing across arrivals, nor repeating, moving or removing an evaluation.

**Justification.** Rule 2 gives a wire one value per step, which is how a graph is read, without freezing reads of mutable state for a whole activation. Short circuit matches both Rust and GDScript, the two languages a compiled class lives between, and makes guards expressible without nesting `Branch` nodes.

**Guarantees.** For a given state and inputs, the sequence of state reads, faults and effects of an activation is a function of the graph's semantics alone.

**Edge cases.** A pure node read both by a skipped operand and by a later input of the same arrival is evaluated once, at its first actual demand. A pure node feeding two successive impure nodes is evaluated twice, with a `Set` between them visible to the second. An unconnected input takes its default at the same point in the order.

**Architectural consequences.** The CFG, not the data graph, owns evaluation: lowering emits, per impure node, an ordered prelude of temporaries, and splits blocks for `And`, `Or` and `Select`. Common subexpressions may be merged across arrivals only when the expression reads no mutable state and cannot fault. Source maps attribute each temporary to its producing node.

**Performance.** Temporaries are Rust locals. No memo table, hash lookup or allocation exists at runtime.

**Ownership.** A temporary that holds a collection or text is borrowed by all readers in its arrival and moved into the last one that needs ownership.

**Acceptance tests.**
1. `Or(true, <operand that divides by a literal zero>)` compiles and completes without a fault; with a variable in place of `true` it compiles with a warning, and faults only when the variable is false.
2. A pure `Get` wired to two pins of one `Call` is read once; wired to two consecutive `Call` nodes with a `Set` between them, it yields the old value to the first and the new value to the second.
3. Two faulting operands on pins 1 and 2 of one node report the fault of pin 1.
4. `Select` with a faulting unselected input completes.
5. Moving every node of a program on the canvas produces byte-identical generated code.

## 5. Signal delivery: timing, order and reentrancy

**Context.** A document declares signals, `Emit` nodes raise them and `Handler` nodes receive them. Compiled classes register their signals with Godot, so GDScript and handwritten Rust can connect to them and emit them.

**Problem.** Decide whether delivery is synchronous or queued, in which order handlers run, and what happens when handlers connect, disconnect, free objects or emit again.

**References.**
- Godot 4.8, [`core/object/object.cpp`](https://github.com/godotengine/godot/blob/4.8-stable/core/object/object.cpp), `Object::emit_signalp`: the connections are copied before the first call; one-shot connections are removed before any call; deferred connections are pushed to the message queue and the rest are called inline; a target freed during the emission is skipped; nested emission is allowed.
- Godot 4.8, [`core/templates/hash_map.h`](https://github.com/godotengine/godot/blob/4.8-stable/core/templates/hash_map.h): the map that holds the connections remembers insertion order and iterates by it.
- Unreal Engine, [Multicast delegates](https://dev.epicgames.com/documentation/en-us/unreal-engine/multicast-delegates-in-unreal-engine): the execution order of bound functions on `Broadcast` is not defined.

**Alternatives evaluated.**

| Alternative | For | Against |
|---|---|---|
| Queue every delivery | No reentrancy | State changes by handlers arrive a frame late; differs from every Godot signal the author knows; a second queue beside Godot's |
| Unordered synchronous (Blueprint) | Freedom for the implementation | Programs that work by accident and break on an unrelated edit |
| Own dispatcher with mutation-safe lists | Cleaner rules for disconnection during emission | A second signal system. GDScript listeners would follow different rules than compiled ones |
| Godot's emission, with compiled connections made in a defined order | One system for all listeners, synchronous and ordered | Inherits Godot's rule that a listener disconnected mid-emission can still receive that emission |

**Decision.**
- `Emit` emits the Godot signal. Delivery is synchronous: it returns after every non-deferred handler has run to completion or to its first wait.
- Handlers run in connection order. A compiled class connects its own `Handler` nodes when the instance is initialized, in the order of the signal declarations and, for one signal, in the order the handler nodes are stored in the document.
- The set of receivers is fixed when the emission starts. A handler connected during it does not receive it; a handler disconnected during it may still receive it, as in Godot; a receiver freed during it is skipped.
- Reentrant emission is allowed and nests depth-first. It counts against the call depth of decision 6.
- Deferred delivery exists only where an author asks for it, on the emission or the connection, and uses Godot's message queue.
- Arguments are evaluated once, before the first handler. Godot passes one set of arguments to every listener and shares `Array` and `Dictionary` by reference: measured on 4.8, an element appended by the first listener is seen by the second and by the emitter. Compiled code therefore emits collections read-only, at every level of nesting. A listener that wants to change one duplicates it; a GDScript listener that tries to change it in place gets Godot's read-only error and the following listeners still see the original.
- Each handler invocation is its own activation. A fault in one is reported and does not stop the other handlers or the emitter.

**Justification.** Signals are a boundary shared with code that is not compiled from graphs, so the engine's semantics must be the semantics. What Godot leaves to the program, the order in which a class connects its own handlers, is fixed here so that it is reproducible.

**Guarantees.** Two runs of the same program with the same connections deliver in the same order. No compiled handler runs on a freed instance.

**Edge cases.** A handler that emits its own signal recurses until it stops or exhausts the call depth. A one-shot handler that re-emits does not receive the nested emission. What happens when a listener destroys the emitter is decided in decision 6.

**Architectural consequences.** No dispatcher is generated. Generated code holds no borrow of the instance while it emits, so a handler can call back into it (canon 5.3, reentrancy). The handler order within a document becomes part of the semantic content that the compilation key hashes.

**Performance.** The cost of a Godot signal emission. Calls between compiled functions that are not signals stay direct Rust calls.

**Ownership.** Arguments are converted once per emission. An emission holds no strong reference to its receivers.

**Acceptance tests.**
1. Three handlers of one signal append `1`, `2`, `3` to a list in document order, before the node after `Emit` runs.
2. A GDScript listener connected after instantiation runs after the compiled handlers.
3. A handler that frees a later receiver prevents that receiver from running.
4. A handler connected during an emission first runs on the next emission.
5. A faulting first handler is reported, and the second handler and the emitter's next node still run.
6. Unbounded self-emission faults with the call-depth fault instead of crashing the process.
7. A listener outside compiled code that appends to an emitted list, and to a list nested in it, changes what neither the next listener nor the emitter sees.

## 6. Null, references, ownership, invalid references and recursion

**Context.** Class types are nominal and are the only types that admit `null`. Godot objects are either manually owned (`Object`, `Node`) or reference counted (`RefCounted`, `Resource`), and a `Node` can be freed by code that the holder of a reference never sees.

**Problem.** Define what a reference owns, what happens when it is null or its object is gone, and what bounds recursion.

**References.**
- Godot 4.8, [`RefCounted`](https://docs.godotengine.org/en/4.8/classes/class_refcounted.html): freed when no longer referenced; instances in a reference cycle are not freed automatically, and `weakref()` breaks a cycle.
- Godot 4.8, [`ProjectSettings`](https://docs.godotengine.org/en/4.8/classes/class_projectsettings.html): `debug/settings/gdscript/max_call_stack` defaults to `1024`.
- Orchestrator, [`script_vm.cpp`](https://github.com/CraterCrash/godot-orchestrator/blob/92d72754989e5367a470b29718b46c2d6ed12033/src/script/script_vm.cpp): awaiting on a freed object is detected and reported as an error.
- gdext 0.5.6, the pinned binding: `Gd<T>` to a reference-counted class holds a strong count, `Gd<T>` to a manually owned class does not keep it alive, and validity of the latter is checked by instance id.

**Alternatives evaluated.**

| Alternative | For | Against |
|---|---|---|
| Treat a null or freed reference as a no-op returning defaults | Programs keep running | A missing target looks like a target with zero health. Failures surface far from their cause |
| Non-null references only, `Option` for the rest | Strongest static story | Godot returns null and frees nodes at runtime, so the check still exists; every pin from the engine would be optional |
| Strong ownership of every referenced object | No dangling | Changes Godot's ownership: a graph variable would keep a freed enemy alive |
| Godot's ownership, checked use, faulting | Same lifetimes as handwritten code, defined failure | A validity check at uses that cannot be proved |

**Decision.**
- Only class-typed values can be `null`. Text, numbers, booleans, enumerations, structures and collections cannot.
- A reference does not change the ownership Godot gives its target: it keeps a `RefCounted` or `Resource` alive while it is held, and never keeps an `Object` or `Node` alive. Compiled code frees an object only where a node says so.
- A node that reads, writes, calls or emits a member of a class works on the object connected to its `Target` input, or on the running instance when the input is unconnected and the code is a function of that class or of one that inherits from it. The editor refuses every other case (FW0031). No instance is looked up, assumed or kept as a singleton.
- Reading a member of, calling, or emitting on a reference that is null or whose object was freed faults at that node, with distinct faults for the two cases. It never produces a default value.
- `Is valid` is total: false for null and for a freed object. Equality of references is identity.
- A proof of validity ends at anything that can run other code: a wait, a signal emission, a call into the engine or into handwritten code. The next use is checked again.
- Cycles of strong references are not collected. The compiler reports a cycle it can see in class members and offers weak references; it does not add a collector.
- Recursion is allowed. An activation may nest at most 1024 compiled calls and signal deliveries, in both profiles; the call that would exceed it faults. A counter alone does not protect the stack, so the same points also check that the thread stack has a reserved margin free, and fault with a distinct stack fault when it does not. Generated functions keep their own frames well below that margin. A structure cannot contain itself by value, which the editor already refuses; it can contain itself through a collection or a reference.
- **Destruction while code is running.** An activation belongs to its owning instance. Each time it regains control from something that can run other code (a compiled call, an emission, a call into the engine or into handwritten code) it checks, by instance id and before touching the instance, that the owner still exists. If it does not, the activation ends there: no further node runs, and like cancellation by destruction (decision 7) this is not reported as an error. Its compiled callers do the same as control returns to them.
- **Compiled code never destroys an object synchronously.** A node that frees defers the destruction to Godot's deferred point, after the activations on the stack have ended. Godot refuses a synchronous `free()` of an object that is emitting or running a method only in builds with `DEBUG_ENABLED` ([`object.cpp`](https://github.com/godotengine/godot/blob/4.8-stable/core/object/object.cpp), `OBJ_DEBUG_LOCK`); in other builds the free goes ahead, so a synchronous free would behave differently in the editor and in an exported game.

**Justification.** Lifetimes are the engine's, because scenes, GDScript and handwritten code share the same objects. Within those lifetimes the only safe choice is checked use with a named failure. The depth bound equals Godot's own default. The margin check exists because the bound is not enough. Measured on Godot 4.8's 8 MiB main thread with Rust alone (a GDExtension method calling itself through `Object::call`), a method holding 6 KiB of locals died with `STATUS_STACK_OVERFLOW` before reaching 1024 levels in both profiles. With the margin check the same method got a controlled answer at level 611 in a debug build and at level 840 in a release build.

**Guarantees.** No compiled program dereferences a freed object, and none ends the process through unbounded recursion of compiled calls.

**Edge cases.** Handwritten code can still destroy an object synchronously, including an emitter in the middle of its emission: measured through gdext, Godot reports it and goes on calling the remaining listeners. A compiled listener owned by the destroyed object does not run, and a compiled emitter ends its activation when the emission returns; what Godot itself does with the freed emitter is outside these guarantees. An object freed by such code is invalid for the rest of any activation that holds it. A reference stored in a collection is checked when it is used, not when it is read out. A reused engine slot does not revalidate an old reference, because identity includes the engine's generation. A loop made of execution wires without a wait is not bounded by the language, exactly like a loop in handwritten Rust; a cycle with no exit at all is a compile diagnostic.

**Architectural consequences.** Generated code carries an activation context with the depth counter. No borrow of an instance's state is held across a call that can re-enter. Null and validity analysis in the IR may remove a check only between points that cannot run other code.

**Performance.** An instance-id lookup per unproved use and one counter increment per compiled call. No tracing, no collector.

**Ownership.** Member and local variables of reference-counted class types own a count. Continuations hold what decision 7 says they hold.

**Acceptance tests.**
1. Calling a method on a null reference faults at the call node with the null fault.
2. Freeing a node from GDScript and then using a stored reference to it faults with the freed fault; `Is valid` on it returns false.
3. A variable holding a `Resource` keeps it alive after every other holder releases it; a variable holding a `Node` does not prevent `queue_free`.
4. A function that calls itself without end faults at depth 1025 in both profiles and the game keeps running.
5. A reference proved valid before an `Emit` whose handwritten handler frees it faults on its next use.
6. Unbounded recursion through `Object::call`, through a signal handler and through foreign code that calls back in each ends in a fault and not in a process exit, in debug and release, including with bodies that hold kilobytes of locals.
7. A handwritten listener that frees the emitter: no node after the `Emit` runs and no error is reported for the emitter's activation.
8. A node that frees its own instance, followed by a `Print`: the `Print` runs and the instance is gone after the deferred point, identically in the editor and in an exported release build.

## 7. Interleaving, suspension, resumption, cancellation and destruction

**Context.** When this was decided, `Delay` was the only node that waited; waits on signals and engine operations were to follow. Events, handlers and macros expanded into them may wait. A function body that can wait was refused by the editor (diagnostic FW0027), so calls stayed synchronous. Waits for other objects and functions declared to wait came later: see "Decisions of the general language".

**Problem.** Define what else may run while a wait is pending, what a wait keeps, when it resumes, and what happens when it is canceled or its instance is destroyed.

**References.**
- Godot 4.8, [`gdscript_function.cpp`](https://github.com/godotengine/godot/blob/4.8-stable/modules/gdscript/gdscript_function.cpp): a coroutine whose instance is gone is not resumed; debug builds report an error and release builds return silently.
- Orchestrator, [`script_vm.cpp`](https://github.com/CraterCrash/godot-orchestrator/blob/92d72754989e5367a470b29718b46c2d6ed12033/src/script/script_vm.cpp): a suspended function state is attached to its instance and resumed through a one-shot signal connection.
- Unreal Engine, [Delay](https://dev.epicgames.com/documentation/en-us/unreal-engine/BlueprintAPI/Utilities/FlowControl/Delay): calling the node again while it is counting down is ignored.

**Alternatives evaluated.**

| Alternative | For | Against |
|---|---|---|
| One pending wait per node, new arrivals ignored (Blueprint) | No accumulation | An arrival disappears silently, and two overlapping events share one timer by accident |
| One pending wait per node, new arrivals restart it | Useful for debouncing | The same silent loss, as the default |
| One continuation per arrival | Every arrival does what its wires say | Authors who want debouncing need a node that says so |
| A graph scheduler with tasks and priorities | Flexible | A runtime for visual programs; canon 12.3.1 excludes it |

**Decision.**
- Compiled code runs on Godot's main thread and is never preempted. Activations interleave only at waits. Between two waits, an activation is atomic with respect to every other activation, except those it causes itself by emitting or calling.
- Each arrival at a wait creates its own continuation, in storage the instance already owns: every wait node has a fixed capacity of pending continuations, typed and allocated with the instance, and a finished or canceled slot is reused under a new generation so that a stale resumption cannot match it. An arrival that finds no free slot faults at the wait node. Debouncing and "ignore while pending" are separate nodes with those meanings.
- A continuation holds the values that are live after the wait, by value (decision 8), and references as references, revalidated on use after resumption (decision 6). Instance members are not captured: the resumed code reads their current values.
- A wait is registered before control can reach anything that could complete it, so a signal emitted during the registering step is not missed. A repeated signal resumes a given continuation once.
- Continuations that become due at the same engine step resume in the order they were created. A wait never resumes synchronously inside the node that created it: a `Delay` of zero or less resumes on the next processing step.
- `Delay` measures the owner's scene time: the owner's own processing step advances its pending waits. It therefore follows the time scale, stops while the tree is paused, stops while the owner's process mode disables it and does not advance while the owner is out of the tree. A `SceneTreeTimer` cannot provide this: measured on 4.8, one created to respect pause still fired while its owner was disabled. Waits of this kind belong to classes that are nodes.
- A continuation is canceled when its owning instance is freed, or when the program cancels it. Leaving and re-entering the tree does not cancel it. A canceled continuation never runs again: no node after the wait executes and no late mutation happens. Effects before the wait are not reverted and no cleanup code is implied. Cancellation by destruction is a normal outcome and is not reported as an error, in either profile.
- When the awaited source is destroyed before completing, the wait faults in the waiting activation. (Refined for a wait on the signal of an object, which leaves by `Source lost` instead: see "Decisions of the general language".)

**Justification.** One continuation per arrival is the only default in which reading the wires predicts the behavior. Tying lifetime to the owning instance matches what Godot does for GDScript coroutines, minus the profile-dependent report.

**Guarantees.** No statement of a compiled program runs on behalf of a freed instance. Resumption order is reproducible for the same schedule of engine steps.

**Edge cases.** A handler that waits returns to the emitter at the wait; the emitter continues before the handler does. Several arrivals at one `Delay` in one step resume in arrival order. An owner freed and another instance created at the same address does not revive a continuation. Hot reload of the library cancels every pending continuation of its classes (canon 5.3).

**Architectural consequences.** Each event or handler that can wait lowers to a state enum of its own, with one variant per wait holding exactly the live values, stored inline in the slots of that wait. `Delay` is resumed from the owner's processing notification, with no timer object, no `Callable` and no connection per wait. A wait on a signal uses a connection that outlives individual waits, and matches the completion to a slot by generation. There is no scheduler, no executor and no interpretation loop: an instance looks only at its own slots.

As implemented, there is no state enum, and a wait for a signal of another object has a connection of its own: see "Where a wait continues" and "Decisions of the general language".

**Performance.** Arming and resuming a wait allocate nothing, on the Rust side or inside Godot, as HOT-PATH-ZERO-ALLOC requires. Both sides must be measured: on 4.8, 80 000 waits armed and resumed in preallocated slots made no Rust allocation and left Godot's static memory unchanged, while 10 000 pending `SceneTreeTimer`s held 3.7 MB and their one-shot connections another 9 MB. Captured values that own heap storage are moved into the slot. Live-value analysis keeps slots to what is read after the wait.

**Ownership.** The instance owns its pending continuations and drops them when it is freed. A continuation owns its captured values and the strong counts of captured `RefCounted` references, and nothing else.

**Acceptance tests.**
1. Two arrivals at one `Delay` resume twice, in arrival order.
2. Freeing the owner during a wait means no node after the wait runs and no error is reported, in both profiles.
3. A member changed by another activation during the wait is read with its new value after it; a local set before the wait keeps its value.
4. An awaited signal emitted synchronously by the registering step resumes the continuation.
5. A paused owner does not resume until unpaused; a time scale of 2 halves the wall time.
6. Removing the owner from the tree and adding it back during a wait does not cancel the wait, and the wait does not advance while the owner is out.
7. An owner whose process mode is disabled does not resume until it is enabled again.
8. After the instance is created, arming and resuming waits up to capacity changes neither a counting Rust allocator nor `OS.get_static_memory_usage()`.
9. One arrival more than the capacity of a wait faults at the wait node, and the pending ones still resume.

## 8. Copies, references, aliasing, mutability and map order

**Context.** Values flow on wires and are stored in variables, fields and collections. Godot's `Array` and `Dictionary` are shared by reference in GDScript; Rust values are owned. Collection nodes and `With` already take a value and produce a new one.

**Problem.** Decide which types are copied and which are shared, whether two names can observe each other's mutations, and in which order maps and sets are iterated.

**References.**
- Godot 4.8, [`Dictionary`](https://docs.godotengine.org/en/4.8/classes/class_dictionary.html): dictionaries are always passed by reference and preserve insertion order.
- Godot 4.8, [GDScript basics](https://docs.godotengine.org/en/4.8/tutorials/scripting/gdscript/gdscript_basics.html): arrays are passed by reference and shared.
- Unreal Engine, [Map containers](https://dev.epicgames.com/documentation/en-us/unreal-engine/map-containers-in-unreal-engine): a `TMap` owns its elements and copies deeply; iteration order is not reliable or stable.
- Rust std, [`HashMap`](https://doc.rust-lang.org/std/collections/struct.HashMap.html): iteration order is arbitrary and the default hasher is randomly seeded.

**Alternatives evaluated.**

| Alternative | For | Against |
|---|---|---|
| Collections shared by reference (GDScript) | Cheap, same as GDScript | Aliasing through wires: appending to a list read from one variable changes another, with no wire between them |
| Value semantics with iteration in hash order | Simple in Rust | Output changes between runs of the same program |
| Value semantics with sorted iteration | Deterministic | Differs from Godot's dictionaries, and reorders data the author inserted on purpose |
| Value semantics with insertion order | No aliasing, deterministic, matches Godot's order | Needs an insertion-ordered representation in generated code |

**Decision.**
- Booleans, numbers, text, enumerations, structures, lists, sets and maps are values, at any nesting depth. Assigning, passing, returning, emitting and capturing each give the receiver an independent value. No operation on one is observable through another.
- Class-typed values are references. Copies of a reference denote the same object.
- Only `Set` changes a variable. There are no reference parameters and no aliases of variables; a function hands results back through its outputs.
- Every instance initializes its members with its own copies of the declared defaults. A default is never shared between instances.
- Maps and sets iterate in insertion order. Replacing the value of a present key keeps its position; removing a key and inserting it again moves it to the end. A literal inserts its entries in the order its document stores them, which is ascending key order. `Union` yields the left set's elements followed by the right set's new elements in their order; `Intersection` and `Difference` keep the left set's order.
- Equality is structural for values, ignoring order in maps and sets, and identity for references.
- At the engine boundary, values are converted by copying in both directions. A GDScript caller that mutates an `Array` it received does not change compiled state.

**Justification.** Wires should be the only way data moves. Value semantics make that true, and insertion order is the one deterministic order that also matches what Godot users already observe.

**Guarantees.** A compiled program has no data races and no action at a distance between value-typed variables. Iteration order is a function of the program's operations.

**Edge cases.** A structure containing a reference copies the reference, not the object. A list of references to one object holds that object several times. Nested collections copy at every level observably, however storage is shared. Text compares by Unicode scalar values, without normalization.

**Architectural consequences.** Generated code never iterates a `std::collections::HashMap` or `HashSet`; maps and sets lower to an insertion-ordered representation owned by the generated support code. The compiler may move instead of copy, share storage with copy-on-write, or update in place when the old value is dead: these are optimizations under the rule that no program can tell.

**Performance.** Last-use moves and in-place updates remove most copies, in particular for the common `Get`, `Append`, `Set` sequence, which must lower without copying the collection. Acceptance includes a paired benchmark of that sequence against handwritten Rust.

**Ownership.** Values are owned by the variable, field, temporary or continuation that holds them. References follow decision 6.

**Acceptance tests.**
1. Copying a list into a second variable and appending to the second leaves the first unchanged, including for a list of lists.
2. Inserting `b`, `a`, `c` into a map iterates `b`, `a`, `c`; replacing `a` keeps the order; removing and reinserting `b` yields `a`, `c`, `b`.
3. Two runs in two processes iterate the same map identically.
4. Mutating a member of one instance does not change the same member of another instance with the same default.
5. A GDScript caller appending to a returned `Array` does not change the compiled member it came from.
6. `Get`, `Append`, `Set` on a list of 100 000 elements performs no full copy of the list.

## Coverage of canon 12.3.2

Canon 12.3.2 lists what must be specified before the compiler. This table says where each item is settled, so that nothing is specified twice.

| Item | Where |
|---|---|
| Argument order, no-exec evaluation, select and branch | Decision 4 |
| Boolean short circuit | Decision 4 |
| Overflow, NaN, invalid casts, division | Decisions 1, 2 and 3 |
| Recursion | Decision 6 |
| Member initialization and mutable defaults | Decision 8 |
| Return and error propagation | Terms shared by all decisions; decision 2 for explicit fallbacks |
| Definite assignment at joins | Settled by the static analysis of the authoring model; see "Semantic input for the AOT compiler" in [editor-design.md](editor-design.md) |
| Macro variable scope, shadowing | Settled by the authoring model: expansion is hygienic and locals belong to their function; see the same section |
| Implicit conversion | None between value types. A reference converts to a base class type |
| Overload resolution | There are no overloads: a name identifies one function in its scope |
| Virtual dispatch | A call to an overridden function runs the override of the instance's class, resolved by class identity, whether the replaced function is declared in the same document or inherited through an import; signatures of overrides are checked by the editor |
| Per-instance `Gate`, `DoOnce`, `MultiGate` | Per-instance state under decisions 7 and 8; see "Decisions of the general language" |

## Decisions taken while implementing the compiler

These settle details the eight decisions leave open. None of them changes a decision; each is exercised by a test that fails without it (see `docs/Editor_Retest.md`, "AOT compiler, native build and basic debugging").

- **A lookup that finds nothing.** The collection `Get` node has two outputs, the value and `found`. When the key or index is absent the value output holds the default of the element type and `found` is `false`; the collection is not changed. This is not an invented result in the sense of decision 2: the miss is a value the graph can read in the same node.
- **Event functions.** A method of a class may contain `Handler` roots. The function then has several roots: the entry of the function itself, and one per handler. Each handler is compiled to its own function, whose parameters are the instance and the parameters of the signal. A wait is accepted only on a path that starts at a handler; a wait reachable from the entry is refused (`FW0027` by the analysis, `FC0007` by the compiler). A call of an event function that waits still counts as suspending.
- **Where a wait continues.** A wait ends the activation. The values live at the node that follows it move into fixed storage owned by the instance; the continuation is an ordinary generated function that takes the instance and those values. There is no coroutine, state enum or interpreter.
- **Continuation storage.** Each wait has 16 slots in the instance (`support::WAITS`). A seventeenth arrival faults at the wait node with `Capacity` before it takes a slot and leaves the sixteen that are pending alone. Slots are made with the instance; arming and resuming allocate nothing.
- **Time and order.** The instance's own processing step advances its slots by the step's delta, so pause, disabled processing and absence from the tree stop the wait without canceling it. Due continuations are collected in one deferred call (`resume_due`) and run earliest-created first across all waits of the instance, holding no borrow of the instance while one runs. Creation order is a process-wide counter. A non-finite duration faults with `NotFinite`; zero or negative is due at the owner's next processing step. What a resumption arms while it runs is not due in that same deferred call: `resume_due` takes a horizon (the creation counter when it starts) and only continuations created before it are eligible, so a chain of zero-time waits advances one step per processing step and cannot starve the frame (`a_wait_of_no_time_resumes_at_the_next_processing_step_never_in_the_same_one`, red without the horizon).
- **Engine boundary results.** A call from the engine that faults returns the default of its result and logs once, as before; the facade now also records the fault, and `Functions.fault_kind()` and `Functions.fault_site()` say why the last call on this thread returned what it did (an empty text and -1 after a call that did not fail), so a real zero is told from a failure. A float that arrives not finite is refused at the boundary with `NotFinite` before any generated code sees it. An emission the engine refuses faults with `Signal`; connecting a handler is idempotent for a node made ready again and a refusal is reported with the handler's site, not ignored. After an emission the emitter is checked again; one that no longer exists ends the activation with `Gone`, a fault that is never reported (it is the normal end of decision 8). An emission nobody listens to is not a refusal: the engine answers `ERR_UNAVAILABLE` for a signal with no connection, and that is a normal end of the emission (found by the native test of `Signal`, which first faulted a listener-less emit). The refusal is real only while the emitter blocks its signals (`Signal`). `Gone` is reached by a listener that frees the emitter synchronously, which GDScript cannot do but a native class can; the native test builds the corpus with a handwritten listener class and sees the activation end with the default result and no `Frameworks fault`, while the engine itself prints its own error for freeing an emitting object (native test `an_emission_the_engine_refuses_faults_and_one_that_frees_the_emitter_ends_quietly…`). Reentrancy and several listeners are tested (`every_listener_hears_a_signal_even_when_one_calls_back_into_the_emitter`).
- **Verification before emission.** The verifier checks the signature of every collection operation (operand count, operand types, element types, result types) and that no local is read on a path where it was not written. Lowering refuses a chain of pure nodes deeper than 400 with `FC0009` at the node, and the compiler works on a thread with a 64 MiB stack so that the bound, not the stack of the caller, decides.
- **Destruction.** Freeing an instance drops its slots with it. Nothing resumes and nothing is reported.
- **Call depth and native stack.** Every call of a generated function counts against one limit of 1024 activations per thread (`Depth`), and the native stack is checked on every entry (`Stack`). A function that can start another activation enters `support::enter`. A function that can start none (arithmetic and collection operations only) has no activation to count, but its call is made through `support::probe`, the same two checks without the count, at every call site and at the engine boundary: the limit therefore holds for it as for any other function, and a call of it at the deepest level faults exactly as the call of a guarded function would (`the_boundary_keeps_the_depth_limit_for_leaf_calls…`, red without the probe). The stack floor is the real one: `pthread_getattr_np` and `pthread_attr_getstack`, asked once per thread through the only foreign declarations of the generated support that ask the system (external signatures, outside the pure compiler), plus a margin of 1 MiB or a quarter of the stack where the thread has less than 4 MiB; where the C library cannot answer, a budget of 4 MiB from the outermost activation. The margin is what decision 6 asks to leave to the engine; it is not a guarantee for code the engine runs on the same stack. An activation remembers the depth it was entered at and the floor of the stack, and restores them when it ends, so that the calls it makes through `probe` and its own end do not ask the thread again (every activation it started has ended by then, so the state of the thread is the one it left). The behaviour at the limits is unchanged. Measured cost of the guard: see "Performance evidence".
- **A list grown in its own variable is pushed in place.** An `Append` whose list is read from a variable and whose result is stored by the next `Set` into that same variable, with the result read by nothing else, is emitted as `variable.push(item)` on the line of the `Set` (the line of the `Append` stands empty, so a breakpoint on either stops before the list grows). The append cannot fault and the variable holds the longer list afterwards either way, so nothing observable differs; what changes is that the list is not moved through a function and back on every turn of a loop (`a_list_grown_in_a_loop_is_pushed_where_it_lives_and_not_moved_around_it`, red without the fusion).
- **Constant collections.** A literal list or set of integers, booleans or enumeration cases that is only asked `Contains` or `Length` is not built; the read is emitted as the comparison it stands for. Such a read is total and cannot fault, so nothing observable changes under decisions 4 and 8. A literal that is passed on, stored, changed or looked up with `Get` is still built as a value.
- **References.** A reference to an object that does not count is the engine's instance id (`Ref`, `Copy`); one to a counted object holds a count (`Held`, see *References* below). Every member access, call and emission resolves it first and faults with `Null`, `Freed` or `WrongClass`; no borrow of an instance is held across a call. The instance a method runs for is the exception: whoever enters the method has the object, hands it over (`own`) and the method works on it without looking for it again. The check after each call that may have freed it (`still_alive`) stays, and it is what ends the activation.
- **Engine names.** The engine sees the names the author wrote. A name that is a word of Rust gets a trailing underscore (`type` is `type_`); a name that is not made of ASCII letters, digits and `_`, or that would equal another name in the same scope after that rule, is refused (`FC0015`). Scopes are the class names (with `Functions`), the functions of the facade, and the signals and methods of each class together with the names the generated class defines itself. A name that the class of the engine already has is refused where it is declared.
- **Division, remainder and conversions are catalog nodes** (`Divide`, `Remainder`, `Divide or`, `Truncate`, `Floor`, `Ceiling`, `Round`, for `i64` and `f64`, with a `Divide or` fallback that applies to a zero divisor only), `Not`, `And`, `Or`, `Select` and a relation node per type. They are the nodes decisions 2, 3 and 4 already require; the canon (12.3.2 and 15) lists their semantics as prerequisites, so their absence was a gap, not a choice. A divisor that is a nonzero constant other than `-1` is emitted as the bare operator; any other divisor goes through `support::divide` and its checks. A zero divisor faults `DivideByZero` for both types; `f64` to `i64` faults `OutOfRange` outside `[-2^63, 2^63)`.
- **Constants that always fault (decision 4, rule 6).** An operation whose operands are constants and that always faults is refused at the node (`FC0016`) when nothing can skip it, and otherwise compiles with a warning (`FW0001`) and the run-time fault: the author sees it at the node either way, and a branch the program never takes is not an error. A node shared between a lazy arm and a later use may be worked out again after the join; the nodes concerned are pure, so the repetition cannot be observed.
- **Lazy `And`, `Or` and `Select`.** The right operand of `And` and `Or`, and the side `Select` does not choose, are evaluated in blocks of their own and joined through a result temporary; a constant condition removes the branch altogether. `Divide or` evaluates its fallback eagerly, as every other node evaluates its inputs. A producer shared between an arm and a later use is kept in a cell and worked out at its first demand, once per arrival; being pure is no reason to work it out again.
- **Waiting for a signal.** At first `Await <signal>` waited in a handler for a signal of the handler's own class, with no payload. The continuation lives in the same 16 slots as a timed wait and is woken by a connection made before the handlers, so a wait armed while a signal is delivered is not woken by that same emission. Waiting for the signal of another object came later: see "Decisions of the general language". `Cancel waits` clears every pending wait of the instance, timed or not (native test `a_handler_waits_for_a_signal_of_its_instance…`, both profiles).
- **Platforms.** Frameworks is for Linux x86_64 only (owner decision of 2026-12-26, canon 5.20). Nothing is kept working for Windows or macOS in this tree; the Windows version is a separate product line.
- **Handlers are connected when the instance is ready**, in the order of the declaration of their signals and then the order in which the handlers are stored.
- **Generated code is built with warnings denied and relaxes no lint (canon 3.1, 13.1 step 9).** The generated manifest sets `[lints.rust] warnings = "deny"`, and no generated file carries an `allow` other than `unsafe_code` on the engine boundary module. The causes are fixed in the emitter: a plan per function (`emit/stores.rs`) drops a store nobody reads (and writes `let _ = ...` for one that can fault), declares only the locals that are written or read, `mut` only where a local may be written twice or grown in place, and `_` before a parameter nobody reads; each module imports only what its text mentions (`emit/imports.rs`); the collection and support modules are public so their helpers are API, not dead code; and Rust names are spelled in the case Rust expects (types and variants in UpperCamelCase, functions, fields and members in snake_case, the identity of the declaration read back unambiguously from the end). Engine names stay as the author wrote them: a function whose name is not snake case is registered with `#[func(rename = ...)]`, a class with `rename`, and a signal, which the engine knows by the name of its Rust function, must be snake case or it is refused (`FC0015`).
- **Budgets and frames.** Visits, blocks, locals, statements, sites, nesting, tree and output are bounded (`compiler/src/limits.rs`); passing a bound is `FC0009` at a node. A function whose frame estimate exceeds 256 KiB is refused. The estimate is a model with a margin, not a promise of rustc.
- **Publication and installation.** A generation is published and activated only after the engine loaded a copy of it and saw the promised surface. Installation writes only files it owns under `frameworks_generated`, refuses links, and can be repeated after an interruption. Symbols stay in the store.
- **Where execution can stop.** The map records, per written position, the site, the receiver role (free, receiver, unavailable), whether execution can stop there and which occurrence of the node it is. The debugger reads an instance only from a receiver.

## Decisions of the general language

Taken with [General_Language.md](General_Language.md). Each is exercised by a test named in `docs/Editor_Retest.md`. Where Blueprint does otherwise, it says so. State trees and spatial queries are compiled too; what they do when they run is recorded in [States_Core_Design_ADR.md](States_Core_Design_ADR.md), not here.

**Numbers.** `Float` is `f64`, as in Godot. `f32` exists only where an engine signature or a component of a vector has it, and the conversion is made there.

**Flow.**
- The outputs of a `Sequence` run one after the other, and a loop runs its body once for each turn. A path that waits delays what follows it. In Blueprint a `Sequence` goes on without waiting, so this is a difference: here the order that the graph shows is the order in which things happen.
- A `Return` ends the function and leaves what was pending. A path that ends inside a loop or a sequence comes back to it.
- The bounds of a loop include the first and exclude the last. How many turns there are is decided when it begins, so a loop up to the largest integer ends.
- `Break` and `Continue` outside the loop, and entering a loop or a sequence again from inside it, are refused.
- `Gate`, `Do Once`, `Do N`, `Flip Flop` and `MultiGate` keep their state in the instance: one for each node, for each use of the macro it is in and for each class. A node that keeps state cannot be in a function without an object. It changes before what follows it runs.
- `Debounce` waits again from zero each time it is reached, and only the last wait goes on.
- Execution passes over a node that is turned off. One that execution does not come into and leave by one way only, or whose values are used, is refused when it is off.

**Values.** A division of whole vectors by zero faults like one of integers. The default of a value the engine would leave without meaning is the identity: a transform, a basis, a quaternion. Texts count characters, and not bytes. A function given to an operation over a list is chosen in the node and must be pure, so the order of its calls cannot be seen.

**References.** They refine decision 6.
- A reference to a `Node` or another `Object` is its instance id and keeps nothing alive. A reference to a `RefCounted`, and so to a `Resource`, keeps it alive, and is released like any value: on a cancellation, on a fault and when its owner ends.
- A circle of objects that count references is not released, as in GDScript. The help says so, a member that closes such a circle is warned about (`FW0045`), and `WeakRef` is there for it.
- Nothing here frees an `Object` that is not a `Node`; its author does.

**Objects of the engine.**
- Each member keeps the signature it was taken with and a revision of it. A member that changes or goes keeps its nodes and its wires, and stops the build with the name of both. A build compares what a document took from another extension with the catalog stored for the project (`FC0030` changed, `FC0031` gone) and never starts Godot to ask; that catalog is read again only on an explicit refresh.
- A call through the binding is the only way, except for what has no type: a member of another extension, `Object.call` and the like. Those are called by name, are checked when they run, fault with `MissingMethod` or `WrongType` and say `Dynamic` in their title.
- A class of another extension is held as its nearest class of the engine and told apart by its name.
- Scripts are not a provider of members or classes (canon 1.1): a class written in a script is refused at admission (`FC0034`). The engine's scripting classes (`Script`, `GDScript`, `Expression` and the others) are not offered either, and a document that already takes one still opens and is refused with the same code.

**Inheritance.**
- A class is generated whole, with everything it inherits, under the class of the engine at the end of its lineage. Godot sees sisters: `Derived is Base` is false in GDScript. This is a difference with Blueprint that the owner accepted.
- The project is closed, so a call on a reference to a base tries the classes it may be of. There are no names and no table when it runs.
- The engine's own methods (`_ready`, `_process` and the others) do the work of the generated class first and then what the author wrote. Replacing one without calling the parent never stops that work.
- An interface only states functions. A class keeps it by having them, its own or inherited. Its objects extend one class of the engine.
- A static function has no object and cannot be replaced. Godot sees it only on the class that declares it.

**Scripts in the place of a function (withdrawn).** An earlier decision let a function be left open to a script that extends its class. The Rust-only ruling (canon 1.1) withdraws it: no script is authored, admitted or run. A document saved with a function marked that way opens and keeps the mark, and the function's form can only turn it off. The compiler refuses such a function at its declaration (`FC0024`) before generating anything, and no generated class registers a virtual for scripts.

**Waits.** They extend decision 7.
- A wait for a signal of another object makes one connection for each wait, which the engine ends after one emission, with the object or with the receiver. It can have a limit of time. What it carries on `Timed out` and `Source lost` is the default of its type.
- A function may be declared to wait. Its body is written where it is called, once for each call, so it uses the storage of the handler, allocates nothing and can give results. It runs for the object that calls it and no other, and cannot contain itself.
- Only a class that inherits `Node` waits, because only a node sees time pass.

**Faults.** A fault names the node and, where one caused it, the input: the object, the divisor, the value, each argument.

**Network.** Godot's own. A function of a class of nodes is marked remote: who may ask for it, how it travels, its channel, whether it runs here too.
- A request for others says whether it was sent. Nobody connected, or no authority, is an answer and not a fault.
- What arrives is checked twice before the body runs: Godot checks who sent it, and the values and an optional pure function of the class check the rest. What is refused is reported once and changes nothing.
- A remote function takes values and not objects, files or structures: they mean nothing in another game.

**Tools of the editor.** A document marked as a tool is compiled to a library of its own that the game never has. The game that reaches the editor is refused, with the calls that lead there.
- A tool changes nothing while it runs. `Set` on a node or a resource and `Rename File` are written down; Godot shows them, checks that what the tool read is still so, and does them as one step that can be undone. A fault leaves nothing.

**Declarations.** Nothing shadows: a repeated name is refused. A constant is worked out when compiling. What changes belongs to a class: a document has no variables of its own.

**One project, one library.** Every document of the project is compiled together, whichever is open. One that is wrong stops the build and the library before it stays.
