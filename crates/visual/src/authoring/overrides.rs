//! Functions that replace an inherited one: what may be replaced, by what,
//! and writing the function that does it in one step.

use super::plan::Draft;
use super::{Authoring, StructureError};
use crate::catalog::Offer;
use crate::document::NamedGraph;
use crate::graph::{
    Counters, Given, GraphData, GraphError, Kind, NodeRecord, Position, Properties, SymbolId,
};
use crate::semantic::{Function, Port, Purity, Shape, Symbols, TakenPort, Visibility, unqualified};

/// The inherited function a class is to have its own of.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Inherited {
    /// One the document can already name.
    Known(SymbolId),
    /// One of the engine, taken in the same step.
    Offered(Box<Offer>),
}

/// What a function takes and gives.
struct Signature {
    purity: Purity,
    inputs: Vec<Port>,
    outputs: Vec<Port>,
}

impl Symbols {
    /// Whether `target` is a function `function` may replace: declared here or
    /// taken from an imported class or from the engine, inherited from a
    /// strict ancestor of its class, and not private.
    pub(super) fn may_override(&self, function: &Function, target: SymbolId) -> bool {
        let class = function.runs_for();
        class.is_some_and(|class| self.offers_override(class, target))
    }

    /// Whether two functions are as pure and take and give the same types.
    pub(super) fn alike(&self, one: SymbolId, other: SymbolId) -> bool {
        let types = |ports: &[Port]| ports.iter().map(Port::ty).collect::<Vec<_>>();
        let said = |id| {
            let held = self.signature(id)?;
            Some((held.purity, types(&held.inputs), types(&held.outputs)))
        };
        said(one).is_some_and(|held| Some(held) == said(other))
    }

    fn offers_override(&self, class: SymbolId, target: SymbolId) -> bool {
        let native = self.native_member(target);
        if native.is_some_and(|(_, member)| !member.is_overridable()) {
            return false;
        }
        let Some((owner, visibility)) = self.membership(target) else {
            return false;
        };
        self.purity(target)
            .is_some_and(|held| held != Purity::Waits)
            && self.instance_of(Kind::Call(target)).is_some()
            && class != owner
            && !self.is_interface(owner)
            && self.inherits(class, owner)
            && visibility != Visibility::Private
    }

    /// Whether `function` takes and returns the same types in the same order
    /// as `target`, a function declared here or taken, and is as pure.
    pub(super) fn same_signature(&self, function: &Function, target: SymbolId) -> bool {
        let same = |own: &[Port], theirs: &[Port]| {
            own.iter().map(Port::ty).eq(theirs.iter().map(Port::ty))
        };
        self.signature(target).is_some_and(|held| {
            function.purity == held.purity
                && same(&function.inputs, &held.inputs)
                && same(&function.outputs, &held.outputs)
        })
    }

    fn signature(&self, target: SymbolId) -> Option<Signature> {
        if let Some(local) = self.function(target) {
            return Some(Signature {
                purity: local.purity,
                inputs: local.inputs.clone(),
                outputs: local.outputs.clone(),
            });
        }
        let (_, shape) = self.shape(target)?;
        let Shape::Function {
            purity,
            inputs,
            outputs,
        } = shape
        else {
            return None;
        };
        let ports = |taken: &[TakenPort]| taken.iter().map(|taken| taken.port.clone()).collect();
        Some(Signature {
            purity: *purity,
            inputs: ports(inputs),
            outputs: ports(outputs),
        })
    }
}

/// Drop every override whose target is gone or no longer inherited. Returns
/// how many were dropped.
pub(super) fn release_overrides(symbols: &mut Symbols) -> usize {
    let stale: Vec<SymbolId> = symbols
        .functions
        .iter()
        .filter(|function| {
            let target = function.overrides;
            target.is_some_and(|target| !symbols.may_override(function, target))
        })
        .map(|function| function.id)
        .collect();
    for function in &mut symbols.functions {
        if stale.contains(&function.id) {
            function.overrides = None;
        }
    }
    stale.len()
}

impl Authoring {
    /// The name, without its class, of a function the document can name.
    pub(super) fn plain_name<'s>(&'s self, symbols: &'s Symbols, id: SymbolId) -> Option<&'s str> {
        match symbols.function(id) {
            Some(local) => self.name(local.graph).map(unqualified),
            None => symbols.shape(id).map(|([_, name], _)| name),
        }
    }

    pub(super) fn set_override(
        &self,
        function: SymbolId,
        target: Option<SymbolId>,
    ) -> Result<Draft, StructureError> {
        let symbols = &self.symbols;
        let current = symbols
            .function(function)
            .ok_or(StructureError::MissingSymbol)?;
        if current.overrides == target {
            return Err(GraphError::NoChange.into());
        }
        if let Some(target) = target {
            let inherited = self.plain_name(symbols, target);
            let own = self.plain_name(symbols, function);
            if !symbols.may_override(current, target)
                || own != Some(inherited.ok_or(StructureError::MissingSymbol)?)
                || !symbols.same_signature(current, target)
            {
                return Err(StructureError::IncompatibleOverride);
            }
        }
        let mut draft = self.draft();
        for item in &mut draft.symbols.functions {
            if item.id == function {
                item.overrides = target;
                // What it replaces says who else may.
                item.settle();
            }
        }
        draft.outcome.symbol = Some(function);
        Ok(draft)
    }

