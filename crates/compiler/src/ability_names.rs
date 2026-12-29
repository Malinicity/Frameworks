//! The rows of the rules that the nodes of an ability graph name. A name is
//! written on its pin and found in its table while compiling; the generated
//! code is told its place there, so a running ability compares no name.

use crate::input::Input;
use crate::ir::{Atom, Awaited, Const, Function, LocalId, Program, RuleNames, Rvalue, Stmt, Term};
use crate::live::{atoms_of, captured, defs_of, local_of, term_atoms};
use crate::origin::SiteId;
use crate::refusal::{Gathered, Reason, Refusal};
use std::collections::{BTreeMap, BTreeSet};
use visual::graph::AbilityNode;
use visual::semantic::{RowIndex, RowKind};

/// The place of a name that was left empty, where that is a choice.
pub(crate) const NO_ROW: i64 = -1;

const TWICE: &str = "An Apply Effect node brings two values under the same tag.";

/// Whether the two caller tags of an `Apply` node, at the slots 2 and 4, name one row.
fn repeated(node: AbilityNode, places: &[(u8, i64)]) -> bool {
    let at = |slot| places.iter().find(|held| held.0 == slot).map(|held| held.1);
    node == AbilityNode::Apply && at(2) != Some(NO_ROW) && at(2).is_some() && at(2) == at(4)
}

const WIRED: &str = "The name of an effect, an attribute or a tag is written on the pin of an \
    ability node, not wired to it: it is checked while building.";

fn unknown(table: &str) -> &'static str {
    match table {
        "Effect" => "An ability names an effect that is not in the table of effects.",
        "Attribute" => "An ability names an attribute that is not in the table of attributes.",
        _ => "An ability names a tag that is not in the table of tags.",
    }
}

/// An argument of an ability node that becomes the place of the row it names.
struct Patch {
    function: usize,
    block: usize,
    /// The statement of the block, or none for what the block waits for.
    stmt: Option<usize>,
    slot: usize,
    place: i64,
}

/// What [`apply`] does to the program once it has been verified.
#[derive(Default)]
pub(crate) struct Resolved {
    rules: RuleNames,
    patches: Vec<Patch>,
}

/// The names of the rows of a table of the game, in their order: the one index that
/// every name of a row is numbered by.
pub(crate) fn rows(input: &Input<'_>) -> RowIndex {
    RowIndex::of(input.documents().map(|held| held.symbols()))
}

pub(crate) fn names(rows: &RowIndex, kind: RowKind) -> impl Iterator<Item = &str> {
    rows.rows(kind).map(|(_, name)| name)
}

/// The locals that hold a text the author wrote and nothing else.
fn written(function: &Function) -> BTreeMap<LocalId, &str> {
    let mut found = BTreeMap::new();
    let mut other = BTreeSet::new();
    for stmt in function.blocks.iter().flat_map(|block| &block.stmts) {
        match stmt {
            Stmt::Assign {
                dst,
                value: Rvalue::Const(Const::Text(text)),
                ..
            } => {
                if found.insert(*dst, text.as_str()).is_some() {
                    other.insert(*dst);
                }
            }
            _ => other.extend(defs_of(stmt)),
        }
    }
    found.retain(|local, _| !other.contains(local));
    found
}

/// The ability node a statement or a wait is, with its arguments.
fn node_of<'f>(
    stmt: Option<&'f Stmt>,
    term: &'f Term,
) -> Option<(AbilityNode, &'f [Atom], Option<SiteId>)> {
    match (stmt, term) {
        (
            Some(Stmt::Serve {
                what: crate::aid::Aid::Ability(node),
                args,
                site,
                ..
            }),
            _,
        ) => Some((*node, args, Some(*site))),
        (
            None,
            Term::Wait {
                awaited: Awaited::Ability { node, args },
                site,
                ..
            },
        ) => Some((*node, args, Some(*site))),
        _ => None,
    }
}

