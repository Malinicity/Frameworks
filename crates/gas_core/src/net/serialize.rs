//! The bodies of state, cue, event and target messages. A mask says which
//! fields follow, so that a field at its default costs one bit.

use super::message::MOST_HITS;
use super::state::{MOST_ENTRIES, MOST_TAG_COUNT};
use super::{BitReader, BitWriter, CueWire, EffectState, EventWire};
use super::{NetAim, NetEntityId, NetHit, NetState};
use crate::identity::DefinitionId;
use crate::signals::Place;
use std::rc::Rc;

const MOST_CARRIED_TAGS: usize = 255;

/// One bit for each field that is written, the first in the lowest.
fn mask<const COUNT: usize>(fields: [bool; COUNT]) -> u64 {
    fields
        .iter()
        .enumerate()
        .map(|(index, &written)| u64::from(written) << index)
        .sum()
}

fn holds(mask: u64, index: u32) -> bool {
    mask & (1 << index) != 0
}

fn definition(reader: &mut BitReader<'_>) -> Option<DefinitionId> {
    DefinitionId::new(reader.word()?)
}

pub(super) fn entity(reader: &mut BitReader<'_>) -> Option<NetEntityId> {
    NetEntityId::new(reader.signed()?)
}

fn optional<T>(mask: u64, index: u32, read: impl FnOnce() -> Option<T>) -> Option<Option<T>> {
    if holds(mask, index) {
        read().map(Some)
    } else {
        Some(None)
    }
}

pub(super) fn write_state(writer: &mut BitWriter<'_>, state: &NetState) -> Option<()> {
    if !state.fits_limits() {
        return None;
    }
    writer.flag(state.delta)?;
    let written = mask([
        !state.attributes.is_empty(),
        !state.current_attributes.is_empty(),
        !state.tags.is_empty(),
        !state.abilities.is_empty(),
        !state.running_abilities.is_empty(),
        !state.effects.is_empty(),
        !state.cues.is_empty(),
        !state.removed_tags.is_empty(),
        !state.revoked_abilities.is_empty(),
        !state.stopped_abilities.is_empty(),
        !state.ended_effects.is_empty(),
        !state.ended_cues.is_empty(),
    ]);
    writer.bits(written, 12)?;
    write_values(writer, &state.attributes)?;
    write_values(writer, &state.current_attributes)?;
    if !state.tags.is_empty() {
        writer.count(state.tags.len(), MOST_ENTRIES)?;
        for (tag, count) in &state.tags {
            writer.name(tag)?;
            writer.packed(u64::from(*count))?;
        }
    }
    write_definitions(writer, &state.abilities)?;
    write_definitions(writer, &state.running_abilities)?;
    if !state.effects.is_empty() {
        writer.count(state.effects.len(), MOST_ENTRIES)?;
        state
            .effects
            .iter()
            .try_for_each(|effect| write_effect(writer, effect))?;
    }
    write_listed(writer, &state.cues)?;
    write_listed(writer, &state.removed_tags)?;
    write_definitions(writer, &state.revoked_abilities)?;
    write_definitions(writer, &state.stopped_abilities)?;
    if !state.ended_effects.is_empty() {
        writer.count(state.ended_effects.len(), MOST_ENTRIES)?;
        state
            .ended_effects
            .iter()
            .try_for_each(|&id| writer.packed(id))?;
    }
    write_listed(writer, &state.ended_cues)
}

// An empty list is not written: the mask already says so.

fn write_values(writer: &mut BitWriter<'_>, values: &[(Rc<str>, f64)]) -> Option<()> {
    if values.is_empty() {
        return Some(());
    }
    writer.count(values.len(), MOST_ENTRIES)?;
    values.iter().try_for_each(|(name, value)| {
        writer.name(name)?;
        writer.float32(*value)
    })
}

fn write_listed(writer: &mut BitWriter<'_>, names: &[Rc<str>]) -> Option<()> {
    if names.is_empty() {
        return Some(());
    }
    writer.names(names, MOST_ENTRIES)
}

fn write_definitions(writer: &mut BitWriter<'_>, ids: &[DefinitionId]) -> Option<()> {
    if ids.is_empty() {
        return Some(());
    }
    writer.count(ids.len(), MOST_ENTRIES)?;
    ids.iter().try_for_each(|id| writer.word(id.value()))
}

fn write_effect(writer: &mut BitWriter<'_>, effect: &EffectState) -> Option<()> {
    writer.packed(effect.id)?;
    writer.word(effect.definition.value())?;
    let differs = [
        effect.stacks != 1,
        effect.seconds != 0.0,
        effect.turns != 0,
        effect.inhibited,
    ];
    writer.bits(mask(differs), 4)?;
    if effect.stacks != 1 {
        writer.signed(effect.stacks)?;
    }
    if effect.seconds != 0.0 {
        writer.float32(effect.seconds)?;
    }
    if effect.turns != 0 {
        writer.signed(effect.turns)?;
    }
    Some(())
}

