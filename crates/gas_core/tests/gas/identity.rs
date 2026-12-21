use gas_core::identity::{DefinitionId, EntitySlots, Sequence};

#[test]
fn sequence_never_rebinds() {
    let mut sequence = Sequence::default();
    assert_eq!(sequence.next(), Some(1));
    assert_eq!(sequence.next(), Some(2));
    let Some(mut slots) = EntitySlots::with_capacity(1) else {
        panic!("an issuer was available");
    };
    let first = slots.allocate();
    assert_eq!(slots.allocate(), None, "the capacity is declared");
    assert!(first.is_some_and(|id| slots.release(id)));
    let second = slots.allocate();
    assert_ne!(first, second, "a freed slot is a different entity");
    assert!(first.is_some_and(|id| !slots.contains(id) && !slots.release(id)));
    assert!(second.is_some_and(|id| slots.contains(id)));
}

#[test]
fn definition_id_is_the_hash_of_its_path() {
    let id = DefinitionId::from_path("res://abilities/fireball.tres");
    assert_eq!(id.map(DefinitionId::value), Some(2_394_842_201));
    assert_eq!(DefinitionId::from_path(""), None);
    assert_eq!(DefinitionId::new(0), None);
}

/// Two sets of slots with the same history still make ids that are not equal.
#[test]
fn slots_of_two_worlds_do_not_share_identities() {
    let (Some(mut a), Some(mut b)) = (EntitySlots::with_capacity(1), EntitySlots::with_capacity(1))
    else {
        panic!("two issuers were available");
    };
    let (Some(from_a), Some(from_b)) = (a.allocate(), b.allocate()) else {
        panic!("one slot was declared");
    };
    assert_ne!(from_a, from_b);
    assert!(a.contains(from_a) && !a.contains(from_b));
    assert!(!b.contains(from_a) && !b.release(from_a));
    assert!(b.contains(from_b), "a refused release changed nothing");
}
