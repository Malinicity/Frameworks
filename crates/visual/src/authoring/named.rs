//! What follows when something the tables of a game name gets another name: the cells
//! that say it, the dialogues and trees, the pins of ability nodes and the ports of the
//! calculations. Which column names what is said once, by `semantic::relations`. A
//! rename that cannot be followed is refused whole.

pub mod across;
mod carried;
mod pins;
pub mod uses;
pub(super) mod words;

use super::bound_names::{self, Book};
use super::plan::Draft;
use super::{Authoring, Plan, StructureError};
use crate::graph::{GraphError, Literal, SymbolId};
use crate::semantic::relations::{
    APPLY_PORT, CALLER_PORT, CalculationRole, Calculations, CellPart, Names, RELATIONS,
    SOURCE_PORT, SOURCE_TAG_PORT, Subject, TARGET_PORT, TARGET_TAG_PORT, caller_form,
    functions_named,
};
use crate::semantic::{Content, Held, Port, RowKind, RowRef, Symbols, Table};

/// Something that got another name.
#[derive(Clone, Copy, Debug)]
pub struct Renaming<'a> {
    pub subject: Subject<'a>,
    pub old: &'a str,
    pub new: &'a str,
    /// The functions that tables of other documents of the project name.
    pub calculations: &'a Calculations,
}

/// The old and new name, when one row and no other was renamed where it stands.
/// Rows replaced together cannot be told apart from other rows.
pub(super) fn renamed<'a>(before: &'a Table, after: &'a Table) -> Option<(&'a str, &'a str)> {
    if before.rows.len() != after.rows.len() {
        return None;
    }
    let mut pairs = before.rows.iter().zip(&after.rows);
    let mut changed = pairs.by_ref().filter(|(was, now)| was.name != now.name);
    let (was, now) = changed.next()?;
    let kept = |table: &Table, name: &str| table.rows.iter().any(|row| *row.name == *name);
    let alone = changed.next().is_none() && !kept(after, &was.name) && !kept(before, &now.name);
    alone.then_some((&*was.name, &*now.name))
}

/// Rename what the cells of every table of `contents` say of it, by the structures of
/// `symbols`; whether a cell said the old name.
pub(super) fn follow_cells(
    symbols: &Symbols,
    contents: &mut [Content],
    renaming: &Renaming<'_>,
) -> bool {
    let Renaming {
        subject, old, new, ..
    } = *renaming;
    let mut followed = false;
    for content in contents {
        let Held::Table(table) = &mut content.what else {
            continue;
        };
        let Some(structure) = symbols.structure(table.of) else {
            continue;
        };
        for row in &mut table.rows {
            let mut changed: Vec<(SymbolId, Literal)> = Vec::new();
            for held in RELATIONS.iter().filter(|held| *structure.name == *held.of) {
                let link = held.link(structure, &row.value);
                if !link.is_some_and(|link| link.to.is(subject)) {
                    continue;
                }
                let mut ports = structure.fields.iter();
                let Some(port) = ports.find(|port| *port.name == *held.field) else {
                    continue;
                };
                let Literal::Text(text) = port.in_row(&row.value) else {
                    continue;
                };
                let now = match held.names {
                    Names::Several(_) if text.split(',').any(|part| part.trim() == old) => {
                        let parts = text.split(',').map(|part| {
                            if part.trim() == old {
                                part.replacen(old, new, 1)
                            } else {
                                part.into()
                            }
                        });
                        parts.collect::<Vec<String>>().join(",")
                    }
                    Names::One(_) | Names::Chosen(..) if **text == *old => new.into(),
                    _ => continue,
                };
                changed.push((port.id, Literal::Text(now.into())));
            }
            // The fields the author linked to the rows of the renamed table.
            for link in &structure.row_links {
                let of = symbols.structure(link.of);
                let of = of.map(|of| &*of.name);
                if of.is_none() || of != subject.rows_of() {
                    continue;
                }
                let port = structure.fields.iter().find(|port| port.id == link.field);
                let held = port.map(|port| port.in_row(&row.value));
                if let Some(value) = held.and_then(|held| renamed_names(held, old, new)) {
                    changed.push((link.field, value));
                }
            }
            for (field, value) in changed {
                followed = true;
                row.set(field, Some(value));
            }
        }
    }
    followed
}

/// A text, or a list or set of them, with `old` said `new`; none where it does
/// not say it.
fn renamed_names(held: &Literal, old: &str, new: &str) -> Option<Literal> {
    let is_old = |item: &Literal| matches!(item, Literal::Text(text) if **text == *old);
    let swap = |item: &Literal| {
        if is_old(item) {
            Literal::Text(new.into())
        } else {
            item.clone()
        }
    };
    match held {
        item if is_old(item) => Some(swap(item)),
        Literal::List { of, items } if items.iter().any(is_old) => Some(Literal::List {
            of: *of,
            items: items.iter().map(swap).collect(),
        }),
        Literal::Set { of, items } if items.iter().any(is_old) => {
            // A set holds each once, in the order of its texts.
            let mut items: Vec<Literal> = items.iter().map(swap).collect();
            items.sort_by(|a, b| said(a).cmp(said(b)));
            items.dedup();
            Some(Literal::Set {
                of: *of,
                items: items.into(),
            })
        }
        _ => None,
    }
}

fn said(held: &Literal) -> &str {
    match held {
        Literal::Text(text) => text,
        _ => "",
    }
}

