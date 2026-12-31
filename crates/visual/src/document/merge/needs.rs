//! What a merge must ask about and take away so that what it makes can stand.
//! What a declaration needs is what admission checks, [`Symbols::each_need`];
//! what only is diagnosed when missing is asked about and never taken away.

use super::Loss;
use super::subjects::{Declared, Parts, Subject, Value, declared, ends};
use crate::document::GraphId;
use crate::graph::SymbolId;
use crate::semantic::{Need, Symbols};
use std::collections::{BTreeMap, BTreeSet};

/// One version, with what each of its declarations needs.
pub(super) struct Version<'a> {
    symbols: &'a Symbols,
    parts: &'a Parts,
    needs: BTreeMap<SymbolId, Vec<Need<'a>>>,
}

impl<'a> Version<'a> {
    pub(super) fn new(symbols: &'a Symbols, parts: &'a Parts) -> Self {
        let mut needs: BTreeMap<SymbolId, Vec<Need<'a>>> = BTreeMap::new();
        symbols.each_need(|id, need| needs.entry(id).or_default().push(need));
        Self {
            symbols,
            parts,
            needs,
        }
    }

    fn needs(&self, subject: Subject) -> &[Need<'a>] {
        let id = match subject {
            Subject::Declaration(id) => Some(id),
            _ => None,
        };
        let found = id.and_then(|id| self.needs.get(&id));
        found.map_or(&[], Vec::as_slice)
    }

    /// The one subject that declares what `need` names. A value names several.
    fn holder(&self, need: Need<'_>) -> Option<Subject> {
        let id = match need {
            Need::Graph(graph) => return Some(Subject::Graph(graph)),
            Need::Value(_) => return None,
            Need::Class(id)
            | Need::Keeper(id)
            | Need::Function(id)
            | Need::Base(id)
            | Need::Interface(id) => id,
            Need::Overridden(id) | Need::Start { member: id, .. } => {
                let taken = self.symbols.taken(id).map(|(import, _)| import.id);
                let native = || self.symbols.native_member(id).map(|(native, _)| native.id);
                match taken.or_else(native) {
                    Some(declarer) => declarer,
                    None => id,
                }
            }
        };
        Some(Subject::Declaration(id))
    }

    /// What must exist for `subject` to mean anything here.
    fn requirements(&self, subject: Subject) -> Vec<Subject> {
        let mut needs = Vec::new();
        if let Some(graph) = subject.graph()
            && !matches!(subject, Subject::Graph(_))
        {
            needs.push(Subject::Graph(graph));
        }
        let value = self.parts.get(&subject);
        if let Some(graph) = subject.graph()
            && let Some(((source, _), (target, _))) = value.and_then(|value| ends(subject, value))
        {
            needs.push(Subject::Node(graph, target));
            needs.push(Subject::Node(graph, source));
        }
        if let Some(Value::Declaration(Declared::Content(held))) = value {
            needs.extend(held.named().into_iter().map(Subject::Declaration));
        }
        if let (Subject::Node(..), Some(Value::Node { kind, .. })) = (subject, value) {
            needs.extend(kind.mentions().map(Subject::Declaration));
        }
        for need in self.needs(subject) {
            match need {
                Need::Value(held) => {
                    let types = held.data_type().nominals();
                    needs.extend(types.map(Subject::Declaration));
                }
                _ => needs.extend(self.holder(*need)),
            }
        }
        needs
    }

    /// What `other` removed, or changed so that it no longer serves, while
    /// this version came to need it.
    fn used(&self, base: &Parts, other: &Parts, changed: &[Subject]) -> BTreeSet<Subject> {
        let removed = |held: &Subject| base.contains_key(held) && !other.contains_key(held);
        let mut found = BTreeSet::new();
        let mut pending = changed.to_vec();
        while let Some(subject) = pending.pop() {
            for held in self.requirements(subject) {
                if removed(&held) && found.insert(held) {
                    pending.push(held);
                }
            }
        }
        // What only `other` changed, which may no longer serve.
        let altered: Vec<(Subject, Symbols)> = other
            .iter()
            .filter(|(subject, now)| {
                let was = base.get(subject);
                matches!(subject, Subject::Declaration(_))
                    && was.is_some_and(|was| was != *now)
                    && was == self.parts.get(subject)
            })
            .map(|(subject, now)| (*subject, declared(std::iter::once(now))))
            .collect();
        for need in changed.iter().flat_map(|subject| self.needs(*subject)) {
            let holder = self.holder(*need);
            let broken = altered.iter().filter(|(subject, now)| {
                holder.is_none_or(|holder| holder == *subject) && !need.survives(now)
            });
            found.extend(broken.map(|(subject, _)| *subject));
        }
        found
    }

