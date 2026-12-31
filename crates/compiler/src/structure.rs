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
use crate::limits::Bound;
use crate::limits::{DATA, Left, TREE_DEPTH};
use crate::origin::SiteId;
use crate::refusal::{Reason, Refusal};
mod dominance;
mod prune;

pub(crate) use dominance::reverse_postorder;
use dominance::{dominates, dominators, rank};
use prune::prune;
use std::collections::{BTreeMap, BTreeSet};
use visual::graph::SymbolId;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Tree {
    /// The statements of a block.
    Run(BlockId),
    Seq(Vec<Tree>),
    If {
        site: SiteId,
        condition: Atom,
        then: Box<Tree>,
        otherwise: Box<Tree>,
    },
    Match {
        site: SiteId,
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
    /// What it gives, and the node that gives it.
    Return(Vec<Atom>, SiteId),
    Fail {
        message: Atom,
        site: SiteId,
    },
    Wait {
        awaited: crate::ir::Awaited,
        part: u32,
        captured: Vec<LocalId>,
        /// The block that follows in the text, when arming does not end it.
        then: Option<BlockId>,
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
    /// How deep the tree may nest.
    depth: u32,
}

pub(crate) fn successors(term: &Term) -> Vec<BlockId> {
    match term {
        Term::Goto(target) => vec![*target],
        Term::Branch {
            then, otherwise, ..
        } => vec![*then, *otherwise],
        Term::Switch { arms, .. } => arms.iter().map(|(_, _, target)| *target).collect(),
        Term::Wait { then, .. } => then.iter().copied().collect(),
        Term::Return(_) | Term::Fail { .. } => Vec::new(),
    }
}

fn successors_of(function: &Function, block: BlockId) -> Result<Vec<BlockId>, Refusal> {
    let found = function.block(block);
    let found = found.ok_or(Refusal::internal("edge to a block that does not exist"))?;
    Ok(successors(&found.term))
}

pub(crate) fn tree(function: &Function) -> Result<Tree, Refusal> {
    tree_within(function, TREE_DEPTH, &mut Left(DATA))
}

/// The same, nesting at most `depth` and spending at most `data` entries on
/// dominators.
pub(crate) fn tree_within(
    function: &Function,
    depth: u32,
    data: &mut Left,
) -> Result<Tree, Refusal> {
    let mut shape = Shape::of(function, depth, data)?;
    let mut context = Vec::new();
    let mut out = Vec::new();
    shape.tree(function.entry, &mut context, &mut out, 0)?;
    Ok(prune(sequence(out)))
}

impl<'f> Shape<'f> {
    fn of(function: &'f Function, depth: u32, data: &mut Left) -> Result<Self, Refusal> {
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
        let idom = dominators(function.entry, &order, &rpo, &preds, data)?;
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
            depth,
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

    /// Append to `out`, `level` deep, what `block` and everything it alone
    /// leads to come to. Whatever follows in sequence is appended by going
    /// round, so only nesting recurses and nesting is bounded.
    fn tree(
        &mut self,
        block: BlockId,
        context: &mut Vec<Context>,
        out: &mut Vec<Tree>,
        level: u32,
    ) -> Result<(), Refusal> {
        let mut block = block;
        loop {
            self.room(level)?;
            let merges = self.merges(block);
            if self.headers.contains(&block) {
                let label = self.fresh();
                context.push(Context::Headed {
                    label,
                    header: block,
                });
                let mut body = Vec::new();
                let done = self.within(block, &merges, context, &mut body, level + 1);
                context.pop();
                done?;
                out.push(Tree::Loop {
                    label,
                    body: Box::new(sequence(body)),
                });
                return Ok(());
            }
            let Some((last, rest)) = merges.split_last() else {
                match self.code(block, context, out, level)? {
                    Some(next) => {
                        block = next;
                        continue;
                    }
                    None => return Ok(()),
                }
            };
            self.labelled(block, (*last, rest), context, out, level)?;
            block = *last;
        }
    }

    fn room(&self, level: u32) -> Result<(), Refusal> {
        if level < self.depth {
            Ok(())
        } else {
            Err(Refusal::new(Reason::TooLarge(Bound::Nesting)))
        }
    }

    /// The joins `block` alone leads to, in the order they run.
    fn merges(&self, block: BlockId) -> Vec<BlockId> {
        let mut merges: Vec<BlockId> = self
            .children
            .get(&block)
            .into_iter()
            .flatten()
            .copied()
            .filter(|child| self.is_merge(*child))
            .collect();
        merges.sort_by_key(|child| self.number(*child));
        merges
    }

    /// A labelled block that leaving reaches `last`, holding `block` and the
    /// joins before it.
    fn labelled(
        &mut self,
        block: BlockId,
        (last, rest): (BlockId, &[BlockId]),
        context: &mut Vec<Context>,
        out: &mut Vec<Tree>,
        level: u32,
    ) -> Result<(), Refusal> {
        let label = self.fresh();
        context.push(Context::Followed {
            label,
            target: last,
        });
        let mut body = Vec::new();
        let done = self.within(block, rest, context, &mut body, level + 1);
        context.pop();
        done?;
        out.push(Tree::Labelled {
            label,
            body: Box::new(sequence(body)),
        });
        Ok(())
    }

    fn within(
        &mut self,
        block: BlockId,
        merges: &[BlockId],
        context: &mut Vec<Context>,
        out: &mut Vec<Tree>,
        level: u32,
    ) -> Result<(), Refusal> {
        self.room(level)?;
        let Some((last, rest)) = merges.split_last() else {
            return match self.code(block, context, out, level)? {
                Some(next) => self.tree(next, context, out, level),
                None => Ok(()),
            };
        };
        self.labelled(block, (*last, rest), context, out, level)?;
        self.tree(*last, context, out, level)
    }

    /// The statements of `block` and how it leaves. The block it goes on to
    /// in sequence, when it has only that one, is handed back.
    fn code(
        &mut self,
        block: BlockId,
        context: &mut Vec<Context>,
        out: &mut Vec<Tree>,
        level: u32,
    ) -> Result<Option<BlockId>, Refusal> {
        let found = self.function.block(block);
        let found = found.ok_or(Refusal::internal("structuring a block that is gone"))?;
        let site = found.site;
        let term = found.term.clone();
        // Every block is written, so that the code tells execution arrived even
        // at one that does nothing of its own.
        out.push(Tree::Run(block));
        let exit = match term {
            Term::Goto(target) => {
                if let Some(jump) = self.jump(block, target, context)? {
                    jump
                } else {
                    return Ok(Some(target));
                }
            }
            Term::Branch {
                condition,
                then,
                otherwise,
            } => Tree::If {
                site,
                condition,
                then: Box::new(self.branch(block, then, context, level + 1)?),
                otherwise: Box::new(self.branch(block, otherwise, context, level + 1)?),
            },
            Term::Switch { value, arms } => {
                let mut cases = Vec::new();
                for (of, case, target) in arms {
                    cases.push((of, case, self.branch(block, target, context, level + 1)?));
                }
                Tree::Match {
                    site,
                    value,
                    arms: cases,
                }
            }
            Term::Return(results) => Tree::Return(results, site),
            Term::Fail { message, site } => Tree::Fail { message, site },
            Term::Wait {
                awaited,
                part,
                captured,
                then,
                site,
                ..
            } => {
                let wait = Tree::Wait {
                    awaited,
                    part,
                    captured,
                    then,
                    site,
                };
                let Some(target) = then else {
                    out.push(wait);
                    return Ok(None);
                };
                out.push(wait);
                // The activation goes on from the wait it armed.
                let Some(jump) = self.jump(block, target, context)? else {
                    return Ok(Some(target));
                };
                jump
            }
        };
        out.push(exit);
        Ok(None)
    }

    /// The `continue` or `break` that going from `from` to `to` is; `None`
    /// when `to` is simply written there.
    fn jump(
        &self,
        from: BlockId,
        to: BlockId,
        context: &[Context],
    ) -> Result<Option<Tree>, Refusal> {
        if self.number(to) <= self.number(from) {
            for entry in context.iter().rev() {
                if let Context::Headed { label, header } = entry
                    && *header == to
                {
                    return Ok(Some(Tree::Continue(*label)));
                }
            }
            return Err(Refusal::internal("back edge outside its loop"));
        }
        if self.is_merge(to) {
            for entry in context.iter().rev() {
                if let Context::Followed { label, target } = entry
                    && *target == to
                {
                    return Ok(Some(Tree::Break(*label)));
                }
            }
            return Err(Refusal::internal("join with no block to leave"));
        }
        Ok(None)
    }

    fn branch(
        &mut self,
        from: BlockId,
        to: BlockId,
        context: &mut Vec<Context>,
        level: u32,
    ) -> Result<Tree, Refusal> {
        if let Some(jump) = self.jump(from, to, context)? {
            return Ok(jump);
        }
        let mut out = Vec::new();
        self.tree(to, context, &mut out, level)?;
        Ok(sequence(out))
    }
}

/// One tree for what runs one after another.
fn sequence(mut items: Vec<Tree>) -> Tree {
    match items.pop() {
        Some(only) if items.is_empty() => only,
        Some(last) => {
            items.push(last);
            Tree::Seq(items)
        }
        None => Tree::Seq(items),
    }
}
