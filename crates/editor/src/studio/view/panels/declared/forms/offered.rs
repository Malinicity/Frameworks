//! What the forms offer of a declaration, so that it is nothing the model or
//! the compiler refuses.

use super::{Choice, classes};
use visual::graph::{Kind, SymbolId};
use visual::semantic::{Access, Scope, Symbols};

/// Where a function, or a signal, can be said to belong.
pub(super) fn owners(symbols: &Symbols, owner: Option<SymbolId>, signal: bool) -> Vec<Choice> {
    let mut choices = classes(symbols, "Document", None);
    // The document can emit no signal; one it has already still says where
    // it is.
    choices.retain(|choice| !signal || choice.id.is_some() || owner.is_none());
    choices
}

/// The accesses a variable of `scope` can be given.
pub(super) fn accesses(scope: Scope) -> &'static [Access] {
    match scope {
        // A value of the document is only a constant.
        Scope::Member => &[Access::ReadOnly],
        Scope::Local(_) | Scope::Class(_) => &Access::ALL,
    }
}

/// The nodes of a variable that the open graph can be given.
pub(super) fn uses(id: SymbolId, scope: Scope) -> Vec<(&'static str, Kind)> {
    let mut nodes = Vec::from([("Add Get", Kind::Get(id))]);
    if scope != Scope::Member {
        nodes.push(("Add Set", Kind::Set(id)));
    }
    nodes
}

#[cfg(test)]
mod tests {
    use super::{Access, Kind, Scope, SymbolId, Symbols, accesses, owners, uses};
    use visual::semantic::Class;

    #[test]
    fn a_document_value_is_offered_read_only_and_no_set() {
        let id = SymbolId::new(1);
        assert_eq!(accesses(Scope::Member), [Access::ReadOnly]);
        assert_eq!(uses(id, Scope::Member), [("Add Get", Kind::Get(id))]);
    }

    #[test]
    fn what_an_instance_or_a_call_holds_is_offered_both() {
        let id = SymbolId::new(1);
        for scope in [Scope::Class(id), Scope::Local(id)] {
            assert_eq!(accesses(scope), Access::ALL);
            let both = [("Add Get", Kind::Get(id)), ("Add Set", Kind::Set(id))];
            assert_eq!(uses(id, scope), both);
        }
    }

    #[test]
    fn the_document_is_not_offered_as_the_owner_of_a_signal() {
        let mut symbols = Symbols::default();
        let id = SymbolId::new(1);
        symbols.classes.push(Class::new(id, "Actor".into()));
        let offered = |owner, signal| {
            let choices = owners(&symbols, owner, signal).into_iter();
            choices.map(|choice| choice.id).collect::<Vec<_>>()
        };
        assert_eq!(offered(Some(id), true), [Some(id)]);
        assert_eq!(offered(Some(id), false), [None, Some(id)]);
        // One that the document already has shows where it is.
        assert_eq!(offered(None, true), [None, Some(id)]);
    }
}
