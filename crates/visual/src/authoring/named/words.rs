//! A row of a table of the structure `Translation` is asked by its `Key`. One whose key
//! is its name is renamed with it: the key, what the controls of the widgets show and the
//! text written in graphs. Any of these that is exactly the old key is the key.

use crate::authoring::plan::Draft;
use crate::authoring::{Authoring, StructureError};
use crate::graph::Literal;
use crate::semantic::{Held, Port, Structure, Table};

/// The structure whose rows are the words of the game.
pub(super) const WORDS: &str = "Translation";

fn key(structure: &Structure) -> Option<&Port> {
    let words = *structure.name == *WORDS;
    let mut fields = structure.fields.iter().filter(|_| words);
    fields.find(|field| &*field.name == "Key")
}

/// Whether what is said of the row `name` of `table` is said by that name: any row but
/// one of the words whose key is something else.
fn asked_by_name(structure: &Structure, table: &Table, name: &str) -> bool {
    let Some(key) = key(structure) else {
        return true;
    };
    let mut rows = table.rows.iter().filter(|row| *row.name == *name);
    rows.all(|row| matches!(key.in_row(&row.value), Literal::Text(held) if **held == *name))
}

/// Give the row that was renamed from `old` to `new` the key of its new name, where its
/// key was its name; whether what says the old name is to say the new one.
pub(in crate::authoring) fn rekey(
    structure: &Structure,
    before: &Table,
    after: &mut Table,
    (old, new): (&str, &str),
) -> bool {
    if !asked_by_name(structure, before, old) {
        return false;
    }
    let Some(key) = key(structure) else {
        return true;
    };
    let Some(row) = after.rows.iter_mut().find(|row| *row.name == *new) else {
        return false;
    };
    match key.in_row(&row.value) {
        Literal::Text(held) if **held == *old => {
            row.set(key.id, Some(Literal::Text(new.into())));
            true
        }
        // A key the same edit set to something else is not followed.
        Literal::Text(held) => **held == *new,
        _ => false,
    }
}

/// Leave in `table` the rows that are said by their name: what follows a name, and what
/// is still used when a name goes, is told by these.
pub(super) fn keep_asked(structure: &Structure, table: &mut Table) {
    let Some(key) = key(structure) else {
        return;
    };
    table
        .rows
        .retain(|row| matches!(key.in_row(&row.value), Literal::Text(held) if **held == *row.name));
}

impl Authoring {
    /// Say the new key in the widgets and graphs that say the old one.
    pub(super) fn follow_words(
        &self,
        draft: &mut Draft,
        (old, new): (&str, &str),
    ) -> Result<(), StructureError> {
        for content in &mut draft.symbols.contents {
            let Held::Widget(widget) = &mut content.what else {
                continue;
            };
            for node in &mut widget.nodes {
                let settings = &mut node.settings;
                let shown = [&mut node.text, &mut node.tooltip, &mut settings.placeholder];
                for text in shown.into_iter().chain(&mut settings.items) {
                    if **text == *old {
                        *text = new.into();
                    }
                }
            }
        }
        let says = |held: &Literal| matches!(held, Literal::Text(text) if **text == *old);
        let text = Literal::Text(new.into());
        for slot in &self.slots {
            for node in slot.session.graph().nodes() {
                if node.literal().is_some_and(says) {
                    let rewrite = draft.rewrite(slot.id)?;
                    rewrite.literals.push((node.id(), text.clone()));
                }
                let given = node.given_values();
                let pins = given.iter().filter(|(_, held)| says(held));
                let pins: Vec<_> = pins.map(|(pin, _)| pin).collect();
                if !pins.is_empty() {
                    let all = pins
                        .into_iter()
                        .fold(given.clone(), |all, pin| all.with(pin, Some(text.clone())));
                    draft.rewrite(slot.id)?.given.push((node.id(), all));
                }
            }
        }
        Ok(())
    }
}
