//! Findings about declarations themselves and about macro bodies.

use super::{Code, Diagnostic};
use crate::authoring::{Authoring, ImportedClass};
use crate::document::{DocumentId, GraphId};
use crate::graph::{DataType, Flow, Kind, Pin, SymbolId, ValueType};
use crate::semantic::{Carries, ClassSort, Holding, Purity, Scope, Symbols};

/// What a node of `kind` puts in its place: a macro, or a function that waits.
fn placed(document: &Authoring, kind: Kind) -> Option<SymbolId> {
    match kind {
        Kind::Expand(used) => Some(used),
        Kind::Call(id) if document.symbols.waits(id) => Some(id),
        _ => None,
    }
}

fn body_of(document: &Authoring, id: SymbolId) -> Option<GraphId> {
    let symbols = &document.symbols;
    match symbols.expansion(id) {
        Some(item) => Some(item.graph),
        None => symbols.function(id).map(|held| held.graph),
    }
}

/// The classes a value of `ty` keeps alive by holding it.
fn kept(symbols: &Symbols, ty: DataType) -> Vec<SymbolId> {
    let mut next = Vec::from([ty]);
    let mut found = Vec::new();
    while let Some(ty) = next.pop() {
        match ty {
            DataType::Object(class) if symbols.holding(class) == Holding::Counted => {
                found.push(class);
            }
            DataType::List(of) | DataType::Map(_, of) => next.push(of.ty()),
            DataType::Struct(id) => {
                let fields = symbols.structures.iter().filter(|held| held.id == id);
                next.extend(fields.flat_map(|held| &held.fields).map(|field| field.ty()));
            }
            _ => {}
        }
    }
    found
}

/// Whether what an instance of `from` keeps alive can keep one of `owner`.
fn leads_back(symbols: &Symbols, from: SymbolId, owner: SymbolId) -> bool {
    let mut seen = Vec::from([from]);
    let mut next = 0;
    while let Some(class) = seen.get(next).copied() {
        next += 1;
        if symbols.inherits(owner, class) {
            return true;
        }
        for variable in &symbols.variables {
            let Scope::Class(declaring) = variable.scope else {
                continue;
            };
            if !symbols.inherits(class, declaring) {
                continue;
            }
            for held in kept(symbols, variable.ty()) {
                if !seen.contains(&held) {
                    seen.push(held);
                }
            }
        }
    }
    false
}

/// Whether a use of `used` expands, directly or through other macros, into a
/// use of `target`.
pub(in crate::authoring) fn expands(
    document: &Authoring,
    used: SymbolId,
    target: SymbolId,
) -> bool {
    let mut seen = Vec::from([used]);
    let mut next = 0;
    while let Some(current) = seen.get(next).copied() {
        if current == target {
            return true;
        }
        next += 1;
        let body = body_of(document, current);
        let Some(session) = body.and_then(|graph| document.session(graph)) else {
            continue;
        };
        for node in session.graph().nodes() {
            if let Some(inner) = placed(document, node.kind())
                && !seen.contains(&inner)
            {
                seen.push(inner);
            }
        }
    }
    false
}

