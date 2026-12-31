//! One node line: its kind, what it says about itself and what its breakpoint
//! does.

use super::Line;
use crate::document::names::{KINDS, TARGETS, kind, pin, value};
use crate::document::values::{read_body, read_typed};
use crate::document::{Dialect, FormatError, Problem};
use crate::graph::{
    Compare, Condition, Constant, DataType, Given, Hits, Kind, Message, NodeRecord, Position,
    Properties, SymbolId, Trigger, Watched,
};
use crate::semantic::MAX_FIELDS;

pub(super) fn node(line: &mut Line<'_>, dialect: Dialect) -> Result<NodeRecord, FormatError> {
    let id = line.parse()?;
    let word = line.word()?;
    let named = if dialect.semantic() {
        kind(word, dialect)
    } else {
        value(&KINDS, word)
    };
    let kind = named.ok_or(line.fail(Problem::UnknownName))?;
    let mut properties = Properties {
        target: value(&TARGETS, line.word()?).ok_or(line.fail(Problem::UnknownName))?,
        ..Properties::default()
    };
    let mut title = None;
    let mut literal = None;
    let mut given = Vec::new();
    let mut trigger = Trigger::default();
    while !line.is_done() {
        if line.at_text() {
            title = Some(line.text()?.into_boxed_str());
            line.finish()?;
            break;
        }
        match line.word()? {
            "disabled" if properties.enabled && !properties.breakpoint => {
                properties.enabled = false;
            }
            "breakpoint" if !properties.breakpoint => properties.breakpoint = true,
            word @ ("off" | "when" | "hits" | "log" | "show")
                if properties.breakpoint && dialect.triggers() =>
            {
                does(line, word, &mut trigger)?;
            }
            "development" if dialect.development() && !properties.development => {
                properties.development = true;
            }
            "value" if literal.is_none() => {
                let Kind::Literal(ty) = kind else {
                    return Err(line.fail(Problem::Malformed));
                };
                literal = Some(read_body(line, ty, dialect)?);
            }
            // A Make node has the most inputs: one for each field.
            "with" if dialect.keeps() && given.len() < MAX_FIELDS => {
                let word = line.word()?;
                let pin = pin(word).ok_or(line.fail(Problem::UnknownName))?;
                given.push((pin, read_typed(line, dialect)?));
            }
            _ => return Err(line.fail(Problem::Malformed)),
        }
    }
    let given = Given::new(given).ok_or(line.fail(Problem::Malformed))?;
    if matches!(kind, Kind::Literal(_)) != literal.is_some() || !trigger.admit() {
        return Err(line.fail(Problem::Malformed));
    }
    Ok(NodeRecord {
        id,
        kind,
        title,
        position: Position::new(0, 0),
        properties,
        trigger: trigger.boxed(),
        literal,
        given,
    })
}

/// One thing the breakpoint does, said after `word`. Each is said once, but
/// for the values of a message.
pub(super) fn does(
    line: &mut Line<'_>,
    word: &str,
    trigger: &mut Trigger,
) -> Result<(), FormatError> {
    let malformed = line.fail(Problem::Malformed);
    match word {
        "off" if !trigger.off => trigger.off = true,
        "when" if trigger.condition.is_none() => {
            let value = watched(line)?;
            let compare = Compare::of(line.word()?).ok_or(malformed)?;
            let ty = match line.word()? {
                "integer" => DataType::Integer,
                "float" => DataType::Float,
                "boolean" => DataType::Boolean,
                _ => return Err(malformed),
            };
            let against = Constant::parse(ty, line.word()?).ok_or(malformed)?;
            trigger.condition = Some(Condition {
                value,
                compare,
                against,
            });
        }
        "hits" if trigger.hits.is_none() => {
            let how = match line.word()? {
                "exactly" => Hits::Exactly,
                "from" => Hits::From,
                "every" => Hits::Every,
                _ => return Err(malformed),
            };
            trigger.hits = Some(how(line.parse()?));
        }
        "log" if trigger.log.is_none() => {
            trigger.log = Some(Message {
                text: line.text()?.into_boxed_str(),
                values: Vec::new(),
            });
        }
        "show" => {
            let value = watched(line)?;
            let log = trigger.log.as_mut().ok_or(malformed)?;
            log.values.push(value);
        }
        _ => return Err(malformed),
    }
    Ok(())
}

fn watched(line: &mut Line<'_>) -> Result<Watched, FormatError> {
    let malformed = line.fail(Problem::Malformed);
    match line.word()? {
        "output" => {
            let node = line.parse()?;
            let pin = pin(line.word()?).ok_or(malformed)?;
            Ok(Watched::Output { node, pin })
        }
        "variable" => Ok(Watched::Variable(SymbolId::new(line.parse()?))),
        _ => Err(malformed),
    }
}
