//! The members their authors no longer want used:
//! `deprecated <id> "<what to use instead>"`.

use super::Writer;
use crate::semantic::Symbols;

impl Writer {
    /// One record for each, after the declarations they are about.
    pub(super) fn deprecations(&mut self, symbols: &Symbols) {
        let variables = symbols.variables.iter();
        let variables = variables.map(|item| (item.id, &item.deprecated));
        let functions = symbols.functions.iter();
        let functions = functions.map(|item| (item.id, &item.deprecated));
        for (id, note) in variables.chain(functions) {
            if let Some(note) = note {
                self.word("deprecated ").number(id.number()).word(" ");
                self.text(note).line();
            }
        }
    }
}
