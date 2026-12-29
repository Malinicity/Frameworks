//! What can be done with objects: the frequent jobs of a game, for each class
//! they can be about, and what applies a function or refers to an instance.

use super::is_object;
use visual::authoring::Authoring;
use visual::document::GraphId;
use visual::graph::{About, Audience, DataType, Gather, Kind, Refer, Service, SymbolId};
use visual::semantic::Symbols;

/// Every class the document knows whose instances a graph may hold.
fn classes(symbols: &Symbols) -> Vec<SymbolId> {
    let own = symbols.classes.iter().map(|held| held.id);
    let imports = symbols.imports.iter().filter(|held| held.symbol.is_some());
    let natives = symbols.natives.iter();
    let natives = natives.filter(|held| is_object(held) && !held.is_scripting());
    let every = own.chain(imports.map(|held| held.id));
    every.chain(natives.map(|held| held.id)).collect()
}

/// The jobs a node of `graph` can do.
fn jobs(symbols: &Symbols, graph: GraphId) -> Vec<Kind> {
    let classes = classes(symbols);
    let mut kinds = Vec::new();
    let tools = symbols.settings.tool;
    for service in Service::ALL
        .into_iter()
        .filter(|held| tools || !held.is_tool())
    {
        let about = service.about();
        if matches!(about, About::Nothing | About::Perhaps(_)) {
            kinds.push(Kind::Service(service, None));
        }
        let of = |id| Kind::Service(service, Some(id));
        match about {
            About::Nothing => {}
            About::Structure => kinds.extend(symbols.structures.iter().map(|held| of(held.id))),
            _ => kinds.extend(classes.iter().map(|id| of(*id))),
        }
    }
    kinds.retain(|kind| symbols.visible(*kind, graph).is_ok());
    kinds
}

/// Every function over a list, as a request to others and as a value. The ones a function does not
/// serve for have no contract, so nobody is offered them.
fn applied(symbols: &Symbols) -> impl Iterator<Item = Kind> {
    let own = symbols.functions.iter().map(|held| held.id);
    let imports = symbols.imports.iter();
    let taken = imports.flat_map(|held| held.members.iter().map(|member| member.id));
    own.chain(taken).flat_map(|id| {
        let gathers = Gather::ALL
            .into_iter()
            .map(move |held| Kind::Gather(held, id));
        let sends = Audience::ALL.into_iter().map(move |to| Kind::Send(to, id));
        gathers.chain(sends).chain([Kind::Reference(id)])
    })
}

/// What can be done with an object itself, and with what the function of
/// `graph` replaces.
pub(super) fn kinds(authoring: &Authoring, graph: GraphId) -> Vec<(String, Kind)> {
    let symbols = authoring.symbols();
    let graph = symbols.home(graph);
    let function = symbols.function_of(graph);
    let replaced = function.and_then(|function| function.overrides);
    let itself = symbols.context(graph).map(Refer::Itself);
    let mut kinds: Vec<Kind> = replaced.map(Kind::Parent).into_iter().collect();
    kinds.extend(applied(symbols));
    kinds.extend(itself.map(Kind::Refer));
    kinds.extend(jobs(symbols, graph));
    for class in classes(symbols) {
        kinds.push(Kind::Refer(Refer::Valid(class)));
        // Whether two references are to one object.
        kinds.push(Kind::Same(DataType::Object(class)));
        // Anything narrower connects to the widest class by itself.
        if let Some(of) = symbols.widest(class) {
            kinds.push(Kind::Refer(Refer::Is(of, class)));
            kinds.push(Kind::Refer(Refer::Cast(of, class)));
        }
    }
    let titled = kinds.into_iter().filter_map(|kind| {
        let contract = symbols.contract(kind, |graph| authoring.name(graph))?;
        Some((String::from(contract.title()), kind))
    });
    titled.collect()
}
