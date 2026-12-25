//! A variable dragged from the project tree onto the graph (canon UX-C07):
//! released over the canvas it becomes a read or a write, and released on a
//! pin it also connects to it.

use crate::studio::wires::{Choice, Offer, Place};
use crate::studio::{GraphTab, Studio};
use iced::keyboard::Modifiers;
use visual::graph::{End, Endpoint, GraphError, Kind, Revision, Rewire, SymbolId};
use visual::semantic::{Access, Scope};

const READ_ONLY: &str = "This value is only read";

/// Where on the graph a carried variable was let go.
#[derive(Clone, Copy, Debug)]
pub struct Landing {
    pub tab: GraphTab,
    pub revision: Revision,
    pub place: Place,
    /// The pin it was let go on, and whether that pin is an output.
    pub pin: Option<(Endpoint, bool)>,
    pub modifiers: Modifiers,
}

impl Studio {
    /// Do what letting the carried variable go asks for: nothing when it was
    /// let go away from the canvas.
    pub(super) fn land(&mut self, landing: Option<Landing>) {
        let Some(variable) = self.declarations.carried.take() else {
            return;
        };
        let Some(landing) = landing else {
            return;
        };
        if landing.tab != self.workspace.active || landing.revision != self.session().revision() {
            self.status = GraphError::StaleRevision.message();
            return;
        }
        let at = landing.place.position;
        let writable = self.writable(variable);
        match landing.pin {
            // A pin decides: an output gives the value to be written, an
            // input asks for the value to be read.
            Some((_, true)) if !writable => self.status = READ_ONLY,
            Some((pin, output)) => {
                let end = End::At(pin);
                let (kind, link) = if output {
                    (Kind::Set(variable), (end, End::Placed))
                } else {
                    (Kind::Get(variable), (End::Placed, end))
                };
                let rewire = Rewire {
                    link: Vec::from([link]),
                    ..Rewire::default()
                };
                if let Err(error) = self.rewire(Some((kind, at)), &rewire) {
                    self.status = error.message();
                }
            }
            None if landing.modifiers.control() => self.place(Kind::Get(variable), at),
            None if landing.modifiers.alt() && writable => self.place(Kind::Set(variable), at),
            None if landing.modifiers.alt() => self.status = READ_ONLY,
            None => self.offer_access(variable, landing.place),
        }
    }

    /// Whether a graph of this document may write `variable`.
    pub(in crate::studio) fn writable(&self, variable: SymbolId) -> bool {
        self.authoring().is_some_and(|authoring| {
            let symbols = authoring.symbols();
            // A value of the document is a constant, whatever an older one says.
            let mut held = symbols.variables.iter();
            !held.any(|held| held.id == variable && held.scope == Scope::Member)
                && symbols.access(variable) != Some(Access::ReadOnly)
        })
    }

    fn offer_access(&mut self, variable: SymbolId, place: Place) {
        let Some(authoring) = self.authoring() else {
            return;
        };
        let mut held = authoring.symbols().variables.iter();
        let Some(name) = held
            .find(|held| held.id == variable)
            .map(|held| held.name.to_string())
        else {
            return;
        };
        let choice = |verb: &str, kind| Choice::of([verb, name.as_str()].concat(), kind);
        let mut choices = Vec::from([choice("Get ", Kind::Get(variable))]);
        if self.writable(variable) {
            choices.push(choice("Set ", Kind::Set(variable)));
        }
        let tab = self.workspace.active;
        let revision = self.session().revision();
        self.offer = Some(Offer::settled(tab, revision, place, "Variable", choices));
    }
}
