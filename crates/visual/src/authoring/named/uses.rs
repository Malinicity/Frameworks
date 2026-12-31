//! The names a document gives that other definitions can say, what got another one and
//! who still says one that is gone. The walk that follows a new name is the one that
//! lists the uses: what a rename would rewrite is what names it.

use super::across::{calculations, copy};
use super::{Renaming, renamed, words};
use crate::authoring::bound_names::{self, Book};
use crate::authoring::{Authoring, StructureError};
use crate::document::{DocumentId, Subject as Part, differences};
use crate::graph::{GraphError, SymbolId};
use crate::semantic::relations::{Calculations, CellPart, Subject};
use crate::semantic::{Held, Origin, Scope, Symbols, Table};
use std::collections::{BTreeMap, BTreeSet};

/// A name no row or declaration has, to see what a new one would rewrite.
const GONE: &str = "Gone__from_the_project";

/// What a document calls the things it declares, as they were when it was read.
#[derive(Clone, Debug)]
pub struct Names {
    document: DocumentId,
    declared: BTreeMap<SymbolId, Declared>,
    /// Its own tables, in their order, each with the name of its structure.
    tables: Vec<(SymbolId, Box<str>, Table)>,
    /// Those tables as `@Table.Row.column` cells name them.
    book: Book,
}

#[derive(Clone, Debug)]
struct Declared {
    name: Box<str>,
    /// How the cells of tables call it, when they can.
    called: Option<Subject<'static>>,
}

/// Something that got another name between two readings of a document.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Renamed {
    Declaration {
        symbol: SymbolId,
        old: Box<str>,
        new: Box<str>,
    },
    Row {
        /// The name of the structure of its table.
        table: Box<str>,
        old: Box<str>,
        new: Box<str>,
    },
    /// A row or a column as `@Table.Row.column` cells name it.
    Cell {
        part: CellPart<Box<str>>,
        old: Box<str>,
        new: Box<str>,
    },
}

/// A name that is gone and a place that still says it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Used {
    pub name: Box<str>,
    /// Which of the documents that were given.
    pub document: usize,
    pub place: String,
}

impl Names {
    pub fn of(held: &Authoring) -> Self {
        let symbols = held.symbols();
        let mut named: Vec<(SymbolId, &str)> = Vec::new();
        let classes = symbols.classes.iter();
        named.extend(classes.map(|held| (held.id, &*held.name)));
        let functions = symbols.functions.iter();
        named.extend(functions.filter_map(|item| Some((item.id, held.name(item.graph)?))));
        let macros = symbols.macros.iter().filter(|item| item.source.is_here());
        named.extend(macros.filter_map(|item| Some((item.id, held.name(item.graph)?))));
        let variables = symbols.variables.iter();
        let variables = variables.filter(|item| !matches!(item.scope, Scope::Local(_)));
        named.extend(variables.map(|item| (item.id, &*item.name)));
        let signals = symbols.signals.iter();
        named.extend(signals.map(|item| (item.id, &*item.name)));
        let structures = symbols.structures.iter();
        let structures = structures.filter(|item| item.source.is_here());
        named.extend(structures.map(|item| (item.id, &*item.name)));
        let enumerations = symbols.enumerations.iter();
        let enumerations = enumerations.filter(|item| item.source.is_here());
        named.extend(enumerations.map(|item| (item.id, &*item.name)));
        let contents = symbols.contents.iter();
        let contents = contents
            .filter(|item| !matches!(&item.what, Held::Table(table) if !table.source.is_here()));
        named.extend(contents.map(|item| (item.id, &*item.name)));
        let declared = named.into_iter().map(|(id, name)| {
            let called = held.called(id).map(|(subject, _)| subject);
            let name = name.into();
            (id, Declared { name, called })
        });
        Self {
            declared: declared.collect(),
            ..Self::of_tables(held.id(), symbols)
        }
    }

    /// Only what rows and cells are called.
    pub(super) fn of_tables(document: DocumentId, symbols: &Symbols) -> Self {
        let tables = symbols.contents.iter().filter_map(|content| {
            let table = content.table().filter(|table| table.source.is_here())?;
            let structure = symbols.structure(table.of)?;
            let mut table = table.clone();
            words::keep_asked(structure, &mut table);
            Some((content.id, structure.name.clone(), table))
        });
        Self {
            document,
            declared: BTreeMap::new(),
            tables: tables.collect(),
            book: Book::of(symbols),
        }
    }

