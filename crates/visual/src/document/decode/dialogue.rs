//! The record of a dialogue.

use super::super::{FormatError, Problem};
use super::lines::{Line, Lines};
use super::symbols::identity;
use super::{admit, reserve};
use crate::graph::SymbolId;
use crate::semantic::{
    Act, Beat, Check, Content, Dialogue, Held, MAX_BEATS, MAX_OFFERS, Offer, Symbols, Then,
};

pub(super) fn dialogue(
    mut head: Line<'_>,
    lines: &mut Lines<'_>,
    symbols: &mut Symbols,
) -> Result<(), FormatError> {
    let id = identity(&mut head)?;
    let name = head.text()?.into_boxed_str();
    head.finish()?;
    let mut held = Dialogue::default();
    loop {
        let mut line = lines.required()?;
        let word = line.word()?;
        if word == "end" {
            line.keyword("dialogue")?;
            line.finish()?;
            reserve(&mut symbols.contents, line.number())?;
            let what = Held::Dialogue(held);
            symbols.contents.push(Content { id, name, what });
            return Ok(());
        }
        admit(&line, held.beats.len(), MAX_BEATS)?;
        let beat = beat(word, &mut line, lines)?;
        reserve(&mut held.beats, line.number())?;
        held.beats.push(beat);
    }
}

fn beat(word: &str, line: &mut Line<'_>, lines: &mut Lines<'_>) -> Result<Beat, FormatError> {
    let beat = match word {
        "say" => Beat::Say {
            speaker: line.parse()?,
            text: line.text()?.into_boxed_str(),
            then: then(line)?,
        },
        "ask" => Beat::Ask {
            into: line.parse()?,
            then: then(line)?,
        },
        "event" => Beat::Event {
            key: line.parse()?,
            then: then(line)?,
        },
        "call" => Beat::Call {
            dialogue: target(line)?,
            then: then(line)?,
        },
        "wait" => Beat::Wait {
            millis: line.parse()?,
            then: then(line)?,
        },
        "do" => Beat::Do {
            act: act(line)?,
            then: then(line)?,
        },
        "branch" => Beat::Branch {
            check: check(line)?,
            then: then(line)?,
            otherwise: then(line)?,
        },
        "offer" => {
            let count: usize = line.parse()?;
            admit(line, count, MAX_OFFERS + 1)?;
            line.finish()?;
            return offers(count, lines);
        }
        _ => return Err(line.fail(Problem::Malformed)),
    };
    line.finish()?;
    Ok(beat)
}

fn offers(count: usize, lines: &mut Lines<'_>) -> Result<Beat, FormatError> {
    let mut options = Vec::new();
    for _ in 0..count {
        let mut line = lines.required()?;
        line.keyword("option")?;
        let text = line.text()?.into_boxed_str();
        let disabled = match line.word()? {
            "plain" => None,
            "disabled" => Some(line.text()?.into_boxed_str()),
            _ => return Err(line.fail(Problem::Malformed)),
        };
        let (shown, usable) = (check(&mut line)?, check(&mut line)?);
        let then = then(&mut line)?;
        line.finish()?;
        options.push(Offer {
            text,
            disabled,
            shown,
            usable,
            then,
        });
    }
    Ok(Beat::Offer { options })
}

fn then(line: &mut Line<'_>) -> Result<Then, FormatError> {
    match line.word()? {
        "end" => Ok(Then::End),
        at => Ok(Then::Beat(
            at.parse().map_err(|_| line.fail(Problem::Malformed))?,
        )),
    }
}

pub(super) fn check(line: &mut Line<'_>) -> Result<Check, FormatError> {
    let word = line.word()?;
    let malformed = line.fail(Problem::Malformed);
    if Check::make(word, 0, 0).ok_or(malformed)? == Check::Always {
        return Ok(Check::Always);
    }
    let (key, value) = (line.parse()?, line.parse()?);
    Check::make(word, key, value).ok_or(line.fail(Problem::Malformed))
}

pub(super) fn act(line: &mut Line<'_>) -> Result<Act, FormatError> {
    let word = line.word()?;
    let malformed = line.fail(Problem::Malformed);
    let counted = Act::make(word, 0, 0).ok_or(malformed)?.count().is_some();
    let key = line.parse()?;
    let count = if counted { line.parse()? } else { 0 };
    let made = Act::make(word, key, count).ok_or(line.fail(Problem::Malformed))?;
    if made.handed().is_some() {
        let (give, units) = (line.parse()?, line.parse()?);
        return Ok(made.handing(give, units));
    }
    Ok(made)
}

pub(super) fn target(line: &mut Line<'_>) -> Result<Option<SymbolId>, FormatError> {
    let word = line.word()?;
    if word == "none" {
        return Ok(None);
    }
    word.parse()
        .map(|number| Some(SymbolId::new(number)))
        .map_err(|_| line.fail(Problem::Malformed))
}
