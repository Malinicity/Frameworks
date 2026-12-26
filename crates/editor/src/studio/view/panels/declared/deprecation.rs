//! Whether a member is still to be used, and what to use instead.

use super::{Studio, act, field};
use crate::studio::declare::Act;
use iced::widget::{checkbox, column, text_input};
use iced::{Element, Fill};
use visual::graph::SymbolId;
use visual::semantic::Symbols;

impl Studio {
    pub(super) fn deprecation_form<'a>(
        &'a self,
        symbols: &'a Symbols,
        id: SymbolId,
    ) -> Element<'a, crate::studio::Message> {
        let note = symbols.deprecation(id);
        let marked = note.is_some();
        let turn = act(Act::Deprecate(!marked));
        let shown = checkbox(marked)
            .label("Deprecated: nodes that use it are warned about")
            .on_toggle(|flag| act(Act::Deprecate(flag)))
            .size(14)
            .text_size(12);
        let mut rows = column![crate::access::check("", marked, Some(turn), shown)].spacing(10);
        if let Some(note) = note {
            let typed = self.declarations.note.as_deref();
            let held = text_input("What to use instead", typed.map_or(note, |typed| typed))
                .on_input(|text| act(Act::Note(text)))
                .on_submit(act(Act::CommitNote))
                .padding([6, 8])
                .size(12)
                .width(Fill);
            rows = rows.push(field("Message", crate::access::field("Message", held)));
        }
        rows.into()
    }
}
