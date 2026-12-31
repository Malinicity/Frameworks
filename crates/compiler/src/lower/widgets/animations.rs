//! Timelines of a widget, or of the class that makes it, whose tracks, named
//! `Control__property`, key its controls. Such a timeline is played by an
//! `AnimationPlayer` of its name and is not stepped by the object.

use super::{Doc, Natives};
use crate::input::Input;
use crate::ir::{Animation, Class, Qual, Timeline};
use crate::origin::{Origin, Sites};
use std::collections::{BTreeMap, BTreeSet};
use visual::graph::SymbolId;
use visual::semantic::{TrackSort, WidgetNode};

/// What separates the control from its property in the name of a track.
const OF: &str = "__";
const NAMED: &str = "A timeline that keys controls names every track Control__position, Control__size, Control__scale, Control__modulate or Control__visible.";
const NONE: &str = "A track of a timeline names no control of its widget, or a name that two of its controls have.";
const SORT: &str = "A track keeps another value than its property: position, size and scale are Vector2, modulate is Color and visible is Float.";
const TAKEN: &str =
    "The player of a timeline has its name, which a control under the root already has.";
const PLAYED: &str = "A timeline that keys controls is played by the AnimationPlayer of its name: no graph node can take it.";
const TWICE: &str =
    "A widget and the class that makes it each have a timeline of one name: rename one.";

/// The timelines the widget `id` has of its own.
pub(super) fn owned(doc: &Doc<'_>, id: SymbolId, sites: &mut Sites) -> Vec<Timeline> {
    let contents = doc.symbols().contents.iter();
    let held = contents.filter_map(|content| {
        let held = content.timeline().filter(|held| held.owner == id)?;
        let origin = Origin::declaration(doc.authoring.id(), content.id);
        Some(Timeline {
            id: doc.qual(content.id),
            held: held.clone(),
            site: sites.intern(origin),
        })
    });
    held.collect()
}

/// What the documents say of their timelines.
pub(super) struct Sequences {
    names: BTreeMap<Qual, String>,
    /// Those a node of a graph takes.
    taken: BTreeSet<Qual>,
}

impl Sequences {
    pub(super) fn of(input: &Input<'_>, natives: &Natives) -> Self {
        let mut names = BTreeMap::new();
        let mut taken = BTreeSet::new();
        for authoring in input.documents() {
            let doc = Doc::new(authoring, natives);
            for content in &doc.symbols().contents {
                if content.timeline().is_some() {
                    names.insert(doc.qual(content.id), String::from(&*content.name));
                }
            }
            let sessions = authoring
                .graphs()
                .filter_map(|(graph, _)| authoring.session(graph));
            let nodes = sessions.flat_map(|session| session.graph().nodes());
            taken.extend(
                nodes
                    .filter_map(|node| node.kind().symbol())
                    .map(|id| doc.qual(id)),
            );
        }
        Self { names, taken }
    }

    /// Take from `class` the timelines that key the controls `nodes`. Those the
    /// widget has of its own, `owned`, do nothing but key them.
    pub(super) fn keyed(
        &self,
        class: &mut Class,
        (nodes, owned): (&[WidgetNode], &[Timeline]),
    ) -> Result<Vec<Animation>, &'static str> {
        let held = std::mem::take(&mut class.timelines);
        let (keyed, stepped): (Vec<Timeline>, Vec<Timeline>) =
            held.into_iter().partition(|timeline| {
                let mut tracks = timeline.held.tracks.iter();
                tracks.any(|track| track.name.contains(OF))
            });
        class.timelines = stepped;
        let mut names = BTreeSet::new();
        keyed
            .into_iter()
            .chain(owned.iter().cloned())
            .map(|timeline| {
                let made = self.animation(timeline, nodes)?;
                if !names.insert(made.name.clone()) {
                    return Err(TWICE);
                }
                Ok(made)
            })
            .collect()
    }

    fn animation(&self, held: Timeline, nodes: &[WidgetNode]) -> Result<Animation, &'static str> {
        if self.taken.contains(&held.id) {
            return Err(PLAYED);
        }
        let name = self.names.get(&held.id).ok_or(NAMED)?.clone();
        let root = nodes.first().map(|node| node.id);
        let mut under = nodes.iter().filter(|node| node.parent == root);
        if under.any(|node| *node.name == *name) {
            return Err(TAKEN);
        }
        let mut keyed = Vec::new();
        for track in &held.held.tracks {
            let (control, property) = track.name.rsplit_once(OF).ok_or(NAMED)?;
            let sort = match property {
                "position" | "size" | "scale" => TrackSort::Plane,
                "modulate" => TrackSort::Color,
                "visible" => TrackSort::Float,
                _ => return Err(NAMED),
            };
            if track.sort != sort {
                return Err(SORT);
            }
            keyed.push((path(nodes, control).ok_or(NONE)?, String::from(property)));
        }
        Ok(Animation {
            name,
            held: held.held,
            keyed,
        })
    }
}

/// The way from the root to the only control called `name`.
fn path(nodes: &[WidgetNode], name: &str) -> Option<String> {
    let mut found = nodes.iter().filter(|node| &*node.name == name);
    let (Some(node), None) = (found.next(), found.next()) else {
        return None;
    };
    let mut names = Vec::new();
    let mut held = Some(node);
    while let Some((node, parent)) = held.and_then(|node| Some((node, node.parent?))) {
        names.push(&*node.name);
        held = nodes.iter().find(|above| above.id == parent);
    }
    names.reverse();
    Some(if names.is_empty() {
        String::from(".")
    } else {
        names.join("/")
    })
}
