//! A packet: the schema, the flags, the fingerprint of the shared names when
//! the body uses them, and one message.

use super::payload::{read_map, write_map};
use super::serialize::{
    read_aim, read_cue, read_event, read_state, write_aim, write_cue, write_event, write_state,
};
use super::{Batch, BitReader, BitWriter, Body, MAX_BYTES, Message, MessageKind};
use super::{NameTable, NetEntityId, PredictionKey};
use crate::identity::DefinitionId;
use std::num::NonZeroI64;

pub const SCHEMA_VERSION: u8 = 4;
const SHARED_NAMES: u8 = 1;
const NO_INPUT: i64 = -1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeError {
    UnsupportedSchema,
    Malformed,
    Incomplete,
    /// The sender numbers its names by another table.
    ProtocolMismatch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EncodeError {
    Incomplete,
    /// A value is out of range or the packet does not fit.
    Unsendable,
}

/// Writes the packet of `message` into `packet`.
pub fn encode(
    message: &Message,
    names: Option<&NameTable>,
    packet: &mut Vec<u8>,
) -> Result<(), EncodeError> {
    packet.clear();
    if !message.is_complete() {
        return Err(EncodeError::Incomplete);
    }
    let mut writer = BitWriter::new(names);
    write_message(&mut writer, message, false).ok_or(EncodeError::Unsendable)?;
    let shared = names.filter(|_| writer.used_shared_names());
    let body = writer.finish().ok_or(EncodeError::Unsendable)?;
    packet.push(SCHEMA_VERSION);
    match shared {
        Some(names) => {
            packet.push(SHARED_NAMES);
            packet.extend_from_slice(&names.fingerprint().to_le_bytes());
        }
        None => packet.push(0),
    }
    packet.extend_from_slice(&body);
    if packet.len() > MAX_BYTES {
        packet.clear();
        return Err(EncodeError::Unsendable);
    }
    Ok(())
}

pub fn decode(packet: &[u8], names: Option<&NameTable>) -> Result<Message, DecodeError> {
    if packet.len() > MAX_BYTES {
        return Err(DecodeError::Malformed);
    }
    let [version, rest @ ..] = packet else {
        return Err(DecodeError::Malformed);
    };
    if *version != SCHEMA_VERSION {
        return Err(DecodeError::UnsupportedSchema);
    }
    let [flags, rest @ ..] = rest else {
        return Err(DecodeError::Malformed);
    };
    let (body, shared) = match *flags {
        0 => (rest, None),
        SHARED_NAMES => {
            let [a, b, c, d, body @ ..] = rest else {
                return Err(DecodeError::Malformed);
            };
            let fingerprint = u32::from_le_bytes([*a, *b, *c, *d]);
            let known = names.filter(|names| names.fingerprint() == fingerprint);
            (body, Some(known.ok_or(DecodeError::ProtocolMismatch)?))
        }
        _ => return Err(DecodeError::Malformed),
    };
    let mut reader = BitReader::new(body, shared);
    let message = read_message(&mut reader, false)?;
    if !reader.is_exhausted() {
        return Err(DecodeError::Malformed);
    }
    if !message.is_complete() {
        return Err(DecodeError::Incomplete);
    }
    Ok(message)
}

fn write_message(writer: &mut BitWriter<'_>, message: &Message, batched: bool) -> Option<()> {
    if !message.is_complete() || (batched && message.kind == MessageKind::Batch) {
        return None;
    }
    writer.bits(message.kind as u64, 5)?;
    writer.signed(message.entity.value())?;
    let fields = [
        message.definition.is_some(),
        message.run.is_some(),
        message.prediction.is_some(),
        message.sequence != 0,
        carries_body(message),
        !message.payload.is_empty(),
        message.baseline != 0,
        message.ticket != 0,
    ];
    let mask = fields
        .iter()
        .enumerate()
        .map(|(index, &written)| u64::from(written) << index)
        .sum();
    writer.bits(mask, 8)?;
    if let Some(definition) = message.definition {
        writer.word(definition.value())?;
    }
    if let Some(run) = message.run {
        writer.signed(run.get())?;
    }
    if let Some(key) = message.prediction {
        writer.signed(key.peer)?;
        writer.signed(key.value.get())?;
    }
    for number in [message.sequence, message.baseline, message.ticket] {
        if number != 0 {
            writer.signed(number)?;
        }
    }
    if carries_body(message) {
        write_body(writer, message)?;
    }
    if !message.payload.is_empty() {
        write_map(writer, &message.payload, 0)?;
    }
    Some(())
}

/// Whether the body is the one the kind of message holds.
fn carries_body(message: &Message) -> bool {
    use MessageKind as Kind;
    match message.kind {
        Kind::StateSnapshot | Kind::StateDelta => matches!(message.body, Body::State(_)),
        Kind::TargetData => matches!(message.body, Body::Aim(_)),
        Kind::GameplayEvent => matches!(message.body, Body::Event(_)),
        Kind::InputPressed | Kind::InputReleased => true,
        Kind::Batch => matches!(message.body, Body::Batch(_)),
        Kind::Cue => matches!(message.body, Body::Cue(_)),
        _ => false,
    }
}

fn write_body(writer: &mut BitWriter<'_>, message: &Message) -> Option<()> {
    if message.kind.is_input() {
        let input = match message.body {
            Body::Input(input) => input,
            _ => NO_INPUT,
        };
        return writer.signed(input);
    }
    match &message.body {
        Body::State(state) => write_state(writer, state),
        Body::Aim(aim) => write_aim(writer, aim),
        Body::Event(event) => write_event(writer, event),
        Body::Cue(cue) => write_cue(writer, cue),
        Body::Batch(batch) => write_batch(writer, batch),
        Body::None | Body::Input(_) => None,
    }
}

fn write_batch(writer: &mut BitWriter<'_>, batch: &Batch) -> Option<()> {
    if batch.messages.is_empty() {
        return None;
    }
    writer.flag(batch.atomic)?;
    writer.count(batch.messages.len(), Batch::MOST_MESSAGES)?;
    batch
        .messages
        .iter()
        .try_for_each(|member| write_message(writer, member, true))
}

fn read_message(reader: &mut BitReader<'_>, batched: bool) -> Result<Message, DecodeError> {
    let malformed = DecodeError::Malformed;
    let number = reader.bits(5).ok_or(malformed)?;
    let kind = usize::try_from(number)
        .ok()
        .and_then(|number| MessageKind::ALL.get(number).copied())
        .filter(|&kind| !(batched && kind == MessageKind::Batch))
        .ok_or(malformed)?;
    let entity = reader.signed().ok_or(malformed)?;
    let entity = NetEntityId::new(entity).ok_or(DecodeError::Incomplete)?;
    let mut message = Message::new(kind, entity);
    read_fields(reader, &mut message).ok_or(malformed)?;
    Ok(message)
}

fn read_fields(reader: &mut BitReader<'_>, message: &mut Message) -> Option<()> {
    let mask = reader.bits(8)?;
    let holds = |index: u32| mask & (1 << index) != 0;
    if holds(0) {
        message.definition = Some(DefinitionId::new(reader.word()?)?);
    }
    if holds(1) {
        message.run = Some(NonZeroI64::new(reader.signed()?)?);
    }
    if holds(2) {
        let peer = reader.signed()?;
        let value = NonZeroI64::new(reader.signed()?)?;
        message.prediction = Some(PredictionKey { peer, value });
    }
    if holds(3) {
        message.sequence = reader.signed()?;
    }
    if holds(6) {
        message.baseline = reader.signed()?;
    }
    if holds(7) {
        message.ticket = reader.signed().filter(|&ticket| ticket != 0)?;
    }
    if holds(4) {
        message.body = read_body(reader, message.kind)?;
    }
    if holds(5) {
        message.payload = read_map(reader, 0)?;
    }
    Some(())
}

fn read_body(reader: &mut BitReader<'_>, kind: MessageKind) -> Option<Body> {
    use MessageKind as Kind;
    Some(match kind {
        Kind::StateSnapshot | Kind::StateDelta => Body::State(Box::new(read_state(reader)?)),
        Kind::TargetData => Body::Aim(read_aim(reader)?),
        Kind::GameplayEvent => Body::Event(read_event(reader)?),
        Kind::InputPressed | Kind::InputReleased => Body::Input(reader.signed()?),
        Kind::Batch => Body::Batch(read_batch(reader)?),
        Kind::Cue => Body::Cue(read_cue(reader)?),
        _ => return None,
    })
}

fn read_batch(reader: &mut BitReader<'_>) -> Option<Batch> {
    let atomic = reader.flag()?;
    let count = reader.count(Batch::MOST_MESSAGES)?;
    if count == 0 {
        return None;
    }
    let messages = (0..count)
        .map(|_| read_message(reader, true).ok().filter(Message::is_complete))
        .collect::<Option<_>>()?;
    Some(Batch { atomic, messages })
}
