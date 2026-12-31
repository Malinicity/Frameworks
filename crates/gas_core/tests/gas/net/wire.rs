//! The bytes of the original protocol: primitives, messages and refusals.

use gas_core::identity::DefinitionId;
use gas_core::net::{
    Batch, BitReader, BitWriter, Body, CueWire, DecodeError, EffectState, EventWire, Message,
    MessageKind, NameTable, NetAim, NetEntityId, NetHit, NetState, PredictionKey, Value, decode,
    encode,
};
use gas_core::signals::Place;
use gas_core::values::string_hash;
use std::num::NonZeroI64;
use std::rc::Rc;

#[derive(Debug)]
pub struct Broken;

type Outcome = Result<(), Broken>;

trait Needed<T> {
    fn needed(self) -> Result<T, Broken>;
}

impl<T> Needed<T> for Option<T> {
    fn needed(self) -> Result<T, Broken> {
        self.ok_or(Broken)
    }
}

fn entity(value: i64) -> Result<NetEntityId, Broken> {
    NetEntityId::new(value).needed()
}

fn definition(value: u32) -> Result<DefinitionId, Broken> {
    DefinitionId::new(value).needed()
}

fn key(peer: i64, value: i64) -> Result<PredictionKey, Broken> {
    Ok(PredictionKey {
        peer,
        value: NonZeroI64::new(value).needed()?,
    })
}

#[test]
fn primitives_match_bytes_worked_out_from_the_format() -> Outcome {
    let mut writer = BitWriter::new(None);
    writer.bits(1, 1).needed()?;
    writer.bits(0b101, 3).needed()?;
    writer.packed(300).needed()?;
    writer.signed(-1).needed()?;
    writer.align().needed()?;
    writer.text("Hi").needed()?;
    let bytes = writer.finish().needed()?;
    assert_eq!(bytes, [0xCB, 0x2A, 0x10, 0x00, 0x02, 0x48, 0x69]);
    let mut reader = BitReader::new(&bytes, None);
    assert_eq!(reader.bits(1), Some(1));
    assert_eq!(reader.bits(3), Some(0b101));
    assert_eq!(reader.packed(), Some(300));
    assert_eq!(reader.signed(), Some(-1));
    reader.align().needed()?;
    assert_eq!(reader.text(8).as_deref(), Some("Hi"));
    assert!(reader.is_exhausted());
    Ok(())
}

#[test]
fn numbers_round_trip_and_bad_ones_are_refused() -> Outcome {
    let mut writer = BitWriter::new(None);
    for value in [0, 1, -1, 63, -64, i64::MAX, i64::MIN] {
        writer.signed(value).needed()?;
    }
    writer.float32(1.5).needed()?;
    writer.float64(0.1).needed()?;
    assert_eq!(writer.float32(f64::NAN), None);
    let mut writer_too_big = BitWriter::new(None);
    assert_eq!(writer_too_big.float32(1e300), None);
    assert_eq!(writer_too_big.count(5, 4), None);
    let mut writer = BitWriter::new(None);
    for value in [0, 1, -1, 63, -64, i64::MAX, i64::MIN] {
        writer.signed(value).needed()?;
    }
    writer.float32(1.5).needed()?;
    writer.float64(0.1).needed()?;
    let bytes = writer.finish().needed()?;
    let mut reader = BitReader::new(&bytes, None);
    for value in [0, 1, -1, 63, -64, i64::MAX, i64::MIN] {
        assert_eq!(reader.signed(), Some(value));
    }
    assert_eq!(reader.float32(), Some(1.5));
    assert_eq!(reader.float64(), Some(0.1));
    // Eleven groups, a text with a zero and a count with nothing behind it.
    let endless = [0xFF; 11];
    assert_eq!(BitReader::new(&endless, None).signed(), None);
    assert_eq!(BitReader::new(&[2, b'a', 0], None).text(8), None);
    assert_eq!(BitReader::new(&[2, 0xC0, 0x80], None).text(8), None);
    assert_eq!(BitReader::new(&[200, 0], None).count(1024), None);
    Ok(())
}

