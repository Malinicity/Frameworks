//! Records of tables and timelines.

use super::super::names::{CLOCKS, TRACKS, value};
use super::super::values::read_typed;
use super::super::{Dialect, FormatError, Problem};
use super::interfaces;
use super::lines::{Line, Lines};
use super::symbols::identity;
use super::{admit, reserve};
use crate::graph::{Float, SymbolId};
use crate::semantic::{
    Content, Curve, Held, Key, Lanes, MAX_KEYS, MAX_ROWS, MAX_TRACKS, Row, Source, Symbols, Table,
    Timeline, Track,
};

fn real(line: &mut Line<'_>) -> Result<Float, FormatError> {
    let held = line.parse()?;
    Float::new(held).ok_or(line.fail(Problem::Malformed))
}

pub(super) fn table(
    mut head: Line<'_>,
    lines: &mut Lines<'_>,
    symbols: &mut Symbols,
    dialect: Dialect,
) -> Result<(), FormatError> {
    let id = identity(&mut head)?;
    let name = head.text()?.into_boxed_str();
    let of = SymbolId::new(head.assignment("of=")?);
    let source = if head.is_done() {
        Source::Here
    } else {
        Source::Elsewhere {
            origin: interfaces::origin(&mut head)?,
            parts: Vec::new(),
        }
    };
    head.finish()?;
    let mut rows = Vec::new();
    loop {
        let mut line = lines.required()?;
        if line.word()? == "end" {
            line.keyword("table")?;
            line.finish()?;
            reserve(&mut symbols.contents, line.number())?;
            let what = Held::Table(Table { of, rows, source });
            symbols.contents.push(Content { id, name, what });
            return Ok(());
        }
        admit(&line, rows.len(), MAX_ROWS)?;
        let name = line.text()?.into_boxed_str();
        let value = read_typed(&mut line, dialect)?;
        line.finish()?;
        reserve(&mut rows, line.number())?;
        rows.push(Row { name, value });
    }
}

pub(super) fn timeline(
    mut head: Line<'_>,
    lines: &mut Lines<'_>,
    symbols: &mut Symbols,
) -> Result<(), FormatError> {
    let id = identity(&mut head)?;
    let name = head.text()?.into_boxed_str();
    let mut held = Timeline::new(SymbolId::new(head.assignment("owner=")?));
    held.next_track = head.assignment("tracks=")?;
    held.next_key = head.assignment("keys=")?;
    let length = Float::new(head.assignment("length=")?);
    held.length = length.ok_or(head.fail(Problem::Malformed))?;
    held.clock = value(&CLOCKS, head.word()?).ok_or(head.fail(Problem::Malformed))?;
    while !head.is_done() {
        match head.word()? {
            "repeats" if !held.repeats && !held.starts => held.repeats = true,
            "starts" if !held.starts => held.starts = true,
            _ => return Err(head.fail(Problem::Malformed)),
        }
    }
    loop {
        let mut line = lines.required()?;
        match line.word()? {
            "track" => {
                admit(&line, held.tracks.len(), MAX_TRACKS)?;
                let id = line.parse()?;
                let sort = value(&TRACKS, line.word()?).ok_or(line.fail(Problem::Malformed))?;
                let name = line.text()?.into_boxed_str();
                line.finish()?;
                reserve(&mut held.tracks, line.number())?;
                held.tracks.push(Track {
                    id,
                    name,
                    sort,
                    keys: Vec::new(),
                });
            }
            "key" => {
                let misplaced = line.fail(Problem::Malformed);
                let track = held.tracks.last_mut().ok_or(misplaced)?;
                admit(&line, track.keys.len(), MAX_KEYS)?;
                let key = key(&mut line, track.sort.lanes())?;
                reserve(&mut track.keys, line.number())?;
                track.keys.push(key);
            }
            "end" => {
                line.keyword("timeline")?;
                line.finish()?;
                reserve(&mut symbols.contents, line.number())?;
                let what = Held::Timeline(held);
                symbols.contents.push(Content { id, name, what });
                return Ok(());
            }
            _ => return Err(line.fail(Problem::Malformed)),
        }
    }
}

fn key(line: &mut Line<'_>, count: usize) -> Result<Key, FormatError> {
    let lanes = |line: &mut Line<'_>| -> Result<Lanes, FormatError> {
        let mut held = Lanes::default();
        for lane in held.iter_mut().take(count) {
            *lane = real(line)?;
        }
        Ok(held)
    };
    let id = line.parse()?;
    let time = real(line)?;
    let value = lanes(line)?;
    let curve = if line.is_done() {
        Curve::Linear
    } else {
        match line.word()? {
            "constant" => Curve::Constant,
            "cubic" => Curve::Cubic {
                arrive: lanes(line)?,
                leave: lanes(line)?,
            },
            _ => return Err(line.fail(Problem::Malformed)),
        }
    };
    line.finish()?;
    Ok(Key {
        id,
        time,
        value,
        curve,
    })
}