    /// What has another name in `now`, a later reading of the same document.
    pub fn renamed(&self, now: &Self) -> Vec<Renamed> {
        let mut found = Vec::new();
        for (symbol, before) in &self.declared {
            let after = now.declared.get(symbol);
            if let Some(after) = after.filter(|after| after.name != before.name) {
                found.push(Renamed::Declaration {
                    symbol: *symbol,
                    old: before.name.clone(),
                    new: after.name.clone(),
                });
            }
        }
        // Only the first table of a structure is named.
        let mut seen = BTreeSet::new();
        for (id, structure, before) in &self.tables {
            if !seen.insert(structure) {
                continue;
            }
            let mut tables = now.tables.iter();
            let after = tables.find(|(held, ..)| held == id);
            let after = after.filter(|(_, _, after)| after.of == before.of);
            if let Some((old, new)) = after.and_then(|(.., after)| renamed(before, after)) {
                found.push(Renamed::Row {
                    table: structure.clone(),
                    old: old.into(),
                    new: new.into(),
                });
            }
        }
        let cells = self.book.renames(&now.book).into_iter();
        found.extend(cells.map(|(part, old, new)| Renamed::Cell { part, old, new }));
        found
    }

    fn rows(&self) -> impl Iterator<Item = (&str, &str)> {
        let tables = self.tables.iter();
        tables.flat_map(|(_, structure, table)| {
            let rows = table.rows.iter();
            rows.map(move |row| (&**structure, &*row.name))
        })
    }

    /// Whether `now` lacks something this reading names.
    pub fn lost(&self, now: &Self) -> bool {
        let held: BTreeSet<_> = now.rows().collect();
        let mut declared = self.declared.keys();
        declared.any(|id| !now.declared.contains_key(id))
            || self.rows().any(|row| !held.contains(&row))
            || !self.book.kept_by(&now.book)
    }
}

/// What a definition of `held` is called where it is a use of something.
fn place(held: &Authoring, names: &Names, part: Part) -> String {
    if let Part::Declaration(id) = part {
        let named = names.declared.get(&id);
        return match named {
            Some(named) => String::from(&*named.name),
            None => ["declaration ", &id.number().to_string()].concat(),
        };
    }
    let graph = part.graph();
    let graph = graph.and_then(|graph| held.name(graph));
    let graph = ["graph ", graph.map_or("?", |name| name)].concat();
    match part {
        Part::Node(_, node) | Part::Input(_, node, _) | Part::Output(_, node, _) => {
            [&graph, ", node ", &node.to_string()].concat()
        }
        _ => graph,
    }
}

/// The places of `held` that a new name in the stead of `old` would rewrite.
fn walk(
    held: &Authoring,
    subject: Subject<'_>,
    old: &str,
    calculations: &Calculations,
) -> Result<BTreeSet<String>, &'static str> {
    let renaming = Renaming {
        subject,
        old,
        new: GONE,
        calculations,
    };
    let mut changed = copy(held)?;
    let planned = changed.plan_renamed(&renaming);
    match planned.and_then(|plan| changed.commit(plan)) {
        Ok(_) => {}
        Err(StructureError::Graph(GraphError::NoChange)) => return Ok(BTreeSet::new()),
        // What could not be rewritten names it too.
        Err(error) => return Ok(BTreeSet::from([String::from(error.message())])),
    }
    let before = held.snapshot().map_err(|error| error.message())?;
    let after = changed.snapshot().map_err(|error| error.message())?;
    let names = Names::of(held);
    let found = differences(&before, &after).into_iter();
    Ok(found
        .map(|found| place(held, &names, found.subject))
        .collect())
}