#[test]
fn positions_and_normals_are_quantized_as_the_original_does() -> Outcome {
    let mut writer = BitWriter::new(None);
    writer.position(&[1.0, -1.0, 0.0]).needed()?;
    writer.position(&[2.0e7, 0.5]).needed()?;
    writer.normal(&[0.0, 1.0, -1.0]).needed()?;
    let bytes = writer.finish().needed()?;
    // Scaled by a hundred, eight bits wide.
    assert_eq!(bytes.first().copied().map(|byte| byte & 0x7F), Some(72));
    let mut reader = BitReader::new(&bytes, None);
    assert_eq!(reader.position(3), Some([1.0, -1.0, 0.0]));
    assert_eq!(reader.position(2), Some([2.0e7, 0.5, 0.0]));
    assert_eq!(reader.normal(3), Some([0.0, 1.0, -1.0]));
    Ok(())
}

/// A whole float too large for a coordinate is no coordinate: narrowed it
/// would be infinite.
#[test]
fn a_position_too_large_to_narrow_is_refused() -> Outcome {
    for whole in [1e39, -1e39] {
        let mut writer = BitWriter::new(None);
        // Width zero and flagged: the components are whole 64-bit floats.
        writer.bits(1 << 6, 7).needed()?;
        writer.float64(whole).needed()?;
        let bytes = writer.finish().needed()?;
        assert_eq!(BitReader::new(&bytes, None).position(1), None);
    }
    Ok(())
}

#[test]
fn a_grant_is_the_bytes_of_the_format() -> Outcome {
    let mut grant = Message::new(MessageKind::Grant, entity(7)?);
    grant.definition = Some(definition(0x0102_0304)?);
    grant.sequence = 1;
    let mut bytes = Vec::new();
    encode(&grant, None, &mut bytes).map_err(|_| Broken)?;
    assert_eq!(
        bytes,
        [0x04, 0x00, 0xC0, 0x21, 0x81, 0x60, 0x40, 0x20, 0x40, 0x00]
    );
    assert_eq!(decode(&bytes, None), Ok(grant));
    Ok(())
}

fn text(value: &str) -> Rc<str> {
    Rc::from(value)
}

fn state() -> Result<NetState, Broken> {
    let mut state = NetState::delta();
    state.attributes.push((text("Health"), 75.0));
    state.current_attributes.push((text("Health"), 80.0));
    state.tags.push((text("State.Burning"), 2));
    state.abilities.push(definition(9)?);
    state.running_abilities.push(definition(9)?);
    state.effects.push(EffectState {
        id: 4,
        definition: definition(11)?,
        stacks: 3,
        seconds: 2.5,
        turns: 1,
        inhibited: true,
    });
    state.effects.push(EffectState::new(5, definition(11)?));
    state.cues.push(text("Cue.Fire"));
    state.removed_tags.push(text("State.Marked"));
    state.revoked_abilities.push(definition(8)?);
    state.stopped_abilities.push(definition(7)?);
    state.ended_effects.push(3);
    state.ended_cues.push(text("Cue.Ice"));
    Ok(state)
}

