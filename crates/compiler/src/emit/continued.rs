//! Which line continues each wait. A wait ends the activation that reaches it
//! and a function of its own goes on later: nothing in the text of the first
//! says where, so the map does.

use super::names::Names;
use crate::ir::{Function, Program, Term, Variant};
use crate::origin::{Continued, SiteId, Span};
use std::ops::Range;

/// The waits among `spans`, the lines of the function bodies, each body being
/// the range of `bodies` at the place of its function.
pub(super) fn links(
    program: &Program,
    names: &Names<'_>,
    spans: &[Span],
    bodies: &[Range<usize>],
) -> Vec<Continued> {
    let functions = program.functions.iter().zip(bodies);
    let resumes: Vec<(&Function, &Range<usize>)> = functions
        .clone()
        .filter(|(function, _)| matches!(function.variant, Variant::Resume { .. }))
        .collect();
    let stopped = |body: &Range<usize>, site: SiteId| {
        let held = spans.get(body.clone()).into_iter().flatten();
        held.filter(move |span| span.stop && span.site == site)
    };
    let mut found = Vec::new();
    for (function, body) in functions {
        for block in &function.blocks {
            let Term::Wait { part, site, .. } = &block.term else {
                continue;
            };
            // What waits and what continues hold the same storage.
            let storage = names.waits(function, *part);
            let next = resumes
                .iter()
                .find(|(held, _)| held.owner == function.owner && names.waits_of(held) == storage);
            let Some((next, after)) = next else {
                continue;
            };
            let Some(first) = next.block(next.entry) else {
                continue;
            };
            let Some(resume) = stopped(after, first.site).next() else {
                continue;
            };
            let mut written = spans.get((*after).clone()).into_iter().flatten();
            let end = written.rfind(|span| span.stop);
            // The line that arms it is the last one written for its node.
            if let (Some(wait), Some(end)) = (stopped(body, *site).next_back(), end) {
                found.push(Continued {
                    wait: *wait,
                    resume: *resume,
                    end: *end,
                });
            }
        }
    }
    found
}
