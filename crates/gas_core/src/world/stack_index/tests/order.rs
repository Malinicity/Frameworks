//! The order in which waiting effects are judged, and the handle lookups after a purge that is
//! put back into a list that moved meanwhile.

use super::super::super::{Listener, Notice, World};
use super::{Unbuilt, agrees, infinite, query, requiring, world};
use crate::effects::{Component, EffectQuery};
use crate::identity::{EffectHandle, EntityId};
use crate::tags::{Operator, TagId, TagQuery, TagQueryExpression};
use std::cell::RefCell;
use std::rc::Rc;

/// The effects a notice of inhibition or removal named, as they arrived.
#[derive(Default)]
struct Told(RefCell<Vec<EffectHandle>>);

impl Listener for Told {
    fn notify(&self, _: &mut World, _: EntityId, notice: &Notice) {
        match notice {
            Notice::InhibitionChanged { handle, .. } | Notice::EffectRemoved { handle, .. } => {
                self.0.borrow_mut().push(*handle);
            }
            _ => {}
        }
    }
}

/// Waits for `marked` and grants `granted`, by which a purge finds it.
fn waiting_and_granting(marked: TagId, granted: TagId) -> Vec<Component> {
    vec![
        Component::Requirements {
            application: TagQuery::default(),
            ongoing: query(Operator::AnyOf, marked),
            removal: TagQuery::default(),
        },
        Component::TargetTags(vec![granted]),
    ]
}

fn granting(tag: TagId) -> EffectQuery {
    EffectQuery {
        granted_tags: query(Operator::AnyOf, tag),
        ..EffectQuery::default()
    }
}

#[test]
fn a_row_put_back_is_judged_last_within_its_tag() -> Result<(), Unbuilt> {
    let (mut world, actor, tags) = world(64)?;
    let first = infinite(waiting_and_granting(tags.marked, tags.unrelated));
    let first = world
        .apply(actor, None, &first, 1.0)
        .handle
        .ok_or(Unbuilt)?;
    let waits = requiring(query(Operator::AnyOf, tags.marked), TagQuery::default());
    let second = world
        .apply(actor, None, &waits, 1.0)
        .handle
        .ok_or(Unbuilt)?;
    let staged = world.stage_purge(actor, &granting(tags.unrelated));
    assert!(world.effect(first).is_none());
    assert!(world.restore_purge(actor, staged));
    agrees(&world, actor, tags)?;
    let told = Rc::new(Told::default());
    world.listen(actor, told.clone());
    world.add_tag(actor, tags.marked);
    assert_eq!(*told.0.borrow(), [second, first]);
    agrees(&world, actor, tags)
}

/// A requirement that names no tag answers the same for as long as its effect lasts, which is why
/// none is filed: one that already asks to leave refuses the application.
#[test]
fn a_requirement_that_names_no_tag_and_asks_to_leave_is_refused() -> Result<(), Unbuilt> {
    let (mut world, actor, _) = world(64)?;
    let leaves = requiring(
        TagQuery::default(),
        TagQuery::new(TagQueryExpression {
            operator: Operator::NoneOf,
            tags: Vec::new(),
            expressions: Vec::new(),
        }),
    );
    assert!(world.apply(actor, None, &leaves, 1.0).handle.is_none());
    assert!(world.effects(actor).is_empty());
    Ok(())
}

#[test]
fn a_handle_is_found_after_a_purge_is_put_back_out_of_order() -> Result<(), Unbuilt> {
    let (mut world, actor, tags) = world(64)?;
    let plain = infinite(Vec::new());
    let earlier = world
        .apply(actor, None, &plain, 1.0)
        .handle
        .ok_or(Unbuilt)?;
    let granted = infinite(vec![Component::TargetTags(vec![tags.unrelated])]);
    let purged = world
        .apply(actor, None, &granted, 1.0)
        .handle
        .ok_or(Unbuilt)?;
    world.apply(actor, None, &plain, 1.0);
    let staged = world.stage_purge(actor, &granting(tags.unrelated));
    assert!(world.remove_effect(earlier, None).is_ok());
    let later = world
        .apply(actor, None, &plain, 1.0)
        .handle
        .ok_or(Unbuilt)?;
    assert!(world.restore_purge(actor, staged));
    agrees(&world, actor, tags)?;
    for handle in [purged, later] {
        assert!(world.remove_effect(handle, None).is_ok());
        agrees(&world, actor, tags)?;
    }
    assert!(world.effect(earlier).is_none());
    Ok(())
}
