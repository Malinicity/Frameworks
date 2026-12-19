//! What a class is to those that inherit from it, and how it starts what it
//! inherits itself.

use super::super::Studio;
use visual::authoring::Refactor;
use visual::graph::SymbolId;

#[derive(Clone, Debug)]
pub enum ClassChange {
    Abstract(bool),
    /// Say whether the class has an interface.
    Has(SymbolId, bool),
    /// Type the beginning of an inherited variable.
    Typed(SymbolId, String),
    Commit(SymbolId),
    /// Start the variable as the class it comes from does.
    Inherit(SymbolId),
}

impl Studio {
    pub(super) fn change_class(&mut self, change: ClassChange) {
        let Some(class) = self.declarations.selected() else {
            return;
        };
        match change {
            ClassChange::Abstract(is_abstract) => {
                let refactor = Refactor::SetAbstract { class, is_abstract };
                self.refactor(&refactor, "Class changed");
            }
            ClassChange::Has(interface, has) => {
                let refactor = Refactor::Implement {
                    class,
                    interface,
                    has,
                };
                self.refactor(&refactor, "Interfaces changed");
            }
            ClassChange::Typed(member, text) => self.declarations.start = Some((member, text)),
            ClassChange::Commit(member) => self.commit_start(class, member),
            ClassChange::Inherit(member) => {
                let value = None;
                let refactor = Refactor::SetStart {
                    class,
                    member,
                    value,
                };
                self.refactor(&refactor, "Inherited value restored");
            }
        }
    }

    fn commit_start(&mut self, class: SymbolId, member: SymbolId) {
        let typed = self.declarations.start.as_ref();
        let typed = typed.filter(|(held, _)| *held == member);
        let found = typed.zip(self.workspace.document());
        let Some(((_, text), document)) = found else {
            return;
        };
        let symbols = document.authoring().symbols();
        let Some(ty) = symbols.variable_type(member) else {
            return;
        };
        match symbols.parse_value(ty, text) {
            Ok(value) => {
                let refactor = Refactor::SetStart {
                    class,
                    member,
                    value: Some(value),
                };
                self.refactor(&refactor, "Initial value changed");
            }
            Err(error) => self.refuse(error.message()),
        }
    }
}