impl Authoring {
    pub(super) fn check_declarations<'a>(
        &self,
        open: &impl Fn(DocumentId) -> Option<&'a Authoring>,
        found: &mut Vec<Diagnostic>,
    ) {
        let Some((first, _)) = self.graphs().next() else {
            return;
        };
        let symbols = &self.symbols;
        let mut report = |code, graph: GraphId, symbol: SymbolId| {
            found.push(Diagnostic {
                code,
                graph,
                node: None,
                pin: None,
                symbol: Some(symbol),
            });
        };
        for variable in &symbols.variables {
            if !symbols.declares_type(variable.ty()) {
                let graph = match variable.scope {
                    Scope::Local(owner) => symbols.function(owner).map(|owner| owner.graph),
                    _ => None,
                };
                report(
                    Code::MissingType,
                    match graph {
                        Some(graph) => graph,
                        None => first,
                    },
                    variable.id,
                );
            }
            if let Scope::Class(owner) = variable.scope
                && symbols.holding(owner) == Holding::Counted
                && kept(symbols, variable.ty())
                    .into_iter()
                    .any(|held| leads_back(symbols, held, owner))
            {
                report(Code::CountedCycle, first, variable.id);
            }
            if !variable.answered_where_read() && !symbols.is_complete(&variable.default) {
                report(Code::MissingValue, first, variable.id);
            }
        }
        for structure in &symbols.structures {
            for field in &structure.fields {
                if !symbols.declares_type(field.ty()) {
                    report(Code::MissingType, first, field.id);
                }
            }
        }
        for (content, table) in symbols
            .contents
            .iter()
            .filter_map(|held| Some((held, held.table()?)))
        {
            if symbols.structure(table.of).is_none() {
                report(Code::MissingType, first, content.id);
            } else if !content.values().all(|row| symbols.is_complete(row)) {
                report(Code::MissingValue, first, content.id);
            }
        }
        for signal in &symbols.signals {
            for port in &signal.parameters {
                if !symbols.declares_type(port.ty()) {
                    report(Code::MissingType, first, port.id);
                }
            }
        }
        for function in &symbols.functions {
            for port in function.inputs.iter().chain(&function.outputs) {
                if !symbols.declares_type(port.ty()) {
                    report(Code::MissingType, function.graph, port.id);
                }
            }
            if !symbols.is_askable(function) {
                report(Code::UnsuitedRemote, function.graph, function.id);
            }
            let target = function.overrides;
            if target.is_some_and(|target| !symbols.same_signature(function, target)) {
                report(Code::IncompatibleOverride, function.graph, function.id);
            }
        }
        for class in &symbols.classes {
            // One that is only inherited from leaves them to its heirs.
            let built = class.sort == ClassSort::Concrete;
            if built && symbols.missing_methods(class.id).next().is_some() {
                report(Code::MissingMethod, first, class.id);
            }
            let lacks = self.owed(class.id).iter().any(|(_, held)| held.is_none());
            let mut had = class.implements.iter();
            if lacks || !had.all(|held| symbols.suits(class.id, *held)) {
                report(Code::UnkeptInterface, first, class.id);
            }
        }
        for class in &symbols.classes {
            for (variable, export) in symbols.exports(class.id) {
                if !symbols.serves(class.id, export.accessors, variable.ty()) {
                    report(Code::UnservedProperty, first, variable.id);
                }
            }
        }
        for import in &symbols.imports {
            match self.imported_class(import.id, open) {
                Some(
                    ImportedClass::Unavailable
                    | ImportedClass::Resolved {
                        complete: false, ..
                    },
                ) => report(Code::UnavailableImport, first, import.id),
                Some(ImportedClass::Missing) => report(Code::MissingImport, first, import.id),
                Some(ImportedClass::Resolved { .. }) => {
                    let fresh = self.interface_of(import.id, open);
                    if fresh.is_some_and(|fresh| fresh.outdates(import)) {
                        report(Code::StaleImport, first, import.id);
                    }
                }
                None => {}
            }
        }
        for (code, id) in self.outdated(open) {
            report(code, first, id);
        }
        for item in &symbols.macros {
            let Some(session) = self.session(item.graph) else {
                continue;
            };
            let graph = session.graph();
            let exits = graph.nodes().filter(|n| n.kind() == Kind::Outputs(item.id));
            let mut any = false;
            for node in exits {
                any = true;
                for spec in node.inputs() {
                    let data = spec.ty != ValueType::Execution;
                    if data && !super::answers(node, spec.pin) {
                        found.push(unconnected(item.graph, node.id(), spec.pin, item.id));
                    }
                }
            }
            let produces = item.outputs.iter();
            let produces = produces
                .into_iter()
                .any(|t| t.carries != Carries::Execution);
            if produces && !any {
                found.push(Diagnostic {
                    code: Code::MissingOutputs,
                    graph: item.graph,
                    node: None,
                    pin: None,
                    symbol: Some(item.id),
                });
            }
        }
        let macros = symbols.macros.iter().map(|item| (item.id, item.graph));
        let functions = symbols.functions.iter();
        let functions = functions.filter(|held| held.purity == Purity::Waits);
        for (id, graph) in macros.chain(functions.map(|held| (held.id, held.graph))) {
            let nodes = self.session(graph).into_iter();
            for node in nodes.flat_map(|held| held.graph().nodes()) {
                if let Some(used) = placed(self, node.kind())
                    && expands(self, used, id)
                {
                    found.push(Diagnostic {
                        code: Code::RecursiveMacro,
                        graph,
                        node: Some(node.id()),
                        pin: None,
                        symbol: Some(used),
                    });
                }
            }
        }
    }
}

