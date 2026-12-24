//! What a debugger can read while it is stopped in the generated code.
//!
//! A value an output gave is kept in a local of the generated function, and
//! nothing is worked out again to show it. A number or a boolean is read from
//! the frame of the stopped process; a Debug build writes any other value as
//! text when the local is assigned, so that nothing of the engine's memory is
//! read from outside. A local is offered at a stop only when every path to it
//! assigns it, so what a stop shows is never left over memory.

use crate::ir::{BlockId, Function, LocalId};
use crate::live::{Skip, defs_of};
use crate::origin::SiteId;
use crate::structure::successors;
use std::collections::{BTreeMap, BTreeSet};
use visual::graph::{Pin, SymbolId};

/// What a value is the value of.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Label {
    /// An output of the node at the site.
    Output(Pin),
    /// A local variable of the function.
    Variable(SymbolId),
}

/// A class of the program, as a debugger names the instances of it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Instanced {
    pub document: u128,
    pub name: String,
}

/// The values that are read as the one word, or byte, they are.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Scalar {
    Integer,
    Float,
    Boolean,
}

/// A local of a function that holds what `label` of the node at `site` gave.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Shown {
    pub site: SiteId,
    pub label: Label,
    pub local: LocalId,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Value {
    pub site: SiteId,
    pub label: Label,
    /// The name the debug information gives the local.
    pub local: String,
    /// How the frame holds it; none for what the game writes for the debugger,
    /// under the place of this value among those of its function.
    pub scalar: Option<Scalar>,
    /// Its type, as the graph names it.
    pub ty: String,
}

/// What can be read inside the text of one generated function.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Readable {
    pub file: u32,
    /// Byte offsets of the function in its file, `end` not included.
    pub start: u32,
    pub end: u32,
    pub values: Vec<Value>,
    /// For each site execution stops at, the positions in `values` that hold
    /// something there.
    pub stops: BTreeMap<SiteId, Vec<u32>>,
}

type Set = BTreeSet<LocalId>;

/// For each site, the locals assigned whenever execution is about to run it.
/// Statements in `skip` are not written, so they assign nothing.
pub(crate) fn assigned(function: &Function, skip: &Skip) -> BTreeMap<SiteId, Set> {
    let params: Set = function.params.iter().copied().collect();
    let mut arriving: BTreeMap<BlockId, Set> = BTreeMap::new();
    arriving.insert(function.entry, params.clone());
    let mut pending = vec![function.entry];
    while let Some(id) = pending.pop() {
        let (Some(block), Some(held)) = (function.block(id), arriving.get(&id)) else {
            continue;
        };
        let mut leaving = held.clone();
        for (at, stmt) in block.stmts.iter().enumerate() {
            if !skip.contains(&(id, at)) {
                leaving.extend(defs_of(stmt));
            }
        }
        for next in successors(&block.term) {
            // Only what every way in assigns is certain.
            let narrowed = match arriving.get(&next) {
                Some(known) => {
                    let both: Set = known.intersection(&leaving).copied().collect();
                    (both.len() < known.len()).then_some(both)
                }
                None => Some(leaving.clone()),
            };
            if let Some(narrowed) = narrowed {
                arriving.insert(next, narrowed);
                pending.push(next);
            }
        }
    }
    let mut at_site: BTreeMap<SiteId, Set> = BTreeMap::new();
    let mut note = |site: SiteId, held: &Set| {
        let known = at_site.entry(site).or_insert_with(|| held.clone());
        known.retain(|local| held.contains(local));
    };
    // The line that enters the function is reported at its own site, and
    // nothing is worked out there yet.
    note(function.site, &params);
    for (id, mut held) in arriving {
        let Some(block) = function.block(id) else {
            continue;
        };
        // A stop is at the first statement a node wrote here.
        let mut seen = BTreeSet::new();
        for (at, stmt) in block.stmts.iter().enumerate() {
            if skip.contains(&(id, at)) {
                continue;
            }
            if seen.insert(stmt.site()) {
                note(stmt.site(), &held);
            }
            held.extend(defs_of(stmt));
        }
        if seen.insert(block.site) {
            note(block.site, &held);
        }
    }
    at_site
}