/// Find the row every ability node names, and refuse each that names none.
pub(crate) fn resolve(input: &Input<'_>, program: &Program, found: &mut Gathered) -> Resolved {
    if program.abilities.is_empty() {
        return Resolved::default();
    }
    let index = rows(input);
    let owned = |kind| names(&index, kind).map(String::from).collect();
    let rules = RuleNames {
        effects: owned(RowKind::Effect),
        tags: owned(RowKind::Tag),
        attributes: owned(RowKind::Attribute),
    };
    let mut patches = Vec::new();
    for (function, held) in program.functions.iter().enumerate() {
        if !held.owner.is_some_and(|owner| program.is_ability(owner)) {
            continue;
        }
        let texts = written(held);
        for (block, body) in held.blocks.iter().enumerate() {
            let stmts = body.stmts.iter().map(Some).enumerate();
            for (at, stmt) in stmts.chain([(body.stmts.len(), None)]) {
                let Some((node, args, site)) = node_of(stmt, &body.term) else {
                    continue;
                };
                let mut places = Vec::new();
                for (slot, atom) in (0..).zip(args) {
                    let Some(named) = node.names(slot) else {
                        continue;
                    };
                    let text = local_of(*atom).and_then(|local| texts.get(&local));
                    let place = match text {
                        None => Err(WIRED),
                        Some(&"") if named.may_be_empty => Ok(NO_ROW),
                        Some(text) => {
                            let held = rules.of(named.table);
                            let row = held.iter().position(|row| row == text);
                            row.and_then(|row| i64::try_from(row).ok())
                                .ok_or(unknown(named.table))
                        }
                    };
                    match place {
                        Ok(place) => {
                            places.push((slot, place));
                            patches.push(Patch {
                                function,
                                block,
                                stmt: stmt.map(|_| at),
                                slot: usize::from(slot),
                                place,
                            });
                        }
                        Err(why) => {
                            let origin = site.and_then(|site| program.sites.get(site));
                            found.add(Refusal::new(Reason::Ability(why)).found_at(origin));
                        }
                    }
                }
                if repeated(node, &places) {
                    let origin = site.and_then(|site| program.sites.get(site));
                    found.add(Refusal::new(Reason::Ability(TWICE)).found_at(origin));
                }
            }
        }
    }
    Resolved { rules, patches }
}

/// Put each place where its name was and drop the texts nothing else reads.
pub(crate) fn apply(resolved: Resolved, program: &mut Program) {
    program.rules = resolved.rules;
    let mut replaced: BTreeMap<usize, BTreeSet<LocalId>> = BTreeMap::new();
    for patch in resolved.patches {
        let block = program
            .functions
            .get_mut(patch.function)
            .and_then(|function| function.blocks.get_mut(patch.block));
        let Some(block) = block else {
            continue;
        };
        let args = match patch.stmt {
            Some(at) => match block.stmts.get_mut(at) {
                Some(Stmt::Serve { args, .. }) => Some(args),
                _ => None,
            },
            None => match &mut block.term {
                Term::Wait {
                    awaited: Awaited::Ability { args, .. },
                    ..
                } => Some(args),
                _ => None,
            },
        };
        let Some(atom) = args.and_then(|args| args.get_mut(patch.slot)) else {
            continue;
        };
        if let Some(local) = local_of(*atom) {
            replaced.entry(patch.function).or_default().insert(local);
        }
        *atom = Atom::Int(patch.place);
    }
    for (function, mut unread) in replaced {
        let Some(function) = program.functions.get_mut(function) else {
            continue;
        };
        for block in &function.blocks {
            let atoms = block.stmts.iter().flat_map(atoms_of);
            for local in atoms.chain(term_atoms(&block.term)).filter_map(local_of) {
                unread.remove(&local);
            }
            for local in captured(&block.term) {
                unread.remove(&local);
            }
        }
        for block in &mut function.blocks {
            block
                .stmts
                .retain(|stmt| !matches!(stmt, Stmt::Assign { dst, .. } if unread.contains(dst)));
        }
        function.shown.retain(|held| !unread.contains(&held.local));
    }
}
