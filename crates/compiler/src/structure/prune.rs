//! Labels nothing leaves through, which the compiler of the output would
//! warn about.

use super::Tree;
use std::collections::BTreeSet;

/// Drop the labels nothing leaves through, so emitted code has none that
/// rustc would warn about.
pub(super) fn prune(tree: Tree) -> Tree {
    let mut used = BTreeSet::new();
    collect(&tree, &mut used);
    strip(tree, &used)
}

fn collect(tree: &Tree, used: &mut BTreeSet<u32>) {
    match tree {
        Tree::Break(label) | Tree::Continue(label) => {
            used.insert(*label);
        }
        Tree::Seq(items) => items.iter().for_each(|item| collect(item, used)),
        Tree::If {
            then, otherwise, ..
        } => {
            collect(then, used);
            collect(otherwise, used);
        }
        Tree::Match { arms, .. } => arms.iter().for_each(|(_, _, arm)| collect(arm, used)),
        Tree::Labelled { body, .. } | Tree::Loop { body, .. } => collect(body, used),
        Tree::Run(_) | Tree::Return(..) | Tree::Fail { .. } | Tree::Wait { .. } => {}
    }
}

fn strip(tree: Tree, used: &BTreeSet<u32>) -> Tree {
    match tree {
        Tree::Seq(items) => Tree::Seq(items.into_iter().map(|item| strip(item, used)).collect()),
        Tree::If {
            site,
            condition,
            then,
            otherwise,
        } => Tree::If {
            site,
            condition,
            then: Box::new(strip(*then, used)),
            otherwise: Box::new(strip(*otherwise, used)),
        },
        Tree::Match { site, value, arms } => Tree::Match {
            site,
            value,
            arms: arms
                .into_iter()
                .map(|(of, case, arm)| (of, case, strip(arm, used)))
                .collect(),
        },
        Tree::Labelled { label, body } => {
            let body = strip(*body, used);
            match used.contains(&label) {
                true => Tree::Labelled {
                    label,
                    body: Box::new(body),
                },
                false => body,
            }
        }
        Tree::Loop { label, body } => Tree::Loop {
            label,
            body: Box::new(strip(*body, used)),
        },
        other => other,
    }
}
