//! Nested tag conditions, written as the queries a tree is bound with, and the
//! effects its states hold.

use super::{Tree, arms, method, quoted, slice, text};
use crate::states::Words;
use visual::semantic::{TagAsk, TagGroup, TreeState};

impl Tree<'_> {
    /// The number of the query of the state at `at`, counted in order among
    /// those that nest conditions.
    pub(super) fn query_of(&self, at: usize) -> usize {
        let before = self.states.iter().take(at);
        before.filter(|state| !state.groups.is_empty()).count()
    }

    /// The methods for what only some trees say: nothing for the others.
    pub(super) fn scoped(&self) -> String {
        let mut out = String::new();
        let nested = self.states.iter().filter(|state| !state.groups.is_empty());
        let queries: Vec<String> = nested.map(|state| self.asked(state)).collect();
        if !queries.is_empty() {
            let listed = slice(queries.into_iter());
            out.push_str(&method(
                "tag_queries(&self) -> &'static [TagAsks]",
                &text(&["        ", &listed, "\n"]),
            ));
        }
        let held = self.states.iter().enumerate().filter_map(|(at, state)| {
            let names = slice(state.effects.iter().map(|name| quoted(name)));
            (!state.effects.is_empty()).then(|| (at.to_string(), names))
        });
        let held: Vec<(String, String)> = held.collect();
        if !held.is_empty() {
            out.push_str(&method(
                "held_effects(&self, state: StateId) -> &'static [&'static str]",
                &arms("state.0", held, "&[]"),
            ));
        }
        out
    }

    fn asked(&self, state: &TreeState) -> String {
        self.query(state.matching, &state.requires, &state.groups)
    }

    fn query(&self, matching: TagAsk, tags: &[Box<str>], groups: &[TagGroup]) -> String {
        let operator = match matching {
            TagAsk::All => "Operator::AllOf",
            TagAsk::Any => "Operator::AnyOf",
            TagAsk::Absent => "Operator::NoneOf",
        };
        let places = tags
            .iter()
            .map(|tag| Words::number(&self.words.tags, tag).to_string());
        let inner = groups
            .iter()
            .map(|group| self.query(group.matching, &group.tags, &group.groups));
        text(&[
            "TagAsks { operator: ",
            operator,
            ", tags: ",
            &slice(places),
            ", inner: ",
            &slice(inner),
            " }",
        ])
    }
}
