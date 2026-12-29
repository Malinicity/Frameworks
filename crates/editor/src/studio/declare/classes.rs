//! What a class is to those that inherit from it, and how it starts what it
//! inherits itself.

use super::super::{Message, Studio};
use iced::Task;
use visual::authoring::Refactor;
use visual::graph::SymbolId;

#[derive(Clone, Debug)]
pub enum ClassChange {
    Abstract(bool),
    /// Say whether the class is an ability graph.
    Ability(bool),
    /// Give an ability class another function to hold its event nodes.
    Method,
    /// Say whether the class has an interface.
    Has(SymbolId, bool),
    /// Type the beginning of an inherited variable.
    Typed(SymbolId, String),
    Commit(SymbolId),
    /// Start the variable as the class it comes from does.
    Inherit(SymbolId),
}

impl Studio {
    pub(super) fn change_class(&mut self, change: ClassChange) -> Task<Message> {
        let Some(class) = self.declarations.selected() else {
            return Task::none();
        };
        match change {
            ClassChange::Ability(ability) => {
                let refactor = Refactor::SetAbility { class, ability };
                self.refactor(&refactor, "Class changed");
            }
            ClassChange::Method => return self.create_method(class),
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
        Task::none()
    }

    /// Declare a function of the class and open its body.
    fn create_method(&mut self, class: SymbolId) -> Task<Message> {
        let status = "Function created";
        let Some(function) = self.refactor(&Refactor::CreateMethod(class), status) else {
            return Task::none();
        };
        let shown = self.shown(status);
        self.inspect_symbol(function);
        shown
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