fn follow_port(ports: &mut [Port], was: &str, now: &str) {
    for port in ports.iter_mut().filter(|port| *port.name == *was) {
        port.name = now.into();
    }
}

impl Authoring {
    /// What a cell of a table calls the declaration `id`, and the name it calls it by;
    /// none where no cell can name it.
    pub fn called(&self, id: SymbolId) -> Option<(Subject<'static>, &str)> {
        let symbols = &self.symbols;
        if let Some(class) = symbols.class(id).filter(|class| class.ability) {
            return Some((Subject::Class, &class.name));
        }
        if let Some(content) = symbols.content(id) {
            let subject = match &content.what {
                Held::Dialogue(_) => Subject::Dialogue,
                Held::Table(table) if table.source.is_here() => Subject::Cell(CellPart::Table),
                _ => return None,
            };
            return Some((subject, &*content.name));
        }
        let function = symbols.function(id).filter(|held| held.owner.is_none())?;
        Some((Subject::Function, self.name(function.graph)?))
    }

    /// Whether the document declares something that cells would call `name`.
    pub fn declares_called(&self, subject: Subject<'_>, name: &str) -> bool {
        let symbols = &self.symbols;
        if let Subject::Cell(part) = subject {
            return Book::of(symbols).declares(part, name);
        }
        let classes = symbols.classes.iter().map(|held| held.id);
        let contents = symbols.contents.iter().map(|held| held.id);
        let functions = symbols.functions.iter().map(|held| held.id);
        let mut all = classes.chain(contents).chain(functions);
        all.any(|id| self.called(id) == Some((subject, name)))
    }

    /// What follows here from something of another document, or of this one, getting
    /// another name. Refused as no change when nothing here names it.
    pub fn plan_renamed(&self, renaming: &Renaming<'_>) -> Result<Plan, StructureError> {
        let mut draft = self.draft();
        self.say_renamed(&mut draft, renaming)?;
        if self.says_the_same(&draft) {
            return Err(GraphError::NoChange.into());
        }
        self.consequences(draft)
    }

    fn says_the_same(&self, draft: &Draft) -> bool {
        draft.symbols.contents == self.symbols.contents
            && draft.symbols.functions == self.symbols.functions
            && draft.rewrites.is_empty()
    }

    /// Say the new name everywhere `draft` says the old one.
    fn say_renamed(
        &self,
        draft: &mut Draft,
        renaming: &Renaming<'_>,
    ) -> Result<(), StructureError> {
        if let Some(table) = renaming.subject.rows_of() {
            let kind = RowKind::of(table);
            for content in &mut draft.symbols.contents {
                content.what.visit_rows(|held, row| {
                    if Some(held) == kind && row.name() == Some(renaming.old) {
                        *row = RowRef::from(renaming.new);
                    }
                });
            }
        }
        self.follow_renamed(draft, renaming)
    }

    /// Follow the new name in the cells, and for a row in the pins and ports too.
    pub(super) fn follow_renamed(
        &self,
        draft: &mut Draft,
        renaming: &Renaming<'_>,
    ) -> Result<(), StructureError> {
        follow_cells(&self.symbols, &mut draft.symbols.contents, renaming);
        if let Some(part) = renaming.subject.cell() {
            bound_names::rename(&mut draft.symbols, part, renaming.old, renaming.new)?;
        }
        if let Some(table) = renaming.subject.rows_of() {
            self.follow_pins(draft, table, (renaming.old, renaming.new))?;
            self.follow_ports(&mut draft.symbols, table, renaming);
            if table == words::WORDS {
                self.follow_words(draft, (renaming.old, renaming.new))?;
            }
        }
        Ok(())
    }

    /// Rename the inputs of calculations that read the row, and the outputs of
    /// executions that write the attribute or apply the effect. A name already
    /// taken refuses the draft.
    fn follow_ports(&self, symbols: &mut Symbols, table: &str, renaming: &Renaming<'_>) {
        let Renaming { old, new, .. } = *renaming;
        let port = |prefix: &str, name: &str| [prefix, name].concat();
        let reads = match table {
            "Attribute" => Vec::from([SOURCE_PORT, TARGET_PORT])
                .into_iter()
                .map(|prefix| (port(prefix, old), port(prefix, new)))
                .collect::<Vec<_>>(),
            "Tag" => [CALLER_PORT, SOURCE_TAG_PORT, TARGET_TAG_PORT]
                .into_iter()
                .map(|prefix| {
                    let was = port(prefix, &caller_form(old));
                    (was, port(prefix, &caller_form(new)))
                })
                .collect(),
            "Effect" => Vec::new(),
            _ => return,
        };
        let written = match table {
            "Attribute" => Some((String::from(old), String::from(new))),
            "Effect" => {
                let was = port(APPLY_PORT, &caller_form(old));
                Some((was, port(APPLY_PORT, &caller_form(new))))
            }
            _ => None,
        };
        let own = functions_named(&self.symbols);
        for function in &mut symbols.functions {
            let Some(name) = self.name(function.graph) else {
                continue;
            };
            let is = |role| {
                let key = (role, Box::from(name));
                own.contains(&key) || renaming.calculations.contains(&key)
            };
            let executes = is(CalculationRole::Execution);
            if function.owner.is_some() || !executes && !is(CalculationRole::Magnitude) {
                continue;
            }
            for (was, now) in &reads {
                follow_port(&mut function.inputs, was, now);
            }
            if executes && let Some((was, now)) = &written {
                follow_port(&mut function.outputs, was, now);
            }
        }
    }
}
