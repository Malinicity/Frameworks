//! A spatial query. Each change is one refactor of the whole query, so each is
//! one step of history.

use crate::studio::Studio;
use visual::semantic::{ContentError, Held, Measure, Query, QueryField};

#[derive(Clone, Debug)]
pub enum Msg {
    Type(QueryField, String),
    Commit(QueryField),
    /// A word chosen for a field, which takes effect at once.
    Set(QueryField, &'static str),
    AddTest(&'static str),
    Remove(usize),
    /// Change places with the test before or after it.
    Shift(usize, bool),
}

#[derive(Default)]
pub struct State {
    pub typed: Option<(QueryField, String)>,
}

impl State {
    /// What the field shows: what is typed in it, or else what `query` says it
    /// is, `held` being its number.
    pub fn text(&self, query: &Query, part: QueryField, held: String) -> String {
        match &self.typed {
            Some((typed, text)) if *typed == part => text.clone(),
            _ => query.said(part, held),
        }
    }
}

impl Studio {
    fn alter_query(
        &mut self,
        status: &'static str,
        change: impl FnOnce(&mut Query) -> Result<(), ContentError>,
    ) -> bool {
        self.alter(status, |held| match held {
            Held::Query(query) => change(query).map_err(ContentError::message),
            Held::Table(_)
            | Held::Timeline(_)
            | Held::Dialogue(_)
            | Held::StateTree(_)
            | Held::Widget(_)
            | Held::Animation(_) => Ok(()),
        })
    }

    pub(super) fn query_message(&mut self, message: Msg) {
        match message {
            Msg::Type(part, text) => self.contents.query.typed = Some((part, text)),
            Msg::Commit(part) => {
                let typed = self.contents.query.typed.take();
                let Some((_, text)) = typed.filter(|(held, _)| *held == part) else {
                    return;
                };
                if !self.alter_query("Query changed", |query| query.set(part, &text)) {
                    // What was refused stays typed, beside the reason.
                    self.contents.query.typed = Some((part, text));
                }
            }
            Msg::Set(part, word) => {
                self.contents.query.typed = None;
                self.alter_query("Query changed", |query| query.set(part, word));
            }
            Msg::AddTest(word) => {
                self.alter_query("Test added", |query| query.add_test(word));
            }
            Msg::Remove(at) => {
                self.contents.query.typed = None;
                self.alter_query("Test deleted · Ctrl+Z restores it", |query| {
                    query.remove_test(at)
                });
            }
            Msg::Shift(at, earlier) => {
                self.contents.query.typed = None;
                self.alter_query("Test moved", |query| query.shift_test(at, earlier));
            }
        }
    }
}

pub const fn title(what: Measure) -> &'static str {
    match what {
        Measure::Distance => "Distance",
        Measure::Height => "Height",
        Measure::Path => "Path length",
        Measure::Visible => "Visible",
        Measure::Free => "Room",
        Measure::Project => "Project to navigation",
    }
}

/// The work a test of each class asks of the engine.
const COSTS: [&str; 4] = ["arithmetic", "overlap", "ray", "path"];

/// The order the tests run in, which is not the order they are written in:
/// what each costs, whether it drops points or scores them, and the barriers.
pub fn runs_as(query: &Query) -> String {
    let steps: Vec<String> = query
        .effective()
        .map(|(test, class)| {
            let scored =
                !matches!(test.what, Measure::Free | Measure::Visible) && test.weight.get() > 0.0;
            let does = match test.what {
                Measure::Project => String::from("barrier"),
                _ => {
                    let cost = COSTS.get(usize::from(class)).map_or("", |held| *held);
                    let what = if scored { "scores" } else { "filters" };
                    [cost, ", ", what].concat()
                }
            };
            [title(test.what), " (", &does, ")"].concat()
        })
        .collect();
    if steps.is_empty() {
        return String::from("Runs as: no test, so every point stands.");
    }
    ["Runs as: ", &steps.join(", then "), "."].concat()
}
