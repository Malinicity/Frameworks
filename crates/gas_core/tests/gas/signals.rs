use gas_core::effects::Actor;
use gas_core::identity::EntitySlots;
use gas_core::signals::{CueParams, EventData};
use gas_core::tags::{TagCounts, TagDeclarations, TagError, TagTable};

#[test]
fn cue_magnitude_normalizes() -> Result<(), TagError> {
    let mut table = TagTable::build(&TagDeclarations::default())?;
    let mut params = CueParams::new(table.intern("Cue.Hit")?);
    assert_eq!(params.stack_count, 1);
    let cases = [
        ((5.0, 0.0, 10.0), 0.5),
        ((-5.0, 0.0, 10.0), 0.0),
        ((50.0, 0.0, 10.0), 1.0),
        // An empty range is a full effect.
        ((3.0, 2.0, 2.0), 1.0),
    ];
    for ((measured, low, high), normalized) in cases {
        params.set_magnitude(measured, low, high);
        assert_eq!(params.normalized_magnitude, normalized);
        assert_eq!(
            (params.magnitude, params.raw_magnitude),
            (measured, measured)
        );
    }
    Ok(())
}

#[test]
fn payloads_keep_what_they_were_given() -> Result<(), TagError> {
    let mut table = TagTable::build(&TagDeclarations::default())?;
    let tag = table.intern("Event.Hit")?;
    let Some(mut slots) = EntitySlots::with_capacity(2) else {
        return Err(TagError::Full);
    };
    let (instigator, target) = (slots.allocate(), slots.allocate());
    let sender = instigator.map(Actor::Entity);
    let cue = CueParams::for_target(tag, sender, target, 0.25);
    assert_eq!((cue.instigator, cue.target), (sender, target));
    assert_eq!(cue.normalized_magnitude, 0.25);
    assert_eq!(cue.location, None);
    assert_eq!(cue.at([1.0, 2.0, 3.0]).location, Some([1.0, 2.0, 3.0]));

    let mut counts = TagCounts::with_capacity(1);
    counts.add(&table, tag);
    let mut event = EventData::new(tag);
    assert_eq!(event.instigator_tags, None, "not captured yet");
    event.instigator_tags = Some(counts.tags().map(|(tag, _)| tag).collect());
    counts.clear_all();
    assert_eq!(event.instigator_tags, Some(vec![tag]));
    Ok(())
}
