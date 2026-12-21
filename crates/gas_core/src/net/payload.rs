//! The free-form values an activation may carry.

use super::{BitReader, BitWriter};
use std::rc::Rc;

const MOST_DEPTH: u32 = 8;
const MOST_ENTRIES: usize = 256;
const MOST_TEXT_BYTES: usize = 4096;
const TAG_BITS: u32 = 4;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Nothing,
    Bool(bool),
    Whole(i64),
    Fraction(f64),
    Text(String),
    Name(Rc<str>),
    Vector2([f32; 2]),
    Vector3([f32; 3]),
    List(Vec<Value>),
    Map(Vec<(Value, Value)>),
}

pub(super) fn write_map(
    writer: &mut BitWriter<'_>,
    entries: &[(Value, Value)],
    depth: u32,
) -> Option<()> {
    writer.count(entries.len(), MOST_ENTRIES)?;
    entries.iter().try_for_each(|(key, value)| {
        write_value(writer, key, depth)?;
        write_value(writer, value, depth)
    })
}

fn write_value(writer: &mut BitWriter<'_>, value: &Value, depth: u32) -> Option<()> {
    if depth > MOST_DEPTH {
        return None;
    }
    let tag = match value {
        Value::Nothing => 0,
        Value::Bool(false) => 1,
        Value::Bool(true) => 2,
        Value::Whole(_) => 3,
        Value::Fraction(_) => 4,
        Value::Text(_) => 5,
        Value::Name(name) if !name.is_empty() => 6,
        Value::Name(_) => 7,
        Value::Vector2(_) => 8,
        Value::Vector3(_) => 9,
        Value::List(_) => 10,
        Value::Map(_) => 11,
    };
    writer.bits(tag, TAG_BITS)?;
    match value {
        Value::Nothing | Value::Bool(_) => Some(()),
        Value::Whole(whole) => writer.signed(*whole),
        Value::Fraction(fraction) => writer.float64(*fraction),
        Value::Text(text) if text.len() <= MOST_TEXT_BYTES => writer.text(text),
        Value::Text(_) => None,
        Value::Name(name) if name.is_empty() => Some(()),
        Value::Name(name) => writer.name(name),
        Value::Vector2(parts) => write_floats(writer, parts),
        Value::Vector3(parts) => write_floats(writer, parts),
        Value::List(items) => {
            writer.count(items.len(), MOST_ENTRIES)?;
            items
                .iter()
                .try_for_each(|item| write_value(writer, item, depth + 1))
        }
        Value::Map(entries) => write_map(writer, entries, depth + 1),
    }
}

fn write_floats(writer: &mut BitWriter<'_>, parts: &[f32]) -> Option<()> {
    parts
        .iter()
        .try_for_each(|&part| writer.float32(f64::from(part)))
}

pub(super) fn read_map(reader: &mut BitReader<'_>, depth: u32) -> Option<Vec<(Value, Value)>> {
    let count = reader.count(MOST_ENTRIES)?;
    let mut entries: Vec<(Value, Value)> = Vec::new();
    for _ in 0..count {
        let key = read_value(reader, depth)?;
        let value = read_value(reader, depth)?;
        if entries.iter().any(|(held, _)| *held == key) {
            return None;
        }
        entries.push((key, value));
    }
    Some(entries)
}

fn read_value(reader: &mut BitReader<'_>, depth: u32) -> Option<Value> {
    if depth > MOST_DEPTH {
        return None;
    }
    Some(match reader.bits(TAG_BITS)? {
        0 => Value::Nothing,
        1 => Value::Bool(false),
        2 => Value::Bool(true),
        3 => Value::Whole(reader.signed()?),
        4 => Value::Fraction(reader.float64()?),
        5 => Value::Text(reader.text(MOST_TEXT_BYTES)?),
        6 => Value::Name(reader.name()?),
        7 => Value::Name("".into()),
        8 => Value::Vector2([read_part(reader)?, read_part(reader)?]),
        9 => Value::Vector3([read_part(reader)?, read_part(reader)?, read_part(reader)?]),
        10 => {
            let count = reader.count(MOST_ENTRIES)?;
            let items = (0..count).map(|_| read_value(reader, depth + 1));
            Value::List(items.collect::<Option<_>>()?)
        }
        11 => Value::Map(read_map(reader, depth + 1)?),
        _ => return None,
    })
}

fn read_part(reader: &mut BitReader<'_>) -> Option<f32> {
    Some(reader.float32()? as f32)
}
