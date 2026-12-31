use super::*;

#[test]
fn p02_rank_gates_and_points() {
    let gates = [1, 3];
    assert_eq!(next_rank(&gates, 0, 1, 2, 2), Ok(1));
    assert_eq!(next_rank(&gates, 1, 2, 9, 2), Err(Refusal::LevelTooLow));
    assert_eq!(next_rank(&gates, 1, 3, 1, 2), Err(Refusal::NoPoints));
    assert_eq!(next_rank(&gates, 2, 9, 9, 2), Err(Refusal::RankCap));
}

#[test]
fn p02_slot_refusals_do_not_mutate() {
    let mut slots = Slots::empty(2, 1);
    assert_eq!(slots.put(Kind::Spell, 0, "a"), Ok(()));
    let before = slots.clone();
    assert_eq!(slots.put(Kind::Spell, 2, "b"), Err(Refusal::BadSlot));
    assert_eq!(slots, before);
    assert_eq!(slots.put(Kind::Spell, 1, "a"), Ok(()));
    assert_eq!(slots.active, vec![None, Some("a".to_owned())]);
    assert_eq!(slots.put(Kind::Passive, 0, "p"), Ok(()));
    assert_eq!(slots.passive, vec![Some("p".to_owned())]);
}

#[test]
fn a_new_game_has_only_its_free_spell_on_the_primary_button() {
    let mut slots = Slots::empty(ACTIVE.len(), 2);
    let free = spells().filter(|row| start_rank(row) > 0);
    assert_eq!(slots.fill(free), Ok(()));
    let mut wanted = vec![None; ACTIVE.len()];
    if let Some(slot) = wanted.get_mut(PRIMARY) {
        *slot = Some("FireBolt".to_owned());
    }
    assert_eq!(slots.active, wanted);
}

#[test]
fn a_spell_moves_from_a_button_to_a_key() {
    let mut slots = Slots::empty(ACTIVE.len(), 2);
    assert_eq!(slots.put(Kind::Spell, PRIMARY, "a"), Ok(()));
    assert_eq!(slots.put(Kind::Spell, SECONDARY, "b"), Ok(()));
    assert_eq!(slots.put(Kind::Spell, 0, "a"), Ok(()));
    let held: Vec<Option<&str>> = slots.active.iter().map(Option::as_deref).collect();
    assert_eq!(held, [Some("a"), None, None, None, None, Some("b")]);
}