/// One complete message of every kind.
fn every_kind() -> Result<Vec<Message>, Broken> {
    let owner = entity(7)?;
    let run = NonZeroI64::new(3);
    let guess = key(2, 5)?;
    let make = |kind| {
        let mut message = Message::new(kind, owner);
        message.sequence = 12;
        message
    };
    let mut all = Vec::new();
    for kind in [MessageKind::Grant, MessageKind::Revoke] {
        let mut message = make(kind);
        message.definition = Some(definition(9)?);
        all.push(message);
    }
    let mut request = make(MessageKind::ActivationRequest);
    request.definition = Some(definition(9)?);
    request.prediction = Some(guess);
    request.payload = vec![
        (Value::Name(text("aim")), Value::Vector3([1.0, 2.0, 3.0])),
        (
            Value::Whole(-4),
            Value::List(vec![
                Value::Nothing,
                Value::Bool(true),
                Value::Bool(false),
                Value::Fraction(0.25),
                Value::Text("north".into()),
                Value::Name(text("")),
                Value::Vector2([0.5, -0.5]),
                Value::Map(vec![(Value::Whole(1), Value::Whole(2))]),
            ]),
        ),
    ];
    all.push(request);
    for kind in [
        MessageKind::ActivationConfirm,
        MessageKind::ActivationReject,
        MessageKind::ActivationFinished,
        MessageKind::ActivationCancelled,
    ] {
        let mut message = make(kind);
        message.definition = Some(definition(9)?);
        message.run = run;
        message.prediction = Some(guess);
        all.push(message);
    }
    let mut snapshot = Message::new(MessageKind::StateSnapshot, owner);
    snapshot.body = Body::State(Box::new(state()?));
    snapshot.ticket = 2;
    all.push(snapshot);
    let mut delta = Message::new(MessageKind::StateDelta, owner);
    delta.body = Body::State(Box::new(NetState::delta()));
    delta.baseline = 41;
    all.push(delta);
    let mut cue = make(MessageKind::Cue);
    cue.body = Body::Cue(CueWire {
        matched: Some(text("Cue.Fire")),
        instigator: Some(owner),
        target: Some(entity(8)?),
        causer: Some(owner),
        raw_magnitude: 30.0,
        normalized_magnitude: 0.5,
        effect_level: 2.0,
        ability_level: 1.0,
        stacks: 4,
        source_tags: vec![text("State.Burning")],
        target_tags: vec![text("State.Burning")],
        location: Some([1.0, 0.0, -1.0]),
        normal: Some([0.0, 1.0, 0.0]),
        ..CueWire::new(text("Cue.Fire.Big"))
    });
    all.push(cue);
    let mut aim = make(MessageKind::TargetData);
    aim.run = run;
    aim.prediction = Some(guess);
    aim.body = Body::Aim(NetAim {
        hits: vec![
            NetHit {
                entity: Some(owner),
                place: None,
            },
            NetHit {
                entity: None,
                place: Some(Place::Space {
                    position: [1.0, 2.0, 3.0],
                    normal: [0.0, 1.0, 0.0],
                }),
            },
            NetHit {
                entity: None,
                place: Some(Place::Plane {
                    position: [4.0, 5.0],
                    normal: [-1.0, 0.0],
                }),
            },
        ],
    });
    all.push(aim);
    for kind in [MessageKind::GenericConfirm, MessageKind::GenericCancel] {
        all.push(make(kind));
    }
    let mut event = make(MessageKind::GameplayEvent);
    event.body = Body::Event(EventWire {
        instigator: Some(owner),
        target: Some(owner),
        definitions: [Some(definition(3)?), None],
        magnitude: 2.0,
        instigator_tags: vec![text("State.Burning")],
        target_tags: vec![text("State.Marked")],
        ..EventWire::new(text("Event.Hit"))
    });
    all.push(event);
    for kind in [MessageKind::InputPressed, MessageKind::InputReleased] {
        let mut message = make(kind);
        message.definition = Some(definition(9)?);
        message.body = Body::Input(2);
        all.push(message);
    }
    let mut ack = make(MessageKind::StateAck);
    ack.baseline = 3;
    all.push(ack);
    let mut resync = make(MessageKind::StateResync);
    resync.ticket = 6;
    all.push(resync);
    let mut batch = make(MessageKind::Batch);
    batch.body = Body::Batch(Batch {
        atomic: false,
        messages: all.iter().take(2).cloned().collect(),
    });
    all.push(batch);
    Ok(all)
}

#[test]
fn every_kind_round_trips_with_and_without_shared_names() -> Outcome {
    let names = NameTable::of(["State.Burning", "Cue.Fire", "Event.Hit"]);
    let all = every_kind()?;
    assert_eq!(all.len(), 19);
    for message in all {
        for shared in [None, Some(&names)] {
            let mut bytes = Vec::new();
            encode(&message, shared, &mut bytes).map_err(|_| Broken)?;
            assert_eq!(decode(&bytes, shared), Ok(message.clone()));
        }
    }
    Ok(())
}

#[test]
fn the_name_table_is_sorted_and_fingerprinted_like_the_original() {
    let names = NameTable::of(["B.a", "A.b", "B.a", ""]);
    assert_eq!(names.len(), 2);
    assert_eq!(names.index_of("A.b"), Some(0));
    assert_eq!(names.name_at(1).map(|name| &**name), Some("B.a"));
    assert_eq!(names.fingerprint(), string_hash("A.b\nB.a"));
}

