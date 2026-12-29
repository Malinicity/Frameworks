//! What the first form that names engine types, classes and members could say.

use super::super::names::wide;
use super::DocumentData;
use crate::graph::{DataType, Kind};
use crate::semantic::{ClassSort, Dispatch, Purity, Receiver};

impl DocumentData {
    /// Whether a type or a value anywhere states what only the newest schema
    /// can.
    pub(super) fn is_current(&self) -> bool {
        let newer = |ty: DataType| ty.mentions(DataType::Float) || ty.is_engine();
        let symbols = &self.symbols;
        let engine = !symbols.natives.is_empty()
            || !symbols.contents.is_empty()
            || !symbols.settings.is_default()
            || symbols
                .enumerations
                .iter()
                .any(|item| !item.source.is_here())
            || symbols.structures.iter().any(|item| !item.source.is_here())
            // The count of a structure's changes is written in the newest form.
            || symbols.structures.iter().any(|item| item.version > 1)
            || symbols.macros.iter().any(|item| !item.source.is_here())
            || symbols.imports.iter().any(|item| item.symbol.is_none())
            || symbols.imports.iter().any(|item| !item.roots.is_empty())
            || symbols.variables.iter().any(|item| item.export.is_some())
            || symbols.functions.iter().any(|item| {
                item.receiver == Receiver::Static
                    || item.dispatch == Dispatch::Scripts
                    || item.purity == Purity::Waits
                    || item.remote.is_some()
            })
            || symbols.imports.iter().any(|item| {
                let mut members = item.members.iter();
                members.any(|member| member.receiver == Receiver::Static || member.remote)
            })
            || symbols
                .imports
                .iter()
                .any(|item| !item.implements.is_empty())
            || symbols
                .classes
                .iter()
                .any(|item| item.sort != ClassSort::Concrete)
            || symbols
                .classes
                .iter()
                .any(|item| !item.implements.is_empty())
            || symbols.classes.iter().any(|item| !item.defaults.is_empty());
        let typed = |kind: Kind| {
            let added = match kind {
                Kind::Select(ty) => !ty.is_primitive(),
                Kind::Collection(operation, _) => !operation.is_former(),
                Kind::Unknown(_)
                | Kind::Flow(_)
                | Kind::Compose(_)
                | Kind::Decompose(_)
                | Kind::Operate(..)
                | Kind::Same(_)
                | Kind::Refer(_)
                | Kind::Service(..)
                | Kind::Listen(_)
                | Kind::Gather(..)
                | Kind::Several(_)
                | Kind::Reference(_)
                | Kind::Send(..)
                | Kind::Row(_)
                | Kind::Rows(_)
                | Kind::Timeline(_)
                | Kind::Parent(_) => true,
                _ => false,
            };
            added || wide(kind) || kind.typed().is_some_and(newer)
        };
        engine
            || symbols.each_default().any(|held| held.has_type(&newer))
            || self.graphs.iter().any(|graph| {
                graph.data.nodes.iter().any(|node| {
                    let mut values = node.values();
                    !node.given.is_empty()
                        || typed(node.kind)
                        || values.any(|held| held.has_type(&newer))
                })
            })
    }
}
