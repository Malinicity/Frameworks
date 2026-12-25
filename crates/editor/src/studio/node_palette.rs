//! Every node that can be added to a graph, from one source: the Palette, the
//! menu of a wire and the machine interface list these.

mod collections;
mod objects;

use collections::{collection_types, made};
use visual::authoring::Authoring;
use visual::document::GraphId;
use visual::graph::{
    Builtin, DataType, Flow, Kind, Listen, Operation, Operator, Several, SymbolId,
};
use visual::semantic::{Access, Native, NativeSort, Scope, Shape, Symbols, Variable};

pub(in crate::studio) fn labelled(first: &str, second: &str) -> String {
    let mut label = String::with_capacity(first.len() + second.len());
    label.push_str(first);
    label.push_str(second);
    label
}

/// Whether instances of it are objects a graph may hold.
pub(in crate::studio) const fn is_object(native: &Native) -> bool {
    matches!(native.sort, NativeSort::Class | NativeSort::Script { .. })
}

/// The function whose body `graph` is part of.
pub(in crate::studio) fn owner(symbols: &Symbols, graph: GraphId) -> Option<SymbolId> {
    Some(symbols.function_of(symbols.home(graph))?.id)
}

/// Variables that `graph` can use: members, then its locals.
pub(in crate::studio) fn visible_variables(
    symbols: &Symbols,
    graph: GraphId,
) -> impl Iterator<Item = &Variable> {
    let owner = owner(symbols, graph);
    let visible = move |variable: &&Variable| match variable.scope {
        Scope::Member => true,
        Scope::Local(function) => Some(function) == owner,
        Scope::Class(_) => symbols.accessible(variable.id, graph),
    };
    symbols.variables.iter().filter(visible)
}

/// The nodes of the language, which every graph has.
pub(crate) fn plain() -> impl Iterator<Item = Kind> {
    Kind::OFFERED.into_iter().chain(Kind::GENERAL)
}

/// Every node the editor offers for `graph`, with its name: those of the
/// language, those of what the document declares and those of the values of
/// the engine. What a graph does not see is not left out here.
pub(crate) fn palette(authoring: &Authoring, graph: GraphId) -> Vec<(String, Kind)> {
    let language = plain().map(|kind| (String::from(kind.contract().title()), kind));
    let values = values(authoring.symbols());
    let kinds = language.chain(declared(authoring, graph)).chain(values);
    kinds.collect()
}

/// The nodes that come from what the document declares and takes.
pub(crate) fn declared(authoring: &Authoring, graph: GraphId) -> Vec<(String, Kind)> {
    let symbols = authoring.symbols();
    let flows = Flow::OFFERED.into_iter().map(Kind::Flow);
    let mut kinds = titled(symbols, flows);
    for variable in visible_variables(symbols, graph) {
        kinds.push((labelled("Get ", &variable.name), Kind::Get(variable.id)));
        if variable.access != Access::ReadOnly && variable.scope != Scope::Member {
            kinds.push((labelled("Set ", &variable.name), Kind::Set(variable.id)));
        }
    }
    for function in &symbols.functions {
        let Some(name) = authoring.name(function.graph) else {
            continue;
        };
        kinds.push((labelled("Call ", name), Kind::Call(function.id)));
        kinds.push((labelled("Return from ", name), Kind::Return(function.id)));
    }
    kinds.extend(objects::kinds(authoring, graph));
    for item in &symbols.structures {
        kinds.push((labelled("Make ", &item.name), Kind::Make(item.id)));
        kinds.push((labelled("Break ", &item.name), Kind::Break(item.id)));
        for field in &item.fields {
            let mut path = labelled(&item.name, ".");
            path.push_str(&field.name);
            kinds.push((labelled("Get ", &path), Kind::Field(field.id)));
            kinds.push((labelled("With ", &path), Kind::With(field.id)));
        }
    }
    let contents = symbols.contents.iter();
    let contents = contents.flat_map(|held| match held.table() {
        Some(_) => [Some(Kind::Row(held.id)), Some(Kind::Rows(held.id))],
        None => [Some(Kind::Timeline(held.id)), None],
    });
    kinds.extend(titled(symbols, contents.flatten()));
    for item in &symbols.enumerations {
        kinds.push((labelled("Switch on ", &item.name), Kind::Switch(item.id)));
        kinds.push((labelled("Equal ", &item.name), Kind::Equal(item.id)));
        let value = Kind::Literal(DataType::Enum(item.id));
        kinds.push((labelled(&item.name, " literal"), value));
    }
    for signal in &symbols.signals {
        kinds.push((labelled("Emit ", &signal.name), Kind::Emit(signal.id)));
        kinds.push((labelled("On ", &signal.name), Kind::Handler(signal.id)));
        listening(signal.id, &signal.name, &mut kinds);
    }
    for native in symbols.natives.iter().filter(|held| !held.is_scripting()) {
        for member in &native.members {
            let mut path = labelled(&native.name, ".");
            path.push_str(&member.name);
            used(&member.shape, member.id, &path, &mut kinds);
        }
    }
    for import in &symbols.imports {
        for member in &import.members {
            let mut path = labelled(&import.name, ".");
            path.push_str(&member.name);
            used(&member.shape, member.id, &path, &mut kinds);
        }
    }
    for item in &symbols.macros {
        if let Some(name) = authoring.name(item.graph) {
            kinds.push((labelled("Use ", name), Kind::Expand(item.id)));
        }
        kinds.push((String::from("Inputs"), Kind::Inputs(item.id)));
        kinds.push((String::from("Outputs"), Kind::Outputs(item.id)));
    }
    for ty in collection_types(symbols, made(authoring)) {
        let name = symbols.type_name(ty);
        kinds.push((labelled(&name, " literal"), Kind::Literal(ty)));
        kinds.push((labelled("For Each · ", &name), Kind::Flow(Flow::Each(ty))));
        if let DataType::List(of) = ty {
            let made = Kind::Several(Several::List(of, 2));
            kinds.push((labelled("Make ", &name), made));
        }
        for operation in Operation::ALL.into_iter().filter(|op| op.admits(ty)) {
            let mut label = labelled(operation.label(), " · ");
            label.push_str(&name);
            kinds.push((label, Kind::Collection(operation, ty)));
        }
    }
    kinds
}

