//! What the graph shows of a run: every wire carries dots while the game is
//! alive and what execution has been through is brighter, held still while it
//! is stopped and put out when it ends.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};
use visual::document::GraphId;
use visual::graph::{EdgeId, NodeId};

/// A node of an open document.
pub(crate) type Spot = (u128, GraphId, NodeId);
/// A wire of an open document.
type Strand = (u128, GraphId, EdgeId);

/// The brightness a mark keeps once execution has moved on, which tells what
/// the run has been through from what it is going through now.
const RESTING: f32 = 0.625;
/// The brightness of a wire execution has not been through in this run.
const IDLE: f32 = 0.35;

#[derive(Default)]
pub(crate) struct Lit {
    /// The number of the last arrival at each node, and when it was heard.
    nodes: BTreeMap<Spot, (u64, Instant)>,
    wires: BTreeMap<Strand, Instant>,
    arrivals: u64,
    fade: Duration,
    /// When the run that is alive began, which what travels is timed from.
    born: Option<Instant>,
    /// The moment everything is seen at while the game is stopped.
    held: Option<Instant>,
    /// Arrivals that were written over before they were heard.
    pub(crate) dropped: u64,
}

impl Lit {
    /// The marks of a run that begins now, which dim over `fade` once
    /// execution has moved on.
    pub(crate) fn new(fade: Duration) -> Self {
        Self {
            fade,
            born: Some(Instant::now()),
            ..Self::default()
        }
    }

    pub(crate) fn set_fade(&mut self, fade: Duration) {
        self.fade = fade;
    }

    /// Keep what is lit as it is at `at`, or let it fade again.
    pub(crate) fn hold(&mut self, at: Option<Instant>) {
        self.held = at;
    }

    /// Put everything out, as when the game that lit it is over.
    pub(crate) fn clear(&mut self) {
        self.nodes.clear();
        self.wires.clear();
        self.born = None;
        self.held = None;
    }

    /// Execution arrived at `spot`, which the wires of `feeds` lead into,
    /// each from its own node. The wire it came through is the one from the
    /// node it was at most lately.
    pub(crate) fn arrive(&mut self, spot: Spot, feeds: &[(EdgeId, NodeId)], at: Instant) {
        let (document, graph, _) = spot;
        let came = feeds
            .iter()
            .filter_map(|(wire, from)| {
                let (number, heard) = self.nodes.get(&(document, graph, *from))?;
                (at.saturating_duration_since(*heard) < self.fade).then_some((*number, *wire))
            })
            .max_by_key(|(number, _)| *number);
        if let Some((_, wire)) = came {
            self.wires.insert((document, graph, wire), at);
        }
        self.arrivals += 1;
        self.nodes.insert(spot, (self.arrivals, at));
    }

    /// How brightly something last passed through at `heard` shows at `now`,
    /// from one while it is new down to what it stays at for the rest of the
    /// run. A fade of nothing shows nothing.
    fn strength(&self, heard: Instant, now: Instant) -> Option<f32> {
        if self.fade.is_zero() {
            return None;
        }
        let seen = match self.held {
            Some(held) => held,
            None => now,
        };
        let age = seen.saturating_duration_since(heard);
        let new = (1.0 - age.as_secs_f32() / self.fade.as_secs_f32()).max(0.0);
        Some(RESTING + (1.0 - RESTING) * new)
    }

    /// How far along its way to the next place a travelling dot is at `now`,
    /// from zero to one. Nothing moves while the game is stopped.
    pub(crate) fn travelled(&self, now: Instant) -> f32 {
        let (Some(born), None) = (self.born, self.held) else {
            return 0.0;
        };
        (now.saturating_duration_since(born).as_secs_f32() * 2.0).fract()
    }

    pub(crate) fn nodes(
        &self,
        document: u128,
        graph: GraphId,
        now: Instant,
    ) -> impl Iterator<Item = (NodeId, f32)> + '_ {
        let held = self.nodes.iter();
        held.filter_map(move |((of, within, node), (_, heard))| {
            (*of == document && *within == graph)
                .then(|| self.strength(*heard, now))
                .flatten()
                .map(|strength| (*node, strength))
        })
    }

    pub(crate) fn wires(
        &self,
        document: u128,
        graph: GraphId,
        now: Instant,
    ) -> impl Iterator<Item = (EdgeId, f32)> + '_ {
        let held = self.wires.iter();
        held.filter_map(move |((of, within, wire), heard)| {
            (*of == document && *within == graph)
                .then(|| self.strength(*heard, now))
                .flatten()
                .map(|strength| (*wire, strength))
        })
    }

    /// How brightly the wires execution has not been through show: none when
    /// no run is alive or the highlight is off.
    pub(crate) fn idle(&self) -> Option<f32> {
        (self.born.is_some() && !self.fade.is_zero()).then_some(IDLE)
    }

    /// Whether execution has been through this wire in the run.
    pub(crate) fn through(&self, document: u128, graph: GraphId, wire: EdgeId) -> bool {
        self.wires.contains_key(&(document, graph, wire))
    }

    /// Whether the picture still changes on its own: the dots travel for as
    /// long as the run is alive and not stopped.
    pub(crate) fn animating(&self, _: Instant) -> bool {
        self.held.is_none() && self.idle().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dots_travel_from_the_start_of_a_run_to_its_end() {
        let second = Duration::from_secs(1);
        let mut lit = Lit::new(second);
        let now = Instant::now();
        // Before anything has been heard, and long after.
        assert_eq!(lit.idle(), Some(IDLE));
        assert!(lit.animating(now + second * 600));
        assert!(lit.travelled(now + second / 4) > 0.0);
        lit.hold(Some(now));
        assert!(!lit.animating(now));
        assert_eq!(lit.travelled(now + second / 4), 0.0);
        lit.hold(None);
        lit.set_fade(Duration::ZERO);
        assert_eq!(lit.idle(), None);
        assert!(!lit.animating(now));
        lit.set_fade(second);
        lit.clear();
        assert_eq!(lit.idle(), None);
        assert!(!lit.animating(now));
        assert_eq!(Lit::default().idle(), None);
    }
}
