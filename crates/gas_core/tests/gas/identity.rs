use gas_core::identity::{DefinitionId, EntitySlots, Handles, Sequence};

#[test]
fn sequence_never_rebinds() {
    let mut sequence = Sequence::default();
    assert_eq!(sequence.next(), Some(1));
    assert_eq!(sequence.next(), Some(2));
    let mut slots = EntitySlots::with_capacity(1);
    let first = slots.allocate();
    assert_eq!(slots.allocate(), None, "the capacity is declared");
    assert!(first.is_some_and(|id| slots.release(id)));
    let second = slots.allocate();
    assert_ne!(first, second, "a freed slot is a different entity");
    assert!(first.is_some_and(|id| !slots.contains(id) && !slots.release(id)));
    assert!(second.is_some_and(|id| slots.contains(id)));
}

#[test]
fn rejects_stale_and_foreign_handles() {
    let mut slots = EntitySlots::with_capacity(2);
    let (Some(one), Some(other)) = (slots.allocate(), slots.allocate()) else {
        panic!("two slots were declared");
    };
    let mut handles = Handles::new(one);
    let mut foreign = Handles::new(other);
    let (Some(ability), Some(effect)) = (handles.ability(), handles.effect()) else {
        panic!("a fresh component issues handles");
    };
    assert!(handles.owns_ability(ability) && handles.owns_effect(effect));
    assert!(!foreign.owns_ability(ability) && !foreign.owns_effect(effect));
    assert_eq!(ability.entity(), one);
    assert_ne!(foreign.ability(), Some(ability));
    handles.close();
    assert!(!handles.owns_ability(ability) && !handles.owns_effect(effect));
    assert_eq!(handles.ability(), None);
    assert_eq!(handles.effect(), None);
}

#[test]
fn definition_id_is_the_hash_of_its_path() {
    let id = DefinitionId::from_path("res://abilities/fireball.tres");
    assert_eq!(id.map(DefinitionId::value), Some(2_394_842_201));
    assert_eq!(DefinitionId::from_path(""), None);
    assert_eq!(DefinitionId::new(0), None);
}