/// What can be done with the value types of the engine.
pub(crate) fn values(symbols: &Symbols) -> Vec<(String, Kind)> {
    let mut kinds = Vec::from([
        Kind::Same(DataType::Boolean),
        Kind::Same(DataType::Text),
        Kind::Several(Several::Text(1)),
    ]);
    let text = Operation::ALL.into_iter();
    kinds.extend(text.map(|held| Kind::Collection(held, DataType::Text)));
    let shown = [DataType::Integer, DataType::Float, DataType::Boolean];
    kinds.extend(shown.map(|ty| Kind::Collection(Operation::Show, ty)));
    for of in Builtin::ALL {
        let ty = DataType::Builtin(of);
        kinds.extend([Kind::Literal(ty), Kind::Select(ty), Kind::Same(ty)]);
        kinds.push(Kind::Collection(Operation::Show, ty));
        if !of.components().is_empty() {
            kinds.extend([Kind::Compose(of), Kind::Decompose(of)]);
        }
        let mut operators = Vec::from(Operator::ALL);
        operators.retain(|operator| operator.admits(of));
        kinds.extend(operators.into_iter().map(|held| Kind::Operate(held, of)));
    }
    titled(symbols, kinds.into_iter())
}

/// Each kind with the name its contract gives it.
fn titled(symbols: &Symbols, kinds: impl Iterator<Item = Kind>) -> Vec<(String, Kind)> {
    let titled = kinds.filter_map(|kind| {
        let contract = symbols.contract(kind, |_| None)?;
        Some((String::from(contract.title()), kind))
    });
    titled.collect()
}

/// The nodes that wait for a signal of an object and join it to functions.
fn listening(signal: SymbolId, path: &str, kinds: &mut Vec<(String, Kind)>) {
    kinds.push((labelled("Await ", path), Kind::Await(signal)));
    let verbs = [
        "Connect ",
        "Disconnect ",
        "Disconnect all ",
        "Is connected ",
    ];
    for (verb, link) in verbs.into_iter().zip(Listen::of(signal)) {
        kinds.push((labelled(verb, path), Kind::Listen(link)));
    }
}

/// The nodes that use a member taken from outside the document.
fn used(shape: &Shape, id: SymbolId, path: &str, kinds: &mut Vec<(String, Kind)>) {
    let verbs: &[(&str, Kind)] = match shape {
        Shape::Variable {
            access: Access::ReadOnly,
            ..
        }
        | Shape::Constant(_) => &[("Get ", Kind::Get(id))],
        Shape::Variable { .. } => &[("Get ", Kind::Get(id)), ("Set ", Kind::Set(id))],
        Shape::Function { .. } => &[("Call ", Kind::Call(id))],
        Shape::Signal { .. } => &[("Emit ", Kind::Emit(id)), ("On ", Kind::Handler(id))],
    };
    for (verb, kind) in verbs {
        kinds.push((labelled(verb, path), *kind));
    }
    if matches!(shape, Shape::Signal { .. }) {
        listening(id, path, kinds);
    }
}