impl Authoring {
    /// The types and macros of other documents that are no longer what this
    /// one holds, or whose documents `open` cannot supply.
    fn outdated<'a>(
        &self,
        open: &impl Fn(DocumentId) -> Option<&'a Authoring>,
    ) -> Vec<(Code, SymbolId)> {
        let symbols = &self.symbols;
        let structures = symbols
            .structures
            .iter()
            .map(|item| (item.id, &item.source));
        let enumerations = symbols.enumerations.iter();
        let enumerations = enumerations.map(|item| (item.id, &item.source));
        let macros = symbols.macros.iter().map(|item| (item.id, &item.source));
        let held = structures.chain(enumerations).chain(macros);
        let mut found = Vec::new();
        for (id, source) in held {
            let Some(origin) = source.origin() else {
                continue;
            };
            let Some(source) = open(origin.document) else {
                found.push((Code::UnavailableImport, id));
                continue;
            };
            if !source.symbols.declares(origin.symbol) {
                found.push((Code::MissingImport, id));
                continue;
            }
            // Taking it again says whether anything would change.
            let again = source.lend(&[origin.symbol]);
            if again.is_ok_and(|loans| self.borrow(&loans).is_ok()) {
                found.push((Code::StaleImport, id));
            }
        }
        found
    }
}

fn unconnected(
    graph: GraphId,
    node: crate::graph::NodeId,
    pin: Pin,
    symbol: SymbolId,
) -> Diagnostic {
    Diagnostic {
        code: Code::UnconnectedTunnel,
        graph,
        node: Some(node),
        pin: Some(pin),
        symbol: Some(symbol),
    }
}

/// Whether a node of `kind` is one that `direct` answers for, or a use of a
/// macro that holds one, however deep.
fn reaches_one(document: &Authoring, kind: Kind, direct: impl Fn(Kind) -> bool) -> bool {
    let Kind::Expand(used) = kind else {
        return direct(kind);
    };
    let mut seen = Vec::from([used]);
    let mut next = 0;
    while let Some(current) = seen.get(next).copied() {
        next += 1;
        let body = document.symbols.expansion(current);
        let Some(session) = body.and_then(|item| document.session(item.graph)) else {
            continue;
        };
        for node in session.graph().nodes() {
            match node.kind() {
                Kind::Expand(inner) if !seen.contains(&inner) => seen.push(inner),
                Kind::Expand(_) => {}
                held if direct(held) => return true,
                _ => {}
            }
        }
    }
    false
}

/// Whether running a node of `kind` suspends the activation it runs in.
pub(in crate::authoring) fn suspends(document: &Authoring, kind: Kind) -> bool {
    reaches_one(document, kind, |held| {
        matches!(held, Kind::Call(id) if document.symbols.waits(id))
            || matches!(
                held,
                Kind::Delay | Kind::Await(_) | Kind::Flow(Flow::Retrigger)
            )
            || matches!(held, Kind::Service(service, _) if service.waits())
    })
}

/// Whether running a node of `kind` can change something other than a local
/// of the function it runs in.
pub(in crate::authoring) fn changes(document: &Authoring, kind: Kind) -> bool {
    let symbols = &document.symbols;
    reaches_one(document, kind, |held| match held {
        Kind::SetHealth
        | Kind::Print
        | Kind::Death
        | Kind::Delay
        | Kind::CancelWaits
        | Kind::Await(_)
        | Kind::Emit(_)
        | Kind::Send(..)
        | Kind::Timeline(_)
        | Kind::Flow(Flow::Retrigger) => true,
        Kind::Flow(flow) => flow.keeps(),
        Kind::Listen(link) => link.runs(),
        Kind::Service(service, _) => service.changes(),
        Kind::Set(id) => {
            let variable = symbols.variable(id);
            variable.is_none_or(|found| !matches!(found.scope, Scope::Local(_)))
        }
        Kind::Call(id) | Kind::Parent(id) => {
            let purity = symbols.purity(id);
            purity.is_some_and(|held| held != Purity::Pure)
        }
        _ => false,
    })
}
