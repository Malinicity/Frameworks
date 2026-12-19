//! The engine-facing surface: one class for each document, whose static
//! methods are the functions of the document that belong to no class.
//!
//! Faults never cross as panics. The boundary tells the engine once and
//! hands back the default of the result type; Rust callers use the typed
//! `Result` API of `functions` instead.
//!
//! Every value crosses as the engine's own type for it (see `cross`), several
//! results as an array in declaration order. A structure has no engine form,
//! so a function that takes or returns one stays Rust-only.

use super::classes::base_of;
use super::cross::{Cross, Edge, crosses};
use super::frame::Needs;
use super::imports::Need;
use super::names::{Names, ident, is_snake, local};
use super::writer::Writer;
use crate::ir::{Function, Library, Program, Ty};
use crate::native::Slot;
use crate::refusal::Refusal;
use visual::semantic::{Holding, Passing};

/// What every writer of the surface works from.
pub(super) type Given<'p> = (&'p Program, &'p Names<'p>, &'p Needs);

/// Whether the engine can call `function`, past its receiver.
pub(super) fn callable(function: &Function) -> bool {
    let skip = usize::from(function.owner.is_some());
    let params = function
        .params
        .iter()
        .skip(skip)
        .all(|id| function.local(*id).is_some_and(|held| crosses(&held.ty)));
    params && function.results.iter().all(crosses)
}

/// What the engine and what Rust call the method of `function`.
pub(super) fn called(names: &Names<'_>, function: &Function) -> [String; 2] {
    let engine = ident(&function.name);
    let rust = if is_snake(&engine) {
        engine.clone()
    } else {
        names.of(function)
    };
    [engine, rust]
}

/// The functions `library` shows to the engine.
pub(super) fn exposed<'p>(program: &'p Program, library: &Library) -> Vec<&'p Function> {
    let own = |held: &&Function| {
        held.id.document == library.document
            && held.variant == crate::ir::Variant::Plain
            && held.owner.is_none()
            && held.from.is_none()
            && callable(held)
    };
    program.functions.iter().filter(own).collect()
}

/// A value that crosses: its type and how the engine spells it.
pub(super) type Crossed = (Ty, Passing);

pub(super) fn write(w: &mut Writer, given: Given<'_>) -> Result<(), Refusal> {
    let (program, names, _) = given;
    for (at, library) in program.libraries.iter().enumerate() {
        let mut name = String::from("Functions");
        if at > 0 {
            name.push_str(&at.to_string());
        }
        w.require(Need::Godot);
        w.require(Need::Support);
        w.block("#[derive(GodotClass)]");
        let renamed = if library.name == name {
            String::new()
        } else {
            [", rename=", &library.name].concat()
        };
        w.block(&["#[class(init, base=RefCounted", &renamed, ")]"].concat());
        w.block(&["pub struct ", &name, ";"].concat());
        w.line("");
        w.block("#[godot_api]");
        w.open(&["impl ", &name, " {"].concat());
        w.block(super::surface::OBSERVERS);
        if program.tools {
            w.block(super::surface::PLANNED);
        }
        for function in exposed(program, library) {
            let [engine, rust] = called(names, function);
            method(w, given, function, [&engine, &rust])?;
        }
        w.close("}");
        w.line("");
    }
    w.head("Engine surface of the documents.");
    Ok(())
}

/// A method the engine calls by its name.
pub(super) fn method(
    w: &mut Writer,
    given: Given<'_>,
    function: &Function,
    [engine, rust]: [&str; 2],
) -> Result<(), Refusal> {
    let own = function.owner.map(|_| "gd_self");
    let renamed = (engine != rust).then(|| ["rename = ", engine].concat());
    let marks: Vec<&str> = own.into_iter().chain(renamed.as_deref()).collect();
    let attribute = if marks.is_empty() {
        String::from("#[func]")
    } else {
        ["#[func(", &marks.join(", "), ")]"].concat()
    };
    if let Some((remote, _)) = &function.remote {
        w.block(&super::remote::attribute(remote));
    }
    w.block(&attribute);
    let natural = |ty: &Ty| (ty.clone(), Passing::Natural);
    let skip = usize::from(function.owner.is_some());
    let params = function.params.iter().skip(skip);
    let params: Vec<(Ty, Passing)> = params
        .filter_map(|id| Some(natural(&function.local(*id)?.ty)))
        .collect();
    let results: Vec<(Ty, Passing)> = function.results.iter().map(natural).collect();
    let cross = cross(given.1, Edge::Own);
    let returns = returned(given.1, Edge::Own, &results);
    let spelled = params
        .iter()
        .map(|(ty, passing)| cross.spelled((ty, *passing)));
    let rust = ["fn ", rust].concat();
    head(w, function, &rust, (spelled, &returns));
    run(w, given, function, (&params, &results), [Edge::Own; 2])?;
    w.close("}");
    Ok(())
}