#[test]
fn every_refusal_is_typed() -> Outcome {
    let names = NameTable::of(["State.Burning"]);
    let other = NameTable::of(["State.Marked"]);
    let mut message = Message::new(MessageKind::StateDelta, entity(1)?);
    let mut state = NetState::delta();
    state.tags.push((text("State.Burning"), 1));
    message.body = Body::State(Box::new(state));
    let mut bytes = Vec::new();
    encode(&message, Some(&names), &mut bytes).map_err(|_| Broken)?;
    assert_eq!(
        decode(&bytes, Some(&other)),
        Err(DecodeError::ProtocolMismatch)
    );
    assert_eq!(decode(&bytes, None), Err(DecodeError::ProtocolMismatch));
    let mut old = bytes.clone();
    old.iter_mut().take(1).for_each(|byte| *byte = 3);
    assert_eq!(
        decode(&old, Some(&names)),
        Err(DecodeError::UnsupportedSchema)
    );
    let mut long = bytes.clone();
    long.push(0);
    assert_eq!(decode(&long, Some(&names)), Err(DecodeError::Malformed));
    assert_eq!(decode(&[], None), Err(DecodeError::Malformed));
    // A grant that names no definition.
    let mut grant = Message::new(MessageKind::Grant, entity(1)?);
    assert!(encode(&grant, None, &mut Vec::new()).is_err());
    grant.kind = MessageKind::GenericConfirm;
    let mut bytes = Vec::new();
    encode(&grant, None, &mut bytes).map_err(|_| Broken)?;
    // The kind is in the low bits of the third byte.
    bytes
        .iter_mut()
        .skip(2)
        .take(1)
        .for_each(|byte| *byte &= 0xE0);
    assert_eq!(decode(&bytes, None), Err(DecodeError::Incomplete));
    Ok(())
}

#[test]
fn truncated_and_damaged_packets_never_panic() -> Outcome {
    let names = NameTable::of(["State.Burning"]);
    for message in every_kind()? {
        let mut bytes = Vec::new();
        encode(&message, Some(&names), &mut bytes).map_err(|_| Broken)?;
        for length in 0..bytes.len() {
            let short = bytes.get(..length).needed()?;
            assert!(decode(short, Some(&names)).is_err());
        }
        for position in 0..bytes.len() {
            for bit in 0..8 {
                let mut damaged = bytes.clone();
                damaged
                    .iter_mut()
                    .skip(position)
                    .take(1)
                    .for_each(|byte| *byte ^= 1 << bit);
                // Whatever it says, saying it must be safe.
                let _read = decode(&damaged, Some(&names));
            }
        }
    }
    Ok(())
}

#[test]
fn a_state_keeps_its_limits_and_merges_deltas() -> Outcome {
    let mut before = NetState::snapshot();
    before.attributes.push((text("Health"), 100.0));
    before.tags.push((text("State.Marked"), 1));
    before.effects.push(EffectState::new(3, definition(11)?));
    before.cues.push(text("Cue.Ice"));
    before.abilities.push(definition(8)?);
    let after = before.merged(&state()?);
    assert_eq!(after.attributes, [(text("Health"), 75.0)]);
    assert_eq!(after.tags, [(text("State.Burning"), 2)]);
    assert_eq!(after.abilities, [definition(9)?]);
    let ids: Vec<u64> = after.effects.iter().map(|effect| effect.id).collect();
    assert_eq!(ids, [4, 5]);
    assert_eq!(after.cues, [text("Cue.Fire")]);
    assert!(before.fits_limits());
    before.tags.push((text("State.Burning"), 1024));
    assert!(!before.fits_limits());
    let mut twice = NetState::snapshot();
    twice.effects.push(EffectState::new(3, definition(11)?));
    twice.effects.push(EffectState::new(3, definition(11)?));
    assert!(!twice.fits_limits());
    let mut many = NetState::snapshot();
    many.ended_effects = (0..1024).collect();
    assert!(!many.fits_limits());
    Ok(())
}
