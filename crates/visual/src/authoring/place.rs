//! Using what a scene or a resource of the project holds: the nodes it takes,
//! and a class for what the scene is, each as one step.

use super::plan::Draft;
use super::{Authoring, StructureError};
use crate::catalog::Offer;
use crate::document::{DocumentId, GraphId};
use crate::graph::{
    Builtin, DataType, Kind, Literal, NodeTemplate, Parts, Pin, Position, Rewrite, Service,
    SymbolId, Wire,
};
use crate::semantic::{Class, Import, SymbolError, valid_identifier};

/// How far the node that uses a value is from the value.
const APART: i32 = 240;

/// Where a class is declared.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Whose {
    /// The document declares or knows it.
    Known(SymbolId),
    /// The engine offers it.
    Engine(Box<Offer>),
    /// Another document declares it.
    Elsewhere {
        document: DocumentId,
        symbol: SymbolId,
        name: Box<str>,
    },
}

/// Something of the project that an author chose.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Asset {
    /// A node of the scene the class is used in, by its path.
    Node(Box<str>),
    /// A scene or a resource, by its identity and where it is.
    Stored { uid: Box<str>, path: Box<str> },
}

/// Something of the project, for a graph to use.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Placing {
    pub asset: Asset,
    /// The class of the node, of the root of the scene or of the resource.
    pub class: Whose,
    pub graph: GraphId,
    pub position: Position,
}

impl Draft {
    fn class_of(&mut self, whose: &Whose) -> Result<SymbolId, StructureError> {
        match whose {
            Whose::Known(id) => Ok(*id),
            Whose::Engine(offer) => self.take(offer),
            Whose::Elsewhere {
                document,
                symbol,
                name,
            } => {
                let mut imports = self.symbols.imports.iter();
                let known =
                    imports.find(|held| held.document == *document && held.symbol == Some(*symbol));
                if let Some(known) = known {
                    return Ok(known.id);
                }
                let id = self.allocate()?;
                let import = Import::of(id, name.clone(), *document, Some(*symbol));
                self.symbols.imports.push(import);
                Ok(id)
            }
        }
    }
}

impl Authoring {
    pub(super) fn place_asset(&self, wanted: &Placing) -> Result<Draft, StructureError> {
        let mut draft = self.draft();
        let class = draft.class_of(&wanted.class)?;
        let (value, user) = match &wanted.asset {
            Asset::Node(path) => (
                Literal::Builtin(Builtin::NodePath, Parts::Text(path.clone())),
                Some(Kind::Service(Service::Find, Some(class))),
            ),
            Asset::Stored { uid, path } => (
                Literal::Stored {
                    of: class,
                    uid: uid.clone(),
                    path: path.clone(),
                },
                None,
            ),
        };
        let ty = match &wanted.asset {
            Asset::Node(_) => DataType::Builtin(Builtin::NodePath),
            Asset::Stored { .. } => DataType::Stored(class),
        };
        let mut rewrite = Rewrite::default();
        let mut add = |kind: Kind, position: Position, literal: Option<Literal>| {
            let contract = draft.symbols.contract(kind, |id| self.name(id));
            let contract = contract.ok_or(StructureError::Unavailable)?;
            draft.symbols.visible(kind, wanted.graph)?;
            let template = NodeTemplate::resolved(kind, position, contract);
            rewrite.insert.push(match literal {
                Some(literal) => template.holding(literal),
                None => template,
            });
            Ok::<_, StructureError>(())
        };
        add(Kind::Literal(ty), wanted.position, Some(value))?;
        if let Some(kind) = user {
            let at = wanted.position;
            let position = Position::new(at.x().saturating_add(APART), at.y());
            add(kind, position, None)?;
            let ends = (
                Wire::Inserted(0, Pin::Value),
                Wire::Inserted(1, Pin::Slot(0)),
            );
            rewrite.connect.push(ends);
        }
        draft.rewrites.push((wanted.graph, rewrite));
        draft.outcome.graph = Some(wanted.graph);
        Ok(draft)
    }

    /// A class named after what it is for, extending `base`.
    pub(super) fn derive_class(&self, name: &str, base: &Whose) -> Result<Draft, StructureError> {
        if !valid_identifier(name) {
            return Err(SymbolError::InvalidName.into());
        }
        let mut draft = self.draft();
        let base = draft.class_of(base)?;
        let id = draft.allocate()?;
        let mut class = Class::new(id, self.free_symbol_name(name));
        class.base = Some(base);
        draft.symbols.classes.push(class);
        draft.outcome.symbol = Some(id);
        Ok(draft)
    }
}
