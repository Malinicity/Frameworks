//! Cutting a handler at its waits.
//!
//! A wait ends the activation that reached it: what the activation still
//! needs is moved into the owner and a function of its own continues it when
//! the time comes (ADR decision 7). Cutting is done on the control-flow graph,
//! where "what is still needed" is the set of locals live at the first block
//! after the wait, so no coroutine, no state enum and no interpreter is
//! involved: each part is an ordinary function.

use crate::ir::{Awaited, Block, BlockId, Function, LocalId, Term, Variant, Woken};
use crate::limits::Bound;
use crate::limits::Budget;
use crate::live::Live;
use crate::origin::Origin;
use crate::refusal::Refusal;
use crate::structure::successors;
use std::collections::BTreeMap;

/// `function` and, for each block in `resumes`, the function that continues
/// from it. A resume is addressed by its position plus one, as in the waits.
pub(super) fn cut(
    mut function: Function,
    resumes: &[BlockId],
    handler: u32,
    budget: &mut Budget,
    origin: &Origin,
) -> Result<Vec<Function>, Refusal> {
    let mut woken = BTreeMap::new();
    for block in &function.blocks {
        if let Term::Wait {
            awaited,
            part,
            carries,
            ..
        } = &block.term
        {
            let by = match awaited {
                Awaited::Time(_) | Awaited::Restart(_) => continue,
                Awaited::Signal { signal, .. } => Woken::Signal(*signal),
                Awaited::End { .. } => Woken::End,
                Awaited::Ability { node, .. } => Woken::Ability(*node),
            };
            woken.insert(*part, (by, carries.clone()));
        }
    }
    let found_at = |refusal: Refusal| refusal.found_at(Some(origin));
    let live = Live::before_split(&function, resumes).map_err(found_at)?;
    let receiver = function.params.first().copied();
    let mut captured: Vec<Vec<LocalId>> = Vec::new();
    for (at, block) in resumes.iter().enumerate() {
        let given = woken.get(&crate::origin::number(at + 1));
        let given = given.map_or(&[][..], |(_, carries)| carries);
        let held = live
            .entry(*block)
            .ok_or(Refusal::internal("a resume that is gone"))?;
        let mut held: Vec<LocalId> = held.iter().copied().collect();
        held.retain(|local| Some(*local) != receiver && !given.contains(local));
        captured.push(held);
    }
    for block in &mut function.blocks {
        if let Term::Wait {
            part,
            captured: list,
            ..
        } = &mut block.term
        {
            let found = part
                .checked_sub(1)
                .and_then(|at| usize::try_from(at).ok())
                .and_then(|at| captured.get(at));
            *list = found
                .ok_or(Refusal::internal("a wait without a resume"))?
                .clone();
        }
    }
    let mut copy = |entry, params, variant| {
        let part = extract(&function, entry, params, variant, budget, origin)?;
        Ok::<_, Refusal>(part)
    };
    let mut parts = vec![copy(
        function.entry,
        function.params.clone(),
        function.variant,
    )?];
    for (at, block) in resumes.iter().enumerate() {
        let list = captured
            .get(at)
            .ok_or(Refusal::internal("a resume without a capture"))?;
        let mut params: Vec<LocalId> = receiver.into_iter().collect();
        params.extend(list.iter().copied());
        let part = crate::origin::number(at + 1);
        let by = woken.get(&part).map_or(Woken::Time, |(by, _)| *by);
        params.extend(woken.get(&part).into_iter().flat_map(|held| &held.1));
        let variant = Variant::Resume { handler, part, by };
        parts.push(copy(*block, params, variant)?);
    }
    Ok(parts)
}

/// The blocks reachable from `entry`, as a function of their own.
fn extract(
    whole: &Function,
    entry: BlockId,
    params: Vec<LocalId>,
    variant: Variant,
    budget: &mut Budget,
    origin: &Origin,
) -> Result<Function, Refusal> {
    // Every part is a copy, and a copy is paid for like what it copies.
    budget
        .locals
        .spend(whole.locals.len(), origin, Bound::Locals)?;
    let mut order = vec![entry];
    let mut seen: BTreeMap<BlockId, BlockId> = BTreeMap::new();
    seen.insert(entry, BlockId(0));
    let mut at = 0;
    while let Some(block) = order.get(at).copied() {
        at += 1;
        let found = whole
            .block(block)
            .ok_or(Refusal::internal("a jump to nothing"))?;
        for next in successors(&found.term) {
            if let std::collections::btree_map::Entry::Vacant(slot) = seen.entry(next) {
                slot.insert(BlockId(crate::origin::number(order.len())));
                order.push(next);
            }
        }
    }
    let renumber = |target: &BlockId| {
        seen.get(target)
            .copied()
            .ok_or(Refusal::internal("a lost block"))
    };
    let mut blocks = Vec::new();
    for old in &order {
        let found = whole
            .block(*old)
            .ok_or(Refusal::internal("a block that is gone"))?;
        let term = match &found.term {
            Term::Goto(target) => Term::Goto(renumber(target)?),
            Term::Branch {
                condition,
                then,
                otherwise,
            } => Term::Branch {
                condition: *condition,
                then: renumber(then)?,
                otherwise: renumber(otherwise)?,
            },
            Term::Switch { value, arms } => {
                let mut mapped = Vec::new();
                for (of, case, target) in arms {
                    mapped.push((*of, *case, renumber(target)?));
                }
                Term::Switch {
                    value: *value,
                    arms: mapped,
                }
            }
            other => {
                let mut kept = other.clone();
                if let Term::Wait {
                    then: Some(target), ..
                } = &mut kept
                {
                    *target = renumber(target)?;
                }
                kept
            }
        };
        budget.blocks.spend(1, origin, Bound::Blocks)?;
        budget
            .statements
            .spend(found.stmts.len(), origin, Bound::Statements)?;
        blocks.push(Block {
            stmts: found.stmts.clone(),
            term,
            site: found.site,
        });
    }
    let results = if matches!(variant, Variant::Resume { .. }) {
        Vec::new()
    } else {
        whole.results.clone()
    };
    Ok(Function {
        id: whole.id,
        variant,
        owner: whole.owner,
        from: whole.from,
        replaced: whole.replaced,
        remote: whole.remote.filter(|_| variant == Variant::Plain),
        hook: whole.hook.clone(),
        name: whole.name.clone(),
        params,
        results,
        locals: whole.locals.clone(),
        blocks,
        shown: whole.shown.clone(),
        entry: BlockId(0),
        site: whole.site,
    })
}
