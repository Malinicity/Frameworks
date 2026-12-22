//! Commits into receipt room that was never written in, one inside another.

use super::{Unbuilt, paying, sink, ticking};
use allocation_counter::measure;
use gas_core::identity::{AbilityHandle, EntityId};
use gas_core::world::{CommitResult, CommitStatus, Listener, Notice, World};
use std::cell::RefCell;
use std::rc::Rc;

/// Keeps every receipt it hears, and commits `inner` while hearing of another commit.
struct Nests {
    inner: AbilityHandle,
    kept: RefCell<Vec<Rc<CommitResult>>>,
}

impl Listener for Nests {
    fn notify(&self, world: &mut World, _: EntityId, notice: &Notice) {
        if let Notice::AbilityCommitted { handle, result, .. } = notice {
            self.kept.borrow_mut().push(Rc::clone(result));
            if *handle != self.inner {
                world.commit_ability(self.inner);
            }
        }
    }
}

/// Every commit here writes in room that none wrote in before, since all receipts are kept, and
/// one commit runs inside another: the room made at the grant is all they need.
#[test]
fn commits_into_room_never_used_do_not_allocate() -> Result<(), Unbuilt> {
    let (mut world, actor) = ticking()?;
    let mut authored = paying(1.0);
    authored.cost_effect = Some(Rc::new(sink(-1.0)));
    let inner = world
        .grant(actor, &Rc::new(authored), Default::default())
        .map_err(|_| Unbuilt::World)?;
    let outer = world
        .grant(actor, &Rc::new(paying(1.0)), Default::default())
        .map_err(|_| Unbuilt::World)?;
    let nests = Rc::new(Nests {
        inner,
        kept: RefCell::new(Vec::with_capacity(16)),
    });
    world.listen(actor, nests.clone());
    // The first round warms the storage of the work in progress.
    for round in 0..8 {
        assert!(world.try_activate(inner, Default::default()).is_ok());
        assert!(world.try_activate(outer, Default::default()).is_ok());
        let used = measure(|| {
            world.commit_ability(outer);
        });
        assert!(round == 0 || used.count_total == 0, "{round}: {used:?}");
        world.end_ability(inner, true);
        world.end_ability(outer, true);
    }
    let kept = nests.kept.borrow();
    assert_eq!(kept.len(), 16);
    assert!(
        kept.iter()
            .all(|receipt| receipt.status == CommitStatus::Success)
    );
    Ok(())
}