pub(super) fn read_state(reader: &mut BitReader<'_>) -> Option<NetState> {
    let mut state = NetState {
        delta: reader.flag()?,
        ..NetState::default()
    };
    let written = reader.bits(12)?;
    if holds(written, 0) {
        state.attributes = read_values(reader)?;
    }
    if holds(written, 1) {
        state.current_attributes = read_values(reader)?;
    }
    if holds(written, 2) {
        let count = reader.count(MOST_ENTRIES)?;
        for _ in 0..count {
            let tag = reader.name()?;
            let held = u32::try_from(reader.packed()?).ok()?;
            if held > MOST_TAG_COUNT || state.tags.iter().any(|(other, _)| *other == tag) {
                return None;
            }
            state.tags.push((tag, held));
        }
    }
    if holds(written, 3) {
        state.abilities = read_definitions(reader)?;
    }
    if holds(written, 4) {
        state.running_abilities = read_definitions(reader)?;
    }
    if holds(written, 5) {
        let count = reader.count(MOST_ENTRIES)?;
        for _ in 0..count {
            state.effects.push(read_effect(reader)?);
        }
    }
    if holds(written, 6) {
        state.cues = reader.names(MOST_ENTRIES)?;
    }
    if holds(written, 7) {
        state.removed_tags = reader.names(MOST_ENTRIES)?;
    }
    if holds(written, 8) {
        state.revoked_abilities = read_definitions(reader)?;
    }
    if holds(written, 9) {
        state.stopped_abilities = read_definitions(reader)?;
    }
    if holds(written, 10) {
        let count = reader.count(MOST_ENTRIES)?;
        state.ended_effects = (0..count).map(|_| reader.packed()).collect::<Option<_>>()?;
    }
    if holds(written, 11) {
        state.ended_cues = reader.names(MOST_ENTRIES)?;
    }
    state.fits_limits().then_some(state)
}

fn read_values(reader: &mut BitReader<'_>) -> Option<Vec<(Rc<str>, f64)>> {
    let count = reader.count(MOST_ENTRIES)?;
    let mut values: Vec<(Rc<str>, f64)> = Vec::new();
    for _ in 0..count {
        let name = reader.name()?;
        let value = reader.float32()?;
        if values.iter().any(|(other, _)| *other == name) {
            return None;
        }
        values.push((name, value));
    }
    Some(values)
}

fn read_definitions(reader: &mut BitReader<'_>) -> Option<Vec<DefinitionId>> {
    let count = reader.count(MOST_ENTRIES)?;
    (0..count).map(|_| definition(reader)).collect()
}

fn read_effect(reader: &mut BitReader<'_>) -> Option<EffectState> {
    let id = reader.packed()?;
    let mut effect = EffectState::new(id, definition(reader)?);
    let differs = reader.bits(4)?;
    if holds(differs, 0) {
        effect.stacks = reader.signed()?;
    }
    if holds(differs, 1) {
        effect.seconds = reader.float32()?;
    }
    if holds(differs, 2) {
        effect.turns = reader.signed()?;
    }
    effect.inhibited = holds(differs, 3);
    Some(effect)
}

pub(super) fn write_cue(writer: &mut BitWriter<'_>, cue: &CueWire) -> Option<()> {
    writer.name(&cue.tag)?;
    let named = [cue.instigator, cue.target, cue.source, cue.causer];
    let measured = [
        cue.raw_magnitude,
        cue.normalized_magnitude,
        cue.effect_level,
        cue.ability_level,
    ];
    let written = mask([
        cue.matched.is_some(),
        named[0].is_some(),
        named[1].is_some(),
        named[2].is_some(),
        named[3].is_some(),
        measured[0] != 0.0,
        measured[1] != 0.0,
        measured[2] != 0.0,
        measured[3] != 0.0,
        cue.stacks != 1,
        !cue.source_tags.is_empty(),
        !cue.target_tags.is_empty(),
        cue.location.is_some(),
        cue.normal.is_some(),
    ]);
    writer.bits(written, 14)?;
    if let Some(matched) = &cue.matched {
        let same = *matched == cue.tag;
        writer.flag(same)?;
        if !same {
            writer.name(matched)?;
        }
    }
    for id in named.into_iter().flatten() {
        writer.signed(id.value())?;
    }
    for value in measured.into_iter().filter(|&value| value != 0.0) {
        writer.float32(value)?;
    }
    if cue.stacks != 1 {
        writer.signed(cue.stacks)?;
    }
    if !cue.source_tags.is_empty() {
        writer.names(&cue.source_tags, MOST_CARRIED_TAGS)?;
    }
    if !cue.target_tags.is_empty() {
        writer.names(&cue.target_tags, MOST_CARRIED_TAGS)?;
    }
    if let Some(location) = &cue.location {
        writer.position(location)?;
    }
    match &cue.normal {
        Some(normal) => writer.normal(normal),
        None => Some(()),
    }
}

