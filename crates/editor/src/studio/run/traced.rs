//! What a Debug run records of its waits and costs, and says of its ability
//! systems while they are shown, as the interface holds it. A Release build
//! records nothing.
//!
//! The thread of the session leaves what it reads in a [`Feed`] and sends a
//! notice. The interface takes it on the notice, at every stop and as the run
//! ends, so that nothing read last is lost. It stays until the next run.

use super::sites::Sites;
use crate::studio::build::Target;
use debugger::{Cost, Inspecting, Inspection, Profile, WaitEvent, WaitKind, Waiting, merged};
use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};

/// The most events of waits listed, and the most kept before they are taken.
pub(super) const KEPT: usize = 4096;

/// What a session has read and the interface has not taken.
#[derive(Default)]
pub(super) struct Feed {
    waits: Mutex<Waiting>,
    /// Only the newest profile says anything: each holds the whole run.
    profile: Mutex<Option<Profile>>,
    /// What the session is asked to read of the ability systems.
    pub(super) asked: Arc<Inspecting>,
    /// Only the newest reading says anything.
    inspection: Mutex<Option<Inspection>>,
}

impl Feed {
    /// Take all of `found`, keeping the newest [`KEPT`] events. `false` leaves
    /// it where it is, for a later look.
    pub(super) fn waited(&self, found: &mut Waiting) -> bool {
        let Ok(mut held) = self.waits.lock() else {
            return false;
        };
        held.events.append(&mut found.events);
        held.dropped += std::mem::take(&mut found.dropped);
        let over = held.events.len().saturating_sub(KEPT);
        held.events.drain(..over);
        held.dropped += over as u64;
        true
    }

    pub(super) fn costed(&self, profile: Profile) {
        if let Ok(mut held) = self.profile.lock() {
            *held = Some(profile);
        }
    }

    pub(super) fn inspected(&self, found: Inspection) {
        if let Ok(mut held) = self.inspection.lock() {
            *held = Some(found);
        }
    }

    fn taken(&self) -> (Waiting, Option<Profile>) {
        // A lock a thread died holding gives nothing.
        let mut waits = Waiting::default();
        if let Ok(mut held) = self.waits.lock() {
            std::mem::swap(&mut waits, &mut held);
        }
        let profile = self.profile.lock().ok().and_then(|mut held| held.take());
        (waits, profile)
    }
}

/// What the rows of the profiler are.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Scope {
    #[default]
    Nodes,
    Functions,
    Graphs,
    Classes,
}

impl Scope {
    pub(in crate::studio) const ALL: [Self; 4] =
        [Self::Nodes, Self::Functions, Self::Graphs, Self::Classes];

    pub(in crate::studio) const fn label(self) -> &'static str {
        match self {
            Self::Nodes => "Nodes",
            Self::Functions => "Functions",
            Self::Graphs => "Graphs",
            Self::Classes => "Classes",
        }
    }
}

/// What one node, function, graph or class cost.
pub(in crate::studio) struct Row {
    /// For a class row, its name and the document that declares it.
    pub class: Option<(String, u128)>,
    /// Where it leads; none for a site no node stands for.
    pub target: Option<Target>,
    /// Whether it is what continues a function after a wait.
    pub continuation: bool,
    pub cost: Cost,
}

#[derive(Default)]
pub struct Traced {
    pub(super) feed: Arc<Feed>,
    /// The run this is of, which its notices name.
    pub(super) token: u64,
    /// Whether that run records anything.
    pub(in crate::studio) recorded: bool,
    /// Oldest first.
    pub(in crate::studio) events: VecDeque<WaitEvent>,
    /// Events that were written over in the game or left this list.
    pub(in crate::studio) dropped: u64,
    /// The site of the wait that armed each continuation still listed.
    armed: BTreeMap<u64, u32>,
    /// The continuation whose lines are marked.
    pub(in crate::studio) chosen: Option<u64>,
    pub(in crate::studio) profile: Option<Profile>,
    /// What the game last said of its ability systems.
    pub(in crate::studio) inspection: Option<Inspection>,
    /// The node of the system chosen to be read; none follows the selected
    /// instance.
    pub(in crate::studio) choice: Option<u64>,
    nodes: Vec<Row>,
    functions: Vec<Row>,
    graphs: Vec<Row>,
    classes: Vec<Row>,
}

impl Traced {
    pub(super) fn new(token: u64, recorded: bool) -> Self {
        Self {
            token,
            recorded,
            ..Self::default()
        }
    }

