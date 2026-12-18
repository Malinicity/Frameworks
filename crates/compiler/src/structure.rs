//! From a control-flow graph to structured control flow.
//!
//! The translation follows Ramsey, "Beyond Relooper" (ICFP 2022): a block that
//! several paths join is followed by a labelled Rust block those paths leave
//! with `break`; a loop header becomes a labelled `loop` that back edges
//! `continue`. Every other block is emitted inline at its only predecessor.
//! No dispatcher exists in the result: no program counter, no `match` on a
//! block number. A graph with a loop that can be entered at more than one
//! block cannot be expressed this way and is refused.

use crate::ir::{Atom, BlockId, Function, LocalId, Qual, Term};
use crate::origin::SiteId;
use crate::refusal::{Reason, Refusal};
use std::collections::{BTreeMap, BTreeSet};
use visual::graph::SymbolId;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Tree {
    /// The statements of a block.
    Run(BlockId),
    Seq(Vec<Tree>),
    If {
        condition: Atom,
        then: Box<Tree>,
        otherwise: Box<Tree>,
    },
    Match {
        value: Atom,
        arms: Vec<(Qual, SymbolId, Tree)>,
    },
    Labelled {
        label: u32,
        body: Box<Tree>,
    },
    Loop {
        label: u32,
        body: Box<Tree>,
    },
    Break(u32),
    Continue(u32),
    Return(Vec<Atom>),
    Wait {
        awaited: crate::ir::Awaited,
        part: u32,
        captured: Vec<LocalId>,
        site: SiteId,
    },
}

#[derive(Clone, Copy)]
enum Context {
    Followed { label: u32, target: BlockId },
    Headed { label: u32, header: BlockId },
}

struct Shape<'f> {
    function: &'f Function,
    rpo: BTreeMap<BlockId, usize>,
    children: BTreeMap<BlockId, Vec<BlockId>>,
    forward_in: BTreeMap<BlockId, usize>,
    headers: BTreeSet<BlockId>,
    labels: u32,
}

pub(crate) fn successors(term: &Term) -> Vec<BlockId> {
    match term {
        Term::Goto(target) => vec![*target],
        Term::Branch {
            then, otherwise, ..
        } => vec![*then, *otherwise],
        Term::Switch { arms, .. } => arms.iter().map(|(_, _, target)| *target).collect(),
        Term::Return(_) | Term::Wait { .. } => Vec::new(),
    }
}

fn successors_of(function: &Function, block: BlockId) -> Result<Vec<BlockId>, Refusal> {
    let found = function.block(block);
    let found = found.ok_or(Refusal::internal("edge to a block that does not exist"))?;
    Ok(successors(&found.term))
}

pub(crate) fn tree(function: &Function) -> Result<Tree, Refusal> {
    let mut shape = Shape::of(function)?;
    let mut context = Vec::new();
    let tree = shape.tree(function.entry, &mut context)?;
    Ok(prune(tree))
}

impl<'f> Shape<'f> {
    fn of(function: &'f Function) -> Result<Self, Refusal> {
        let order = reverse_postorder(function)?;
        let rpo: BTreeMap<BlockId, usize> = order
            .iter()
            .enumerate()
            .map(|(number, block)| (*block, number))
            .collect();
        let mut preds: BTreeMap<BlockId, Vec<BlockId>> = BTreeMap::new();
        for block in &order {
            for next in successors_of(function, *block)? {
                preds.entry(next).or_default().push(*block);
            }
        }
        let idom = dominators(function.entry, &order, &rpo, &preds)?;
        let mut forward_in = BTreeMap::new();
        let mut headers = BTreeSet::new();
        for (target, sources) in &preds {
            for source in sources {
                let back = rpo.get(target) <= rpo.get(source);
                if !back {
                    *forward_in.entry(*target).or_insert(0) += 1;
                    continue;
                }
                if !dominates(&idom, *target, *source) {
                    return Err(Refusal::new(Reason::Irreducible));
                }
                headers.insert(*target);
            }
        }
        let mut children: BTreeMap<BlockId, Vec<BlockId>> = BTreeMap::new();
        for (block, parent) in &idom {
            if block != parent {
                children.entry(*parent).or_default().push(*block);
            }
        }
        Ok(Self {
            function,
            rpo,
            children,
            forward_in,
            headers,
            labels: 0,
        })
    }

    fn fresh(&mut self) -> u32 {
        self.labels += 1;
        self.labels
    }

    fn is_merge(&self, block: BlockId) -> bool {
        self.forward_in.get(&block).is_some_and(|count| *count >= 2)
    }

    fn number(&self, block: BlockId) -> usize {
        rank(&self.rpo, block)
    }