pub(super) fn read_cue(reader: &mut BitReader<'_>) -> Option<CueWire> {
    let mut cue = CueWire::new(reader.name()?);
    let written = reader.bits(14)?;
    if holds(written, 0) {
        cue.matched = Some(if reader.flag()? {
            Rc::clone(&cue.tag)
        } else {
            reader.name()?
        });
    }
    cue.instigator = optional(written, 1, || entity(reader))?;
    cue.target = optional(written, 2, || entity(reader))?;
    cue.source = optional(written, 3, || entity(reader))?;
    cue.causer = optional(written, 4, || entity(reader))?;
    for (index, value) in [
        (5, &mut cue.raw_magnitude),
        (6, &mut cue.normalized_magnitude),
        (7, &mut cue.effect_level),
        (8, &mut cue.ability_level),
    ] {
        if holds(written, index) {
            *value = reader.float32()?;
        }
    }
    if holds(written, 9) {
        cue.stacks = reader.signed()?;
    }
    if holds(written, 10) {
        cue.source_tags = reader.names(MOST_CARRIED_TAGS)?;
    }
    if holds(written, 11) {
        cue.target_tags = reader.names(MOST_CARRIED_TAGS)?;
    }
    cue.location = optional(written, 12, || reader.position(3))?;
    cue.normal = optional(written, 13, || reader.normal(3))?;
    Some(cue)
}

pub(super) fn write_event(writer: &mut BitWriter<'_>, event: &EventWire) -> Option<()> {
    writer.name(&event.tag)?;
    let written = mask([
        event.instigator.is_some(),
        event.target.is_some(),
        event.definitions[0].is_some(),
        event.definitions[1].is_some(),
        event.magnitude != 0.0,
        !event.instigator_tags.is_empty(),
        !event.target_tags.is_empty(),
    ]);
    writer.bits(written, 7)?;
    for id in [event.instigator, event.target].into_iter().flatten() {
        writer.signed(id.value())?;
    }
    for id in event.definitions.into_iter().flatten() {
        writer.word(id.value())?;
    }
    if event.magnitude != 0.0 {
        writer.float32(event.magnitude)?;
    }
    if !event.instigator_tags.is_empty() {
        writer.names(&event.instigator_tags, MOST_CARRIED_TAGS)?;
    }
    if !event.target_tags.is_empty() {
        writer.names(&event.target_tags, MOST_CARRIED_TAGS)?;
    }
    Some(())
}

pub(super) fn read_event(reader: &mut BitReader<'_>) -> Option<EventWire> {
    let mut event = EventWire::new(reader.name()?);
    let written = reader.bits(7)?;
    event.instigator = optional(written, 0, || entity(reader))?;
    event.target = optional(written, 1, || entity(reader))?;
    event.definitions[0] = optional(written, 2, || definition(reader))?;
    event.definitions[1] = optional(written, 3, || definition(reader))?;
    if holds(written, 4) {
        event.magnitude = reader.float32()?;
    }
    if holds(written, 5) {
        event.instigator_tags = reader.names(MOST_CARRIED_TAGS)?;
    }
    if holds(written, 6) {
        event.target_tags = reader.names(MOST_CARRIED_TAGS)?;
    }
    Some(event)
}

pub(super) fn write_aim(writer: &mut BitWriter<'_>, aim: &NetAim) -> Option<()> {
    writer.count(aim.hits.len(), MOST_HITS)?;
    for hit in &aim.hits {
        writer.flag(matches!(hit.place, Some(Place::Plane { .. })))?;
        writer.flag(hit.entity.is_some())?;
        writer.flag(hit.place.is_some())?;
        if let Some(id) = hit.entity {
            writer.signed(id.value())?;
        }
        match &hit.place {
            Some(Place::Plane { position, normal }) => {
                writer.position(position)?;
                writer.normal(normal)?;
            }
            Some(Place::Space { position, normal }) => {
                writer.position(position)?;
                writer.normal(normal)?;
            }
            None => {}
        }
    }
    Some(())
}

pub(super) fn read_aim(reader: &mut BitReader<'_>) -> Option<NetAim> {
    let count = reader.count(MOST_HITS)?;
    let mut aim = NetAim::default();
    for _ in 0..count {
        let flat = reader.flag()?;
        let named = reader.flag()?;
        let placed = reader.flag()?;
        let entity = if named { Some(entity(reader)?) } else { None };
        let place = if !placed {
            None
        } else if flat {
            let [x, y, _] = reader.position(2)?;
            let [normal_x, normal_y, _] = reader.normal(2)?;
            Some(Place::Plane {
                position: [x, y],
                normal: [normal_x, normal_y],
            })
        } else {
            Some(Place::Space {
                position: reader.position(3)?,
                normal: reader.normal(3)?,
            })
        };
        aim.hits.push(NetHit { entity, place });
    }
    Some(aim)
}
