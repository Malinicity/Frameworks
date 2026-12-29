//! Block order and dominance, which decide where each block is written.

use super::successors_of;
use crate::ir::{BlockId, Function};
use crate::limits::Bound;
use crate::limits::Left;
use crate::refusal::{Reason, Refusal};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) fn reverse_postorder(function: &Function) -> Result<Vec<BlockId>, Refusal> {
    let mut seen = BTreeSet::new();
    let mut post = Vec::new();
    // Depth-first search with an explicit stack: graphs may be deep.
    let mut stack = vec![(
        function.entry,
        successors_of(function, function.entry)?,
        0usize,
    )];
    seen.insert(function.entry);
    while let Some((block, next, at)) = stack.pop() {
        match next.get(at).copied() {
            Some(target) => {
                stack.push((block, next, at + 1));
                if seen.insert(target) {
                    let onward = successors_of(function, target)?;
                    stack.push((target, onward, 0));
                }
            }
            None => post.push(block),
        }
    }
    post.reverse();
    Ok(post)
}

/// Cooper, Harvey and Kennedy, "A Simple, Fast Dominance Algorithm".
pub(super) fn dominators(
    entry: BlockId,
    order: &[BlockId],
    rpo: &BTreeMap<BlockId, usize>,
    preds: &BTreeMap<BlockId, Vec<BlockId>>,
    data: &mut Left,
) -> Result<BTreeMap<BlockId, BlockId>, Refusal> {
    let mut idom: BTreeMap<BlockId, BlockId> = BTreeMap::new();
    idom.insert(entry, entry);
    let number = |block: &BlockId| rank(rpo, *block);
    let mut changed = true;
    while changed {
        changed = false;
        for block in order.iter().filter(|block| **block != entry) {
            let mut chosen: Option<BlockId> = None;
            for pred in preds.get(block).into_iter().flatten() {
                if !data.take(1) {
                    return Err(Refusal::new(Reason::TooLarge(Bound::Analysis)));
                }
                if !idom.contains_key(pred) {
                    continue;
                }
                chosen = Some(match chosen {
                    None => *pred,
                    Some(current) => meet(&idom, &number, current, *pred)?,
                });
            }
            let chosen =
                chosen.ok_or(Refusal::internal("block without a processed predecessor"))?;
            if idom.insert(*block, chosen) != Some(chosen) {
                changed = true;
            }
        }
    }
    Ok(idom)
}

fn meet(
    idom: &BTreeMap<BlockId, BlockId>,
    number: &impl Fn(&BlockId) -> usize,
    mut first: BlockId,
    mut second: BlockId,
) -> Result<BlockId, Refusal> {
    while first != second {
        while number(&first) > number(&second) {
            first = *idom
                .get(&first)
                .ok_or(Refusal::internal("dominator chain broke"))?;
        }
        while number(&second) > number(&first) {
            second = *idom
                .get(&second)
                .ok_or(Refusal::internal("dominator chain broke"))?;
        }
    }
    Ok(first)
}

pub(super) fn dominates(
    idom: &BTreeMap<BlockId, BlockId>,
    ancestor: BlockId,
    mut block: BlockId,
) -> bool {
    loop {
        if block == ancestor {
            return true;
        }
        match idom.get(&block) {
            Some(parent) if *parent != block => block = *parent,
            _ => return false,
        }
    }
}

/// Position in reverse postorder; blocks that were never reached sort last.
pub(super) fn rank(order: &BTreeMap<BlockId, usize>, block: BlockId) -> usize {
    let Some(number) = order.get(&block) else {
        return usize::MAX;
    };
    *number
}