    fn tree(&mut self, block: BlockId, context: &mut Vec<Context>) -> Result<Tree, Refusal> {
        let mut merges: Vec<BlockId> = self
            .children
            .get(&block)
            .into_iter()
            .flatten()
            .copied()
            .filter(|child| self.is_merge(*child))
            .collect();
        merges.sort_by_key(|child| self.number(*child));
        if !self.headers.contains(&block) {
            return self.within(block, &merges, context);
        }
        let label = self.fresh();
        context.push(Context::Headed {
            label,
            header: block,
        });
        let body = self.within(block, &merges, context);
        context.pop();
        Ok(Tree::Loop {
            label,
            body: Box::new(body?),
        })
    }

    fn within(
        &mut self,
        block: BlockId,
        merges: &[BlockId],
        context: &mut Vec<Context>,
    ) -> Result<Tree, Refusal> {
        let Some((last, rest)) = merges.split_last() else {
            return self.code(block, context);
        };
        let label = self.fresh();
        context.push(Context::Followed {
            label,
            target: *last,
        });
        let inner = self.within(block, rest, context);
        context.pop();
        let after = self.tree(*last, context)?;
        Ok(Tree::Seq(vec![
            Tree::Labelled {
                label,
                body: Box::new(inner?),
            },
            after,
        ]))
    }

    fn code(&mut self, block: BlockId, context: &mut Vec<Context>) -> Result<Tree, Refusal> {
        let found = self.function.block(block);
        let found = found.ok_or(Refusal::internal("structuring a block that is gone"))?;
        let term = found.term.clone();
        let exit = match term {
            Term::Goto(target) => self.branch(block, target, context)?,
            Term::Branch {
                condition,
                then,
                otherwise,
            } => Tree::If {
                condition,
                then: Box::new(self.branch(block, then, context)?),
                otherwise: Box::new(self.branch(block, otherwise, context)?),
            },
            Term::Switch { value, arms } => {
                let mut cases = Vec::new();
                for (of, case, target) in arms {
                    cases.push((of, case, self.branch(block, target, context)?));
                }
                Tree::Match { value, arms: cases }
            }
            Term::Return(results) => Tree::Return(results),
            Term::Wait {
                awaited,
                part,
                captured,
                site,
            } => Tree::Wait {
                awaited,
                part,
                captured,
                site,
            },
        };
        let runs = !found.stmts.is_empty();
        Ok(match runs {
            true => Tree::Seq(vec![Tree::Run(block), exit]),
            false => exit,
        })
    }

    fn branch(
        &mut self,
        from: BlockId,
        to: BlockId,
        context: &mut Vec<Context>,
    ) -> Result<Tree, Refusal> {
        if self.number(to) <= self.number(from) {
            for entry in context.iter().rev() {
                if let Context::Headed { label, header } = entry
                    && *header == to
                {
                    return Ok(Tree::Continue(*label));
                }
            }
            return Err(Refusal::internal("back edge outside its loop"));
        }
        if self.is_merge(to) {
            for entry in context.iter().rev() {
                if let Context::Followed { label, target } = entry
                    && *target == to
                {
                    return Ok(Tree::Break(*label));
                }
            }
            return Err(Refusal::internal("join with no block to leave"));
        }
        self.tree(to, context)
    }
}

fn reverse_postorder(function: &Function) -> Result<Vec<BlockId>, Refusal> {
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
fn dominators(
    entry: BlockId,
    order: &[BlockId],
    rpo: &BTreeMap<BlockId, usize>,
    preds: &BTreeMap<BlockId, Vec<BlockId>>,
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

fn dominates(idom: &BTreeMap<BlockId, BlockId>, ancestor: BlockId, mut block: BlockId) -> bool {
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

/// Drop the labels nothing leaves through, so emitted code has none that
/// rustc would warn about.
fn prune(tree: Tree) -> Tree {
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
        Tree::Run(_) | Tree::Return(_) | Tree::Wait { .. } => {}
    }
}

fn strip(tree: Tree, used: &BTreeSet<u32>) -> Tree {
    match tree {
        Tree::Seq(items) => Tree::Seq(items.into_iter().map(|item| strip(item, used)).collect()),
        Tree::If {
            condition,
            then,
            otherwise,
        } => Tree::If {
            condition,
            then: Box::new(strip(*then, used)),
            otherwise: Box::new(strip(*otherwise, used)),
        },
        Tree::Match { value, arms } => Tree::Match {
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

/// Position in reverse postorder; blocks that were never reached sort last.
fn rank(order: &BTreeMap<BlockId, usize>, block: BlockId) -> usize {
    let Some(number) = order.get(&block) else {
        return usize::MAX;
    };
    *number
}
