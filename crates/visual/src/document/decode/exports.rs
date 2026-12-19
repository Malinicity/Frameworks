//! How a member is shown by Godot.

use super::super::{FormatError, Problem};
use super::lines::Line;
use crate::graph::{Float, SymbolId};
use crate::semantic::{Exported, Hint, Layers, MAX_FLAGS, Range, Symbols};

fn boxed(line: &mut Line<'_>) -> Result<Box<str>, FormatError> {
    Ok(line.text()?.into_boxed_str())
}

fn number(line: &mut Line<'_>) -> Result<Float, FormatError> {
    let held = Float::new(line.parse()?);
    held.ok_or(line.fail(Problem::Malformed))
}

/// Whether the next word is `word`, which is then read.
pub(super) fn passed(line: &mut Line<'_>, word: &str) -> bool {
    let mut ahead = line.clone();
    let found = !line.at_text() && ahead.word().is_ok_and(|held| held == word);
    if found {
        *line = ahead;
    }
    found
}

fn range(line: &mut Line<'_>) -> Result<Range, FormatError> {
    Ok(Range {
        min: number(line)?,
        max: number(line)?,
        step: number(line)?,
        suffix: boxed(line)?,
        below: passed(line, "below"),
        above: passed(line, "above"),
    })
}

fn flags(line: &mut Line<'_>) -> Result<Vec<Box<str>>, FormatError> {
    let mut names = Vec::new();
    while line.at_text() {
        if names.len() == MAX_FLAGS {
            return Err(line.fail(Problem::Malformed));
        }
        names.push(boxed(line)?);
    }
    Ok(names)
}

fn hint(line: &mut Line<'_>) -> Result<Hint, FormatError> {
    Ok(match line.word()? {
        "plain" => Hint::None,
        "range" => Hint::Range(range(line)?),
        "multiline" => Hint::Multiline,
        "file" => Hint::File(boxed(line)?),
        "folder" => Hint::Folder,
        "flags" => Hint::Flags(flags(line)?),
        "easing" => Hint::Easing,
        word => {
            let mut layers = Layers::ALL.into_iter();
            let found = layers.find(|held| held.word() == word);
            Hint::Layers(found.ok_or(line.fail(Problem::Malformed))?)
        }
    })
}

/// `export <member> "name" <hint> [group "…" [subgroup "…"]] [help "…"]
/// [get=<function>] [set=<function>]`, after the member it is of.
pub(super) fn export(mut line: Line<'_>, symbols: &mut Symbols) -> Result<(), FormatError> {
    let id = SymbolId::new(line.parse()?);
    let mut export = Exported::named(&line.text()?);
    export.hint = hint(&mut line)?;
    for (word, held) in [
        ("group", &mut export.group),
        ("subgroup", &mut export.subgroup),
    ] {
        if passed(&mut line, word) {
            *held = Some(boxed(&mut line)?);
        }
    }
    if passed(&mut line, "help") {
        export.help = boxed(&mut line)?;
    }
    for (word, held) in [
        ("get=", &mut export.accessors.get),
        ("set=", &mut export.accessors.set),
    ] {
        if line.rest().trim_start_matches(' ').starts_with(word) {
            *held = Some(SymbolId::new(line.assignment(word)?));
        }
    }
    line.finish()?;
    let last = symbols.variables.last_mut();
    let last = last.filter(|held| held.id == id && held.export.is_none());
    let last = last.ok_or(line.fail(Problem::Malformed))?;
    last.export = Some(Box::new(export));
    Ok(())
}