    /// What the removal of `root` in `gone` took with it of `base`: its
    /// members or locals, the bodies of those and what is in them.
    pub(super) fn carried(&self, root: SymbolId, base: &Parts, gone: &Parts) -> BTreeSet<Subject> {
        let mut found = BTreeSet::from([Subject::Declaration(root)]);
        let mut graphs: BTreeSet<GraphId> = BTreeSet::new();
        loop {
            for held in &found {
                graphs.extend(self.needs(*held).iter().filter_map(|need| match need {
                    Need::Graph(graph) => Some(*graph),
                    _ => None,
                }));
            }
            let before = found.len();
            for (subject, value) in self.parts {
                if gone.contains_key(subject) || !base.contains_key(subject) {
                    continue;
                }
                let owned = self.needs(*subject).iter().any(|need| {
                    let owner = matches!(need, Need::Class(_) | Need::Function(_));
                    owner && self.holder(*need).is_some_and(|held| found.contains(&held))
                });
                let inside = match value {
                    Value::Declaration(Declared::Macro(item)) => item.parent,
                    _ => subject.graph(),
                };
                if owned || inside.is_some_and(|graph| graphs.contains(&graph)) {
                    found.insert(*subject);
                }
            }
            if found.len() == before {
                return found;
            }
        }
    }
}

/// Every subject one of two versions removed, or altered, while the other came
/// to need it.
pub(super) fn used(
    base: &Parts,
    sides: [&Version<'_>; 2],
    changed: [Vec<Subject>; 2],
) -> BTreeSet<Subject> {
    let [first, second] = sides;
    let [own, theirs] = changed;
    let mut found = first.used(base, second.parts, &own);
    found.extend(second.used(base, first.parts, &theirs));
    found
}

/// Take `id` out, with the bodies that are only its own.
fn remove(parts: &mut Parts, id: SymbolId) {
    let mut pending = Vec::from([id]);
    while let Some(id) = pending.pop() {
        let graph = match parts.remove(&Subject::Declaration(id)) {
            Some(Value::Declaration(Declared::Function(held))) => held.graph,
            Some(Value::Declaration(Declared::Macro(held))) => held.graph,
            _ => continue,
        };
        parts.remove(&Subject::Graph(graph));
        pending.extend(parts.values().filter_map(|value| match value {
            Value::Declaration(Declared::Macro(item)) if item.parent == Some(graph) => {
                Some(item.id)
            }
            _ => None,
        }));
    }
}

/// Give every declaration what it needs: one that lacks it goes back to what
/// the other side holds of it, and goes where there is nothing to go back to.
fn stand(parts: &mut Parts, sides: [&Parts; 2]) {
    let mut returned = BTreeSet::new();
    loop {
        let symbols = declared(parts.values());
        let mut unmet = BTreeSet::new();
        symbols.each_need(|id, need| {
            let graph = |graph| parts.contains_key(&Subject::Graph(graph));
            if symbols.meet(need, graph).is_err() {
                unmet.insert(id);
            }
        });
        if unmet.is_empty() {
            return;
        }
        for id in unmet {
            let subject = Subject::Declaration(id);
            let held = parts.get(&subject);
            let mut others = sides.iter().filter_map(|side| side.get(&subject));
            let other = others.find(|other| Some(*other) != held);
            match other.filter(|_| returned.insert(id)) {
                Some(other) => {
                    parts.insert(subject, other.clone());
                }
                None => remove(parts, id),
            }
        }
    }
}

/// Drop what the decisions left without what it needs or belongs to, and
/// return the memberships that ended with it.
pub(super) fn prune(parts: &mut Parts, sides: [&Parts; 2]) -> Vec<Loss> {
    stand(parts, sides);
    let present: BTreeSet<Subject> = parts.keys().copied().collect();
    // A node goes with its graph, and what joins or places it goes with it.
    let has_node = |graph: GraphId, node: usize| {
        present.contains(&Subject::Graph(graph)) && present.contains(&Subject::Node(graph, node))
    };
    parts.retain(|subject, value| match (subject, &*value) {
        (Subject::Layout(graph, node), _) => has_node(*graph, *node),
        (Subject::Input(graph, ..) | Subject::Output(graph, ..), value) => ends(*subject, value)
            .is_some_and(|((source, _), (target, _))| {
                has_node(*graph, source) && has_node(*graph, target)
            }),
        (Subject::Node(graph, _) | Subject::Frame(graph, _), _) => {
            present.contains(&Subject::Graph(*graph))
        }
        _ => true,
    });
    let mut detached = Vec::new();
    for (subject, value) in parts.iter_mut() {
        let (Subject::Frame(graph, frame), Value::Frame(record)) = (*subject, value) else {
            continue;
        };
        record.members.retain(|node| {
            let stays = has_node(graph, *node);
            if !stays {
                detached.push(Loss::Membership {
                    graph,
                    frame,
                    node: *node,
                });
            }
            stays
        });
    }
    detached
}