/// What `held` takes by identity of the declarations of `gone`.
fn taken(held: &Authoring, gone: &BTreeMap<Origin, Box<str>>) -> Vec<(Box<str>, String)> {
    let symbols: &Symbols = held.symbols();
    let members = symbols.imports.iter().flat_map(|import| &import.members);
    let ports = members.clone().flat_map(|member| member.shape.ports());
    let ports: BTreeSet<SymbolId> = ports.map(|taken| taken.port.id).collect();
    let members: BTreeSet<SymbolId> = members.map(|member| member.id).collect();
    let mut found = Vec::new();
    for (local, origin) in symbols.borrowed() {
        let Some(name) = gone.get(&origin) else {
            continue;
        };
        // A class is taken with all its members, used or not.
        let unused = members.contains(&local) && held.references(local).len() <= 1;
        if !ports.contains(&local) && !unused {
            found.push((name.clone(), String::from("takes it from that document")));
        }
    }
    for import in &symbols.imports {
        for origin in import.lineage.iter().chain(&import.implements) {
            if let Some(name) = gone.get(origin) {
                let place = [&import.name, " inherits from it"].concat();
                found.push((name.clone(), place));
            }
        }
    }
    found
}

/// The uses that would be left of what `before`, readings of documents before a change,
/// name and `after`, every document of the project as it is to be, no longer holds.
pub fn left_behind(before: &[Names], after: &[&Authoring]) -> Result<Vec<Used>, &'static str> {
    let now: Vec<Names> = after.iter().map(|held| Names::of(held)).collect();
    let calculations = calculations(after.iter().copied());
    let held_rows: BTreeSet<(&str, &str)> = now.iter().flat_map(Names::rows).collect();
    let mut rows = BTreeSet::new();
    let mut called = BTreeMap::new();
    let mut gone = BTreeMap::new();
    for was in before {
        rows.extend(was.rows().filter(|row| !held_rows.contains(row)));
        let is = now.iter().find(|is| is.document == was.document);
        for (symbol, declared) in &was.declared {
            if is.is_some_and(|is| is.declared.contains_key(symbol)) {
                continue;
            }
            let origin = Origin {
                document: was.document,
                symbol: *symbol,
            };
            gone.insert(origin, declared.name.clone());
            let named = |held: &&Authoring| held.declares_called_any(declared);
            // The cells that read a table are told below, one by one.
            if let Some(subject) = declared.called.filter(|held| held.cell().is_none())
                && !after.iter().any(named)
            {
                called.insert((origin, &*declared.name), subject);
            }
        }
    }
    let rows = rows.into_iter();
    let rows = rows.map(|(table, name)| (Subject::Row(table), name));
    let called = called.into_iter();
    let called = called.map(|((_, name), subject)| (subject, name));
    let wanted: Vec<(Subject<'_>, &str)> = rows.chain(called).collect();
    // What `@Table.Row.column` cells could read before and can read now.
    let mut was = Book::default();
    let mut is = Book::default();
    for held in before {
        was.join(&held.book);
    }
    for held in &now {
        is.join(&held.book);
        if !before.iter().any(|read| read.document == held.document) {
            was.join(&held.book);
        }
    }
    let mut found = Vec::new();
    for (document, held) in after.iter().enumerate() {
        for content in &held.symbols().contents {
            let cells = bound_names::cells(&content.what).into_iter();
            for cell in cells.filter(|cell| was.reads(cell) && !is.reads(cell)) {
                found.push(Used {
                    name: cell.shown().into(),
                    document,
                    place: content.name.to_string(),
                });
            }
        }
        for function in &held.symbols().functions {
            let cells = bound_names::input_cells(function);
            for cell in cells.filter(|cell| was.reads(cell) && !is.reads(cell)) {
                found.push(Used {
                    name: cell.shown().into(),
                    document,
                    place: held.name(function.graph).map_or("", |name| name).into(),
                });
            }
        }
        for (subject, name) in &wanted {
            for place in walk(held, *subject, name, &calculations)? {
                let name = Box::from(*name);
                found.push(Used {
                    name,
                    document,
                    place,
                });
            }
        }
        for (name, place) in taken(held, &gone) {
            found.push(Used {
                name,
                document,
                place,
            });
        }
    }
    found.dedup();
    Ok(found)
}

impl Authoring {
    fn declares_called_any(&self, declared: &Declared) -> bool {
        let called = declared.called;
        called.is_some_and(|subject| self.declares_called(subject, &declared.name))
    }
}