    /// Give `class` a function of its own in place of the one it inherits,
    /// with the same name and signature.
    pub(super) fn override_inherited(
        &self,
        class: SymbolId,
        inherited: &Inherited,
    ) -> Result<Draft, StructureError> {
        let mut draft = self.draft();
        let target = match inherited {
            Inherited::Known(id) => *id,
            Inherited::Offered(offer) => draft.take(offer)?,
        };
        let held = &draft.symbols;
        if !held.offers_override(class, target) {
            return Err(StructureError::IncompatibleOverride);
        }
        let mut own = held.functions.iter();
        if own.any(|function| function.owner == Some(class) && function.overrides == Some(target)) {
            return Err(GraphError::NoChange.into());
        }
        self.give(&mut draft, class, target, Some(target))?;
        Ok(draft)
    }

    /// Declare a function of `class` with the name and the signature of
    /// `target`, which it replaces where `overrides` says so.
    pub(super) fn give(
        &self,
        draft: &mut Draft,
        class: SymbolId,
        target: SymbolId,
        overrides: Option<SymbolId>,
    ) -> Result<(), StructureError> {
        let held = &draft.symbols;
        let owner = held.class(class).ok_or(StructureError::MissingSymbol)?;
        let name = self.plain_name(held, target);
        let name = name.ok_or(StructureError::MissingSymbol)?;
        let name = [&owner.name, ".", name].concat();
        let signature = held.signature(target);
        let mut signature = signature.ok_or(StructureError::IncompatibleOverride)?;
        let ports = signature.inputs.iter_mut().chain(&mut signature.outputs);
        for port in ports {
            port.id = draft.allocate()?;
        }
        let returns = !signature.outputs.is_empty();
        let id = draft.allocate()?;
        let graph = draft.allocate_graph()?;
        draft.symbols.functions.push(Function {
            inputs: signature.inputs,
            outputs: signature.outputs,
            owner: Some(class),
            overrides,
            purity: signature.purity,
            ..Function::new(id, graph)
        });
        let mut nodes = Vec::from([placed(0, Kind::Entry(id), 80)]);
        if returns {
            nodes.push(placed(1, Kind::Return(id), 520));
        }
        let body = NamedGraph {
            id: graph,
            name: name.into(),
            data: GraphData {
                counters: Counters {
                    nodes: if returns { 2 } else { 1 },
                    edges: 0,
                    frames: 0,
                },
                nodes,
                ..GraphData::default()
            },
        };
        draft.insert.push((self.slots.len(), body));
        draft.outcome.symbol = Some(id);
        draft.outcome.graph = Some(graph);
        Ok(())
    }

    /// Give `own` the inputs, outputs and purity `stated` now has. A port keeps
    /// its identity by its name, so what is wired to it stays.
    pub(super) fn conform(
        draft: &mut Draft,
        own: SymbolId,
        stated: SymbolId,
    ) -> Result<(), StructureError> {
        let signature = draft.symbols.signature(stated);
        let mut signature = signature.ok_or(StructureError::IncompatibleOverride)?;
        let current = draft.symbols.function(own);
        let current = current.ok_or(StructureError::MissingSymbol)?;
        let inputs = (&mut signature.inputs, current.inputs.clone());
        let outputs = (&mut signature.outputs, current.outputs.clone());
        for (ports, before) in [inputs, outputs] {
            for port in ports {
                port.id = match before.iter().find(|held| held.name == port.name) {
                    Some(held) => held.id,
                    None => draft.allocate()?,
                };
            }
        }
        let mut functions = draft.symbols.functions.iter_mut();
        let function = functions.find(|held| held.id == own);
        let function = function.ok_or(StructureError::MissingSymbol)?;
        function.inputs = signature.inputs;
        function.outputs = signature.outputs;
        function.purity = signature.purity;
        Ok(())
    }

    /// The functions that `function` could be declared to override, each with
    /// the name it is offered under.
    pub fn override_targets(&self, function: SymbolId) -> Vec<(SymbolId, String)> {
        let symbols = &self.symbols;
        let Some(function) = symbols.function(function) else {
            return Vec::new();
        };
        let local = symbols.functions.iter().filter_map(|candidate| {
            Some((candidate.id, String::from(self.name(candidate.graph)?)))
        });
        let of = |owner: &str, name: &str| [owner, ".", name].concat();
        let taken = symbols.imports.iter().flat_map(|import| {
            let members = import.members.iter();
            members.map(|member| (member.id, of(&import.name, &member.name)))
        });
        let native = symbols.natives.iter().flat_map(|native| {
            let members = native.members.iter();
            members.map(|member| (member.id, of(&native.name, &member.name)))
        });
        let offered = local.chain(taken).chain(native);
        offered
            .filter(|(id, _)| symbols.may_override(function, *id))
            .collect()
    }
}

fn placed(id: usize, kind: Kind, x: i32) -> NodeRecord {
    NodeRecord {
        id,
        kind,
        title: None,
        position: Position::new(x, 120),
        properties: Properties::default(),
        trigger: None,
        literal: None,
        given: Given::default(),
    }
}
