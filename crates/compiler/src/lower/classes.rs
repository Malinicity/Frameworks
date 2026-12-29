//! Classes: their members, with the value each starts with, and their signals.

use super::consts::{constant, unfound};
use super::doc::Doc;
use super::family::Family;
use crate::input::Input;
use crate::ir::{Class, Member, Qual, Shown, Signal};
use crate::origin::{Origin, Sites};
use crate::refusal::{Reason, Refusal, Unsupported};
use visual::graph::SymbolId;
use visual::semantic::{Class as Declared, ClassSort, Dispatch, Exported, Scope, unqualified};

/// The accessors are the ones the class runs, which it may have replaced.
fn shown(export: &Exported, runs: impl Fn(SymbolId) -> Qual) -> Shown {
    let text = |held: &Option<Box<str>>| held.as_deref().map(String::from);
    Shown {
        name: String::from(&*export.name),
        hint: export.hint.clone(),
        group: text(&export.group),
        subgroup: text(&export.subgroup),
        get: export.accessors.get.map(&runs),
        set: export.accessors.set.map(&runs),
    }
}

/// What `declared` shows under a name the engine class it extends already has.
pub(super) fn taken(
    doc: &Doc<'_>,
    declared: &Declared,
    class: &Class,
    input: &Input<'_>,
) -> Option<SymbolId> {
    let base = class.engine.first().map_or("Node", String::as_str);
    let symbols = doc.symbols();
    let shown = symbols.exports(declared.id);
    let shown = shown.map(|(held, export)| (held.id, &*export.name));
    let signals = symbols.signals.iter();
    let signals = signals.filter(|held| held.owner == Some(declared.id));
    let signals = signals.map(|held| (held.id, &*held.name));
    let functions = symbols.functions.iter();
    let functions = functions
        .filter(|held| held.owner == Some(declared.id) && held.overrides.is_none())
        .filter_map(|held| Some((held.id, unqualified(doc.authoring.name(held.graph)?))));
    let mut all = shown.chain(signals).chain(functions);
    let found = all.find(|(_, name)| input.is_of_base(base, name));
    found.map(|(id, _)| id)
}

/// Refuse every function of `declared` still left open to scripts, which
/// nothing runs: the mark has to be turned off.
fn admit_dispatch(doc: &Doc<'_>, declared: &Declared) -> Result<(), Refusal> {
    let functions = doc.symbols().functions.iter();
    let own = functions.filter(|held| held.owner == Some(declared.id));
    let marked = own.filter(|held| held.dispatch == Dispatch::Scripts);
    let mut at = marked.map(|held| Origin::declaration(doc.authoring.id(), held.id));
    let Some(first) = at.next() else {
        return Ok(());
    };
    let why = Reason::Unsupported(Unsupported::ScriptDispatch);
    Err(Refusal::at(why, first).and(at))
}

/// `declared` whole: what it inherits first, then what it declares.
pub(super) fn lower(
    family: &Family<'_>,
    (doc, declared): (&Doc<'_>, &Declared),
    sites: &mut Sites,
) -> Result<Class, Refusal> {
    admit_dispatch(doc, declared)?;
    let id = doc.qual(declared.id);
    let origin = Origin::declaration(doc.authoring.id(), declared.id);
    let mut lineage = family.lineage(id);
    lineage.reverse();
    let (mut members, mut signals) = (Vec::new(), Vec::new());
    let mut timelines = Vec::new();
    for step in lineage {
        let kin = family.kin(step).ok_or(UNKNOWN)?;
        own_members(family, id, (&kin.doc, kin.declared), &mut members)?;
        own_signals((&kin.doc, kin.declared), &mut signals)?;
        timelines.extend(super::contents::timelines((&kin.doc, kin.declared), sites)?);
    }
    let root = family.root(id).ok_or(UNKNOWN)?;
    let (symbols, last) = (root.doc.symbols(), root.declared.id);
    let engine = symbols.engine_lineage(last).into_iter();
    Ok(Class {
        id,
        name: String::from(&*declared.name),
        base: family.base(id),
        is_abstract: declared.sort != ClassSort::Concrete,
        is_interface: declared.sort == ClassSort::Interface,
        implements: family.interfaces(id),
        among: family.among(id).to_vec(),
        engine: engine.map(String::from).collect(),
        required: symbols.required_methods(last).to_vec(),
        holding: symbols.holding(last),
        members,
        signals,
        timelines,
        widget: None,
        machine: None,
        site: sites.intern(origin),
    })
}

const UNKNOWN: Refusal = Refusal::internal("a class that is gone");

/// Add what `declared` gives the class `whole`: its own variables, and other
/// beginnings for some of those it inherits.
fn own_members(
    family: &Family<'_>,
    whole: Qual,
    (doc, declared): (&Doc<'_>, &Declared),
    members: &mut Vec<Member>,
) -> Result<(), Refusal> {
    let symbols = doc.symbols();
    let owned = symbols.variables.iter();
    for variable in owned.filter(|held| held.scope == Scope::Class(declared.id)) {
        members.push(Member {
            id: doc.qual(variable.id),
            name: String::from(&*variable.name),
            ty: doc.ty(variable.ty()),
            // A private variable may leave what has no default unsaid.
            init: constant(doc, &unfound(doc, &variable.default))?,
            shown: variable.export.as_deref().map(|export| {
                let runs = |id| family.runs(whole, doc.qual(id));
                shown(export, runs)
            }),
        });
    }
    for (inherited, value) in &declared.defaults {
        let id = doc.member(*inherited);
        let found = members.iter_mut().find(|held| held.id == id);
        let found = found.ok_or(Refusal::internal("a default for nothing inherited"))?;
        found.init = constant(doc, value)?;
    }
    Ok(())
}

fn own_signals(
    (doc, declared): (&Doc<'_>, &Declared),
    signals: &mut Vec<Signal>,
) -> Result<(), Refusal> {
    let owned = doc.symbols().signals.iter();
    for signal in owned.filter(|held| held.owner == Some(declared.id)) {
        let mut params = Vec::new();
        for port in &signal.parameters {
            if !visual::semantic::carried(port.ty()) {
                let origin = Origin::declaration(doc.authoring.id(), signal.id);
                return Err(Refusal::at(
                    Reason::Unsupported(Unsupported::SignalParameter),
                    origin,
                ));
            }
            params.push((String::from(&*port.name), doc.ty(port.ty())));
        }
        signals.push(Signal {
            id: doc.qual(signal.id),
            name: String::from(&*signal.name),
            params,
        });
    }
    Ok(())
}