    /// Say whether the ability systems of this game are on screen, `selected`
    /// being the instance its breakpoints stop for.
    pub(super) fn ask(&self, shown: bool, selected: Option<u64>) {
        let instance = match (self.choice, selected) {
            (Some(held), _) | (None, Some(held)) => held,
            (None, None) => 0,
        };
        self.feed.asked.ask(shown && self.recorded, instance);
    }

    /// Take what the session left.
    pub(super) fn take(&mut self, sites: &Sites) {
        let found = self.feed.inspection.lock().ok();
        if let Some(found) = found.and_then(|mut held| held.take()) {
            self.inspection = Some(found);
        }
        let (waits, profile) = self.feed.taken();
        self.dropped += waits.dropped;
        for event in waits.events {
            if event.kind == WaitKind::Armed {
                self.armed.insert(event.token, event.site);
            }
            self.events.push_back(event);
        }
        while self.events.len() > KEPT {
            if let Some(left) = self.events.pop_front() {
                self.dropped += 1;
                if left.kind == WaitKind::Armed {
                    self.armed.remove(&left.token);
                }
            }
        }
        if let Some(profile) = profile {
            self.nodes = node_rows(&profile, sites);
            self.functions = function_rows(&profile, sites);
            self.graphs = graph_rows(&profile, sites);
            self.classes = class_rows(&profile, sites);
            self.profile = Some(profile);
        }
    }

    /// The site of the wait that armed the continuation `token`.
    pub(in crate::studio) fn site_of(&self, token: u64) -> Option<u32> {
        self.armed.get(&token).copied()
    }

    /// The rows of `scope`, the costliest first.
    pub(in crate::studio) fn rows(&self, scope: Scope) -> &[Row] {
        match scope {
            Scope::Nodes => &self.nodes,
            Scope::Functions => &self.functions,
            Scope::Graphs => &self.graphs,
            Scope::Classes => &self.classes,
        }
    }
}

fn costliest(mut rows: Vec<Row>) -> Vec<Row> {
    rows.sort_by_key(|row| std::cmp::Reverse(row.cost.total_ns));
    rows
}

/// A node written in several places is one row.
fn node_rows(profile: &Profile, sites: &Sites) -> Vec<Row> {
    let mut rows = Vec::new();
    let found = profile
        .nodes
        .iter()
        .filter_map(|held| match sites.target_at(held.site) {
            Some(Target::Node {
                document,
                graph,
                node,
            }) => Some(((document, graph, node), &held.cost)),
            target => {
                rows.push(Row {
                    class: None,
                    target,
                    continuation: false,
                    cost: held.cost.clone(),
                });
                None
            }
        });
    let nodes = merged(found);
    rows.extend(
        nodes
            .into_iter()
            .map(|((document, graph, node), cost)| Row {
                class: None,
                target: Some(Target::Node {
                    document,
                    graph,
                    node,
                }),
                continuation: false,
                cost,
            }),
    );
    costliest(rows)
}

fn function_rows(profile: &Profile, sites: &Sites) -> Vec<Row> {
    let rows = profile.functions.iter().map(|held| Row {
        class: None,
        target: sites.target_at(held.entry),
        continuation: sites.resumes(held.entry),
        cost: held.cost.clone(),
    });
    costliest(rows.collect())
}

fn graph_rows(profile: &Profile, sites: &Sites) -> Vec<Row> {
    let found = profile.functions.iter().filter_map(|held| {
        let Some(Target::Node {
            document, graph, ..
        }) = sites.target_at(held.entry)
        else {
            return None;
        };
        Some(((document, graph), &held.cost))
    });
    let rows = merged(found)
        .into_iter()
        .map(|((document, graph), cost)| Row {
            class: None,
            target: Some(Target::Graph {
                document,
                graph,
                at: None,
            }),
            continuation: false,
            cost,
        });
    costliest(rows.collect())
}

/// What the functions run by the instances of each class cost, each with what
/// it calls. What is inherited counts for the class of the instance.
fn class_rows(profile: &Profile, sites: &Sites) -> Vec<Row> {
    let found = profile
        .functions
        .iter()
        .filter_map(|held| Some((sites.class_of(held.number)?, &held.cost)));
    let rows = merged(found).into_iter().filter_map(|(class, cost)| {
        let class = sites.class(class)?;
        Some(Row {
            class: Some((class.name.clone(), class.document)),
            target: None,
            continuation: false,
            cost,
        })
    });
    costliest(rows.collect())
}
