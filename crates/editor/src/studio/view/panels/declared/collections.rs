//! The collection types the palette offers nodes for.

use visual::authoring::Authoring;
use visual::graph::{DataType, Element as Item, Key, ValueType};
use visual::semantic::Symbols;

/// What the nodes of every graph of the document give.
pub(super) fn made(authoring: &Authoring) -> impl Iterator<Item = DataType> {
    let sessions = authoring
        .graphs()
        .filter_map(|(id, _)| authoring.session(id));
    let nodes = sessions.flat_map(|session| session.graph().nodes());
    nodes
        .flat_map(|node| node.outputs())
        .filter_map(|spec| ValueType::data(spec.ty))
}

/// The collection types the document already uses, declared or made by a
/// node, after one of each shape that is always offered.
pub(super) fn collection_types(
    symbols: &Symbols,
    made: impl Iterator<Item = DataType>,
) -> Vec<DataType> {
    let mut types = Vec::from([
        DataType::List(Item::Integer),
        DataType::List(Item::Text),
        DataType::Set(Key::Text),
        DataType::Map(Key::Text, Item::Integer),
    ]);
    let declared = symbols.each_default().map(|value| value.data_type());
    for used in declared.chain(made) {
        // A collection of collections brings the ones inside it, which are
        // what its operations hand over.
        let mut held = Some(used);
        while let Some(ty) = held {
            held = match ty {
                DataType::List(of) | DataType::Map(_, of) => Some(of.ty()),
                DataType::Set(_) => None,
                _ => break,
            };
            if !types.contains(&ty) {
                types.push(ty);
            }
        }
    }
    types
}

#[cfg(test)]
mod tests {
    use super::*;
    use visual::graph::{Literal, SymbolId};
    use visual::semantic::{Access, Scope, Variable, Visibility};

    #[test]
    fn the_collections_inside_a_used_collection_are_offered_too()
    -> Result<(), Box<dyn std::error::Error>> {
        let words = DataType::List(Item::Text);
        let index = DataType::Map(Key::Text, Item::of(words).ok_or("too deep")?);
        let mut symbols = Symbols::default();
        symbols.variables.push(Variable {
            id: SymbolId::new(0),
            name: "index".into(),
            default: Literal::default_of(index),
            access: Access::default(),
            scope: Scope::Member,
            visibility: Visibility::Public,
            export: None,
            deprecated: None,
        });
        let types = collection_types(&symbols, std::iter::empty());
        assert!(types.contains(&index));
        assert!(types.contains(&words));
        Ok(())
    }
}
