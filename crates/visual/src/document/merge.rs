//! Semantic differences between versions of one document, and their three-way
//! merge.
//!
//! Versions are compared by identity, never as text. A [`Proposal`] takes what
//! only one side changed, and leaves what both changed differently as a
//! [`Conflict`] for a person to decide. It produces a document; publishing it
//! is the authority's business.

mod natives;
mod needs;
mod rebase;
mod subjects;

pub use subjects::Subject;

use super::{DocumentData, GraphId, Problem};
use crate::semantic::share;
use needs::{Version, prune};
use std::borrow::Cow;
use std::collections::BTreeSet;
use subjects::{Parts, put_together, take_apart};

/// What happened to a subject between two versions.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Edited {
    Added,
    Removed,
    Changed,
}

impl Edited {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Added => "Added",
            Self::Removed => "Removed",
            Self::Changed => "Changed",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Difference {
    pub subject: Subject,
    pub edited: Edited,
}

fn compare(before: &Parts, after: &Parts) -> Vec<Difference> {
    let subjects: BTreeSet<Subject> = before.keys().chain(after.keys()).copied().collect();
    let difference = |subject: Subject| {
        let edited = match (before.get(&subject), after.get(&subject)) {
            (None, Some(_)) => Edited::Added,
            (Some(_), None) => Edited::Removed,
            (Some(old), Some(new)) if old != new => Edited::Changed,
            _ => return None,
        };
        Some(Difference { subject, edited })
    };
    subjects.into_iter().filter_map(difference).collect()
}

/// Everything that differs between `before` and `after`, in a stable order:
/// declarations, then graphs, nodes, layout, connections and frames.
pub fn differences(before: &DocumentData, after: &DocumentData) -> Vec<Difference> {
    compare(&take_apart(before), &take_apart(after))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Side {
    Local,
    External,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Reason {
    /// Both sides changed it, differently.
    BothChanged,
    /// One side deleted it and the other changed it.
    DeletedAndChanged,
    /// One side deleted it and the other started using it.
    DeletedAndUsed,
}

impl Reason {
    pub const fn message(self) -> &'static str {
        match self {
            Self::BothChanged => "Changed differently on both sides.",
            Self::DeletedAndChanged => "Deleted on one side and changed on the other.",
            Self::DeletedAndUsed => "Deleted on one side and used by new content on the other.",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Conflict {
    pub subject: Subject,
    pub reason: Reason,
}

/// Something a merge takes away without either side having deleted it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Loss {
    /// Content that belonged to something the merge removes.
    Content(Subject),
    /// A node that a frame which stays no longer groups, because the merge
    /// removes the node.
    Membership {
        graph: GraphId,
        frame: usize,
        node: usize,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MergeError {
    /// The versions are not of the same document.
    DifferentDocument,
    /// A decision is missing for at least one conflict.
    Undecided,
    /// The identities both sides used cannot all be kept apart.
    Exhausted,
    /// What the decisions leave is not a document that could be read back.
    Refused(Problem),
}

impl MergeError {
    pub const fn message(self) -> &'static str {
        match self {
            Self::DifferentDocument => "That file is a different document.",
            Self::Undecided => "Choose a side for every conflict before merging.",
            Self::Exhausted => {
                "The two versions have used more identities than one document can number."
            }
            Self::Refused(problem) => problem.message(),
        }
    }
}

/// A merge that has been worked out and not yet applied.
#[derive(Clone, Debug)]
pub struct Proposal {
    local: DocumentData,
    external: DocumentData,
    base: Parts,
    ours: Parts,
    theirs: Parts,
    incoming: Vec<Difference>,
    conflicts: Vec<Conflict>,
}

impl Proposal {
    /// Work out how `external` merges into `local`, given the version `base`
    /// they both started from. Changes nothing.
    pub fn new(
        base: &DocumentData,
        local: &DocumentData,
        external: &DocumentData,
    ) -> Result<Self, MergeError> {
        if base.id != local.id || base.id != external.id {
            return Err(MergeError::DifferentDocument);
        }
        let mut external = rebase::rebased(base, local, external)?;
        let mut local = local.clone();
        natives::united(&base.symbols, &mut local, &mut external);
        let mut base = Cow::Borrowed(base);
        let newer = [&local, &external].map(|held| &held.symbols.unknown);
        if newer.iter().any(|held| **held != base.symbols.unknown) {
            share(&mut [base.to_mut(), &mut local, &mut external]);
        }
        let (base, ours, theirs) = (take_apart(&base), take_apart(&local), take_apart(&external));
        let local_changes = compare(&base, &ours);
        let external_changes = compare(&base, &theirs);
        let mut conflicts: Vec<Conflict> = Vec::new();
        let mut incoming = Vec::new();
        for change in external_changes {
            let subject = change.subject;
            let same = local_changes.iter().find(|own| own.subject == subject);
            match same {
                None => incoming.push(change),
                Some(_) if ours.get(&subject) == theirs.get(&subject) => {}
                Some(own) => {
                    let deleted = own.edited == Edited::Removed || change.edited == Edited::Removed;
                    let reason = if deleted {
                        Reason::DeletedAndChanged
                    } else {
                        Reason::BothChanged
                    };
                    conflicts.push(Conflict { subject, reason });
                }
            }
        }
        let mut proposal = Self {
            local,
            external,
            base,
            ours,
            theirs,
            incoming,
            conflicts,
        };
        proposal.lift_layout_conflicts();
        proposal.find_dangling();
        Ok(proposal)
    }

    /// Moving a node that the other side deleted is a disagreement about the
    /// node: its position alone cannot be kept.
    fn lift_layout_conflicts(&mut self) {
        for conflict in &mut self.conflicts {
            if let Subject::Layout(graph, node) = conflict.subject
                && conflict.reason == Reason::DeletedAndChanged
            {
                conflict.subject = Subject::Node(graph, node);
            }
        }
        self.conflicts.sort_by_key(|conflict| conflict.subject);
        self.conflicts.dedup_by_key(|conflict| conflict.subject);
    }

    /// Each version with what its declarations need, the local one first.
    fn versions(&self) -> [Version<'_>; 2] {
        [
            Version::new(&self.local.symbols, &self.ours),
            Version::new(&self.external.symbols, &self.theirs),
        ]
    }

    /// What went with the removal of the declaration `subject` is about, on
    /// whichever side removed it. It is decided with the declaration.
    fn carried(&self, versions: &[Version<'_>; 2], subject: Subject) -> BTreeSet<Subject> {
        let Subject::Declaration(id) = subject else {
            return BTreeSet::new();
        };
        let [ours, theirs] = versions;
        let (kept, gone) = match (self.ours.get(&subject), self.theirs.get(&subject)) {
            (Some(_), None) => (ours, &self.theirs),
            (None, Some(_)) => (theirs, &self.ours),
            _ => return BTreeSet::new(),
        };
        let mut carried = kept.carried(id, &self.base, gone);
        carried.remove(&subject);
        carried
    }

    /// A node or declaration that one side removed or altered while the other
    /// added something that needs it.
    fn find_dangling(&mut self) {
        let changed = |parts: &Parts| {
            let changes = compare(&self.base, parts).into_iter();
            let kept = changes.filter(|change| change.edited != Edited::Removed);
            kept.map(|change| change.subject).collect()
        };
        let versions = self.versions();
        let [ours, theirs] = &versions;
        let sides = [changed(&self.ours), changed(&self.theirs)];
        let needed = needs::used(&self.base, [ours, theirs], sides);
        let asked = self.conflicts.iter().map(|found| found.subject);
        let carried: BTreeSet<Subject> = asked
            .chain(needed.iter().copied())
            .flat_map(|subject| self.carried(&versions, subject))
            .collect();
        drop(versions);
        for subject in needed.difference(&carried).copied() {
            if !self.conflicts.iter().any(|found| found.subject == subject) {
                self.conflicts.push(Conflict {
                    subject,
                    reason: Reason::DeletedAndUsed,
                });
            }
        }
        let conflicts = &self.conflicts;
        self.incoming.retain(|change| {
            !conflicts
                .iter()
                .any(|found| found.subject == change.subject)
        });
        self.conflicts.sort_by_key(|conflict| conflict.subject);
    }

    /// The external content with the identities it has in the result. What
    /// the differences and conflicts refer to is found here or in the local
    /// document.
    pub fn external(&self) -> &DocumentData {
        &self.external
    }

    /// External changes that merge without a decision.
    pub fn incoming(&self) -> &[Difference] {
        &self.incoming
    }

    /// What needs a decision, in a stable order.
    pub fn conflicts(&self) -> &[Conflict] {
        &self.conflicts
    }

    /// What the decisions would take away without either side having deleted
    /// it.
    pub fn consequences(&self, decisions: &[Side]) -> Result<Vec<Loss>, MergeError> {
        let chosen = self.combined(decisions)?;
        let mut merged = chosen.clone();
        let detached = prune(&mut merged, [&self.ours, &self.theirs]);
        // A position goes with its node and is not a loss of its own, and a
        // frame that only loses members is told by them.
        let lost = chosen.iter().filter(|(subject, value)| match subject {
            Subject::Layout(..) => false,
            Subject::Frame(..) => !merged.contains_key(subject),
            _ => merged.get(subject) != Some(*value),
        });
        let lost = lost.map(|(subject, _)| Loss::Content(*subject));
        Ok(lost.chain(detached).collect())
    }

    /// The merged document, given a side for each conflict in the order of
    /// [`Proposal::conflicts`]. It can always be read back: what no decision
    /// covers, such as two additions of one name, refuses the merge.
    pub fn resolve(&self, decisions: &[Side]) -> Result<DocumentData, MergeError> {
        let mut merged = self.combined(decisions)?;
        prune(&mut merged, [&self.ours, &self.theirs]);
        let merged = put_together(&merged, &self.local, &self.external)?;
        merged.admit().map_err(MergeError::Refused)?;
        Ok(merged)
    }

    /// What both sides and the decisions leave, before anything that lost
    /// what it belonged to is dropped.
    fn combined(&self, decisions: &[Side]) -> Result<Parts, MergeError> {
        if decisions.len() != self.conflicts.len() {
            return Err(MergeError::Undecided);
        }
        let mut merged = self.ours.clone();
        let mut take = |subject: Subject, from: &Parts| match from.get(&subject) {
            Some(value) => {
                merged.insert(subject, value.clone());
            }
            None => {
                merged.remove(&subject);
            }
        };
        for change in &self.incoming {
            take(change.subject, &self.theirs);
        }
        let versions = self.versions();
        for (conflict, side) in self.conflicts.iter().zip(decisions) {
            let from = match side {
                Side::Local => &self.ours,
                Side::External => &self.theirs,
            };
            take(conflict.subject, from);
            for carried in self.carried(&versions, conflict.subject) {
                let asked = self.conflicts.iter().any(|held| held.subject == carried);
                if !asked {
                    take(carried, from);
                }
            }
            // Where a node stands goes with the decision about the node.
            if let Subject::Node(graph, node) = conflict.subject {
                take(Subject::Layout(graph, node), from);
            }
        }
        Ok(merged)
    }
}