/// The method a script replaces `function` under, so that the engine offers it
/// and checks what the script takes and gives. A call asks for the script's own
/// before it runs the function, so this one never runs.
pub(super) fn asked(w: &mut Writer, given: Given<'_>, function: &Function, name: &str) {
    let cross = cross(given.1, Edge::Own);
    let natural = |ty: &Ty| (ty.clone(), Passing::Natural);
    let results: Vec<Crossed> = function.results.iter().map(natural).collect();
    let returns = returned(given.1, Edge::Own, &results);
    let params = function.params.iter().skip(1);
    let params = params.filter_map(|id| function.local(*id));
    let spelled = params.map(|held| cross.spelled((&held.ty, Passing::Natural)));
    w.block(&["#[func(virtual, gd_self, rename = ", name, ")]"].concat());
    head(
        w,
        function,
        ["pub fn script", name].concat().as_str(),
        (spelled, &returns),
    );
    let mut unused = String::from("this");
    for id in function.params.iter().skip(1) {
        unused.push_str(&[", ", &local(function, *id)].concat());
    }
    w.line(&["let _ = (", &unused, ",);"].concat());
    if let [(ty, passing)] = results.as_slice() {
        w.line(cross.absent((ty, *passing)));
    }
    w.close("}");
}

/// Give way to the function a script of the instance has for this one.
pub(super) fn give_way(w: &mut Writer, names: &Names<'_>, function: &Function) {
    let site = function.site.number().to_string();
    let cross = Cross {
        names,
        edge: Edge::Own,
        site: &site,
    };
    let name = ["\"_", &ident(&function.name), "\""].concat();
    let params = function.params.iter().enumerate().skip(1);
    let args = params.filter_map(|(at, id)| {
        let place = ["p", &at.to_string()].concat();
        let held = &function.local(*id)?.ty;
        Some(super::native::named(
            &cross,
            (held, Passing::Natural),
            &place,
        ))
    });
    let args: Vec<String> = args.collect();
    w.open(
        &[
            "if let Some(object) = support::scripted(&p0, ",
            &name,
            ", ",
            &site,
            ")? {",
        ]
        .concat(),
    );
    let call = [
        "support::invoke(object, ",
        &name,
        ", &[",
        &args.join(", "),
        "], ",
        &site,
        ")?;",
    ];
    match function.results.as_slice() {
        [ty] => {
            w.line(&[&["let value = "], &call[..]].concat().concat());
            let taken = cross.taken((ty, Passing::Variant), "value");
            w.line(&["return Ok(", &taken, ");"].concat());
        }
        _ => {
            w.line(&call.concat());
            w.line("return Ok(());");
        }
    }
    w.close("}");
}

const fn cross<'n>(names: &'n Names<'n>, edge: Edge) -> Cross<'n> {
    Cross {
        names,
        edge,
        site: "0",
    }
}

/// The line that opens the method `name` says, whose values cross as stated.
fn head(
    w: &mut Writer,
    function: &Function,
    name: &str,
    (params, returns): (impl Iterator<Item = String>, &str),
) {
    let own = function.owner.map(|_| String::from("this: Gd<Self>"));
    let skip = usize::from(own.is_some());
    let given = function.params.iter().skip(skip).zip(params);
    let each = given.map(|(id, ty)| [&local(function, *id), ": ", &ty].concat());
    let params: Vec<String> = own.into_iter().chain(each).collect();
    w.open(&[name, "(", &params.join(", "), ")", returns, " {"].concat());
}

/// The type of what a method gives back, where it gives something.
fn returned(names: &Names<'_>, edge: Edge, results: &[Crossed]) -> String {
    let cross = cross(names, edge);
    match results {
        [] => String::new(),
        [(ty, passing)] => [" -> ", &cross.spelled((ty, *passing))].concat(),
        _ => String::from(" -> VarArray"),
    }
}

/// What the binding's trait wants of a method the engine requires. The binding
/// takes a method that receives its object whole out of the trait, and this,
/// which it does not look into, leads back to it.
fn bridge(
    w: &mut Writer,
    (name, constant): (&str, bool),
    (returns, case): (&str, Option<String>),
    params: &[String],
) {
    let labels: Vec<String> = (0..params.len())
        .map(|at| ["a", &at.to_string()].concat())
        .collect();
    let takes = labels.iter().zip(params);
    let takes: String = takes
        .flat_map(|(label, ty)| [", ", label, ": ", ty])
        .collect();
    let gives: String = labels.iter().flat_map(|label| [", ", label]).collect();
    let returns = match &case {
        Some(case) => &[" -> ", case].concat(),
        None => returns,
    };
    let this = if constant { "(&self" } else { "(&mut self" };
    w.require(Need::Bridge);
    w.open("bridge! {");
    w.open(&["fn ", name, this, &takes, ")", returns, " {"].concat());
    let asks = ["Self::", name, "(self.to_gd()", &gives, ")"].concat();
    w.line(&match case {
        Some(case) => ["support::known::<", &case, ">(", &asks, ")"].concat(),
        None => asks,
    });
    w.close("}");
    w.close("}");
}

