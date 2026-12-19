//! What both sides kept of the engine.
//!
//! Two programs that start to use one class of the engine record the same
//! thing under two identities. The external record takes the local identities
//! wherever the engine's own names agree, and each side then holds what either
//! of them uses, so that using different members is not a disagreement.

use super::DocumentData;
use crate::document::GraphId;
use crate::graph::SymbolId;
use crate::semantic::{Enumeration, Native, NativeMember, Symbols};

/// The local identity of everything native that `external` drew a new one for
/// and `local` already had by name.
pub(super) fn aliases(local: &Symbols, external: &Symbols, next: u32) -> Vec<(SymbolId, SymbolId)> {
    let mut aliases = Vec::new();
    let mut pair = |theirs: SymbolId, ours: SymbolId| {
        if theirs.number() >= next && ours.number() >= next {
            aliases.push((theirs, ours));
        }
    };
    let held = local.borrowed();
    for (theirs, origin) in external.borrowed() {
        if let Some((ours, _)) = held.iter().find(|(_, known)| *known == origin) {
            pair(theirs, *ours);
        }
    }
    for theirs in external
        .enumerations
        .iter()
        .filter(|held| held.source.is_engine())
    {
        let mut held = local.enumerations.iter();
        let Some(ours) = held.find(|held| held.source.is_engine() && held.name == theirs.name)
        else {
            continue;
        };
        pair(theirs.id, ours.id);
        for case in &theirs.cases {
            if let Some(known) = ours.cases.iter().find(|held| held.name == case.name) {
                pair(case.id, known.id);
            }
        }
    }
    for theirs in &external.natives {
        let mut held = local.natives.iter();
        let same = |held: &&Native| held.name == theirs.name && held.sort == theirs.sort;
        let Some(ours) = held.find(same) else {
            continue;
        };
        pair(theirs.id, ours.id);
        for member in &theirs.members {
            let same = |held: &&NativeMember| {
                held.name == member.name && held.shape.is_like(&member.shape)
            };
            let Some(known) = ours.members.iter().find(same) else {
                continue;
            };
            pair(member.id, known.id);
            for port in member.shape.ports() {
                let mut held = known.shape.ports();
                if let Some(known) = held.find(|held| held.port.name == port.port.name) {
                    pair(port.port.id, known.port.id);
                }
            }
        }
    }
    aliases
}

/// The one value both sides hold: the one that moved away from `base`. `None`
/// if both moved and not to the same place.
fn agreed<'a, T: PartialEq>(base: Option<&'a T>, ours: &'a T, theirs: &'a T) -> Option<&'a T> {
    if ours == theirs || Some(theirs) == base {
        Some(ours)
    } else if Some(ours) == base {
        Some(theirs)
    } else {
        None
    }
}

fn members(base: &[NativeMember], ours: &mut Vec<NativeMember>, theirs: &mut Vec<NativeMember>) {
    let find = |held: &[NativeMember], id: SymbolId| held.iter().find(|m| m.id == id).cloned();
    let ids: Vec<SymbolId> = ours.iter().chain(theirs.iter()).map(|m| m.id).collect();
    for id in ids {
        match (find(ours, id), find(theirs, id)) {
            (Some(own), None) => theirs.push(own),
            (None, Some(other)) => ours.push(other),
            (Some(own), Some(other)) => {
                let known = find(base, id);
                let Some(agreed) = agreed(known.as_ref(), &own, &other) else {
                    continue;
                };
                for side in [&mut *ours, &mut *theirs] {
                    if let Some(held) = side.iter_mut().find(|m| m.id == id) {
                        held.clone_from(agreed);
                    }
                }
            }
            (None, None) => {}
        }
    }
    ours.sort_by_key(|member| member.id);
    theirs.sort_by_key(|member| member.id);
}

/// The bodies of the macros that both sides took of another document, theirs
/// and ours.
pub(super) fn bodies(local: &Symbols, external: &Symbols) -> Vec<(GraphId, GraphId)> {
    let ours = |origin| {
        let mut held = local.macros.iter();
        Some(
            held.find(|item| item.source.origin() == Some(origin))?
                .graph,
        )
    };
    let taken = external.macros.iter();
    taken
        .filter_map(|item| Some((item.graph, ours(item.source.origin()?)?)))
        .collect()
}

/// Make each side hold the members either of them uses.
pub(super) fn united(base: &Symbols, local: &mut DocumentData, external: &mut DocumentData) {
    for ours in &mut local.symbols.natives {
        let mut held = external.symbols.natives.iter_mut();
        if let Some(theirs) = held.find(|held| held.id == ours.id) {
            let known = base.native(ours.id).map(|held| held.members.as_slice());
            let known = known.map_or(&[][..], |held| held);
            members(known, &mut ours.members, &mut theirs.members);
        }
    }
    for ours in &mut local.symbols.enumerations {
        let mut held = external.symbols.enumerations.iter_mut();
        let theirs = held.find(|held| held.source.is_engine() && held.id == ours.id);
        let Some(theirs) = theirs.filter(|_| ours.source.is_engine()) else {
            continue;
        };
        let known = base.enumeration(ours.id);
        let agreed: Option<Enumeration> = agreed(known, ours, theirs).cloned();
        if let Some(agreed) = agreed {
            ours.clone_from(&agreed);
            *theirs = agreed;
        }
    }
}