/// A method of the engine that `function` implements, with `first` done before
/// it runs.
pub(super) fn hook(
    w: &mut Writer,
    given: Given<'_>,
    function: &Function,
    name: &str,
    first: impl FnOnce(&mut Writer) -> Result<(), Refusal>,
) -> Result<(), Refusal> {
    let hook = function.hook.as_ref();
    let hook = hook.ok_or(Refusal::internal("a method the engine does not call"))?;
    let spelled = |slot: &Slot| (slot.ty.clone(), slot.passing);
    let params: Vec<(Ty, Passing)> = hook.args.iter().map(spelled).collect();
    let results: Vec<(Ty, Passing)> = hook.result.iter().map(spelled).collect();
    let class = function.owner.map(|class| given.0.class(class));
    let class = class
        .flatten()
        .ok_or(Refusal::internal("a method without a class"))?;
    // The engine's own signature says what each parameter is: an enumeration
    // has a type of its own there.
    let signature = [
        "godot::private::virtuals::",
        &base_of(class),
        "::Sig_",
        name,
    ]
    .concat();
    let returns = returned(given.1, Edge::Given, &results);
    let spelled = (0..params.len()).map(|at| {
        let at = at.to_string();
        ["<", &signature, " as support::At<", &at, ">>::Held"].concat()
    });
    let spelled: Vec<String> = spelled.collect();
    let known = class.required.iter();
    let mut known = known.filter(|held| *held.name == *hook.name);
    if let Some(held) = known.next() {
        // An enumeration has a type of its own in the trait, and no number to
        // fall back on for what did not finish.
        let case = match results.first() {
            Some((Ty::Enum(id), _)) => given.0.enumeration(*id),
            _ => None,
        };
        let case = case.and_then(|held| crate::native::enumeration(&held.name));
        bridge(w, (name, held.constant), (&returns, case), &spelled);
    }
    w.block("#[func(gd_self)]");
    let opening = ["fn ", name].concat();
    head(w, function, &opening, (spelled.into_iter(), &returns));
    first(w)?;
    run(
        w,
        given,
        function,
        (&params, &results),
        [Edge::Engine, Edge::Given],
    )?;
    w.close("}");
    Ok(())
}

/// Run `function` for the engine, its values named as `head` names them.
pub(super) fn run(
    w: &mut Writer,
    (program, names, needs): Given<'_>,
    function: &Function,
    (params, results): (&[Crossed], &[Crossed]),
    [from, to]: [Edge; 2],
) -> Result<(), Refusal> {
    w.require(Need::Support);
    w.require(Need::Functions);
    let site = function.site.number().to_string();
    let at = |edge| Cross {
        names,
        edge,
        site: &site,
    };
    let (entering, cross) = (at(from), at(to));
    let own = function.owner.map(|class| itself(program, class));
    let skip = usize::from(own.is_some());
    let given = function.params.iter().skip(skip).zip(params);
    let each =
        given.map(|(id, (ty, passing))| entering.taken((ty, *passing), &local(function, *id)));
    let args: Vec<String> = own.map(String::from).into_iter().chain(each).collect();
    let call = [
        "functions::",
        &names.of(function),
        "(",
        &args.join(", "),
        ")",
    ]
    .concat();
    let ran = match results {
        [] if matches!(function.remote, Some((_, Some(_)))) => {
            super::remote::guarded((program, names), function, (&args, &site))?
        }
        [] => call,
        [(ty, passing)] => {
            let out = cross.value((ty, *passing), "value");
            ["{ let value = ", &call, "?; Ok(", &out, ") }"].concat()
        }
        many => {
            let values: Vec<String> = (0..many.len())
                .map(|at| ["r", &at.to_string()].concat())
                .collect();
            let each = many.iter().zip(&values);
            let items: Vec<String> = each
                .map(|((ty, _), name)| ["&", &cross.value((ty, Passing::Variant), name)].concat())
                .collect();
            let names = values.join(", ");
            let out = ["Ok(varray![", &items.join(", "), "]) }"].concat();
            ["{ let (", &names, ") = ", &call, "?; ", &out].concat()
        }
    };
    w.line("support::clear_fault();");
    // Depth and room for the body's frame are asked before it is entered, and
    // what the engine hands in is checked before the body sees it.
    let need = needs.of(names, function)?.to_string();
    let probe = ["let done = support::probe(", &need, ", ", &site, ")"].concat();
    w.site_line(
        function.site,
        &[&probe, ".and_then(|()| ", &ran, ");"].concat(),
    );
    w.open("match done {");
    if results.is_empty() {
        w.line("Ok(()) => support::clear_fault(),");
    } else {
        w.open("Ok(out) => {");
        w.line("support::clear_fault();");
        w.line("out");
        w.close("}");
    }
    w.open("Err(fault) => {");
    w.line("support::report(fault);");
    match results {
        [] => {}
        [(ty, passing)] => w.line(cross.absent((ty, *passing))),
        _ => w.line("VarArray::new()"),
    }
    w.close("}");
    w.close("}");
    Ok(())
}

/// The instance a method runs for, as its body takes it: the object, and how
/// the program refers to it.
pub(super) fn itself(program: &Program, class: crate::ir::Qual) -> &'static str {
    match program.class(class).map(|class| class.holding) {
        Some(Holding::Counted) => "&this, crate::support::Held::of(&this)",
        _ => "&this, crate::support::Ref::of(&this)",
    }
}
