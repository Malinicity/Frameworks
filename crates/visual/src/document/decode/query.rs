//! The record of a query.

use super::super::{FormatError, Problem};
use super::lines::{Line, Lines};
use super::state_tree::counted;
use super::symbols::identity;
use super::{admit, reserve};
use crate::semantic::{
    Content, FROM, Held, MAX_QUERY_TESTS, Measure, Query, QueryField, QueryGenerator, QueryPick,
    QueryTest, SPACES, Symbols, TestPart,
};

pub(super) fn query(
    mut head: Line<'_>,
    lines: &mut Lines<'_>,
    symbols: &mut Symbols,
    binds: bool,
) -> Result<(), FormatError> {
    let id = identity(&mut head)?;
    let name = head.text()?.into_boxed_str();
    let space = head.word()?;
    let volume = match SPACES.iter().position(|held| *held == space) {
        Some(at) => at == 1,
        None => return Err(head.fail(Problem::Malformed)),
    };
    let mask = head.assignment("mask=")?;
    head.keyword("about")?;
    let targets = head.text()?.into();
    head.finish()?;
    let mut held = Query {
        volume,
        targets,
        mask,
        tests: Vec::new(),
        ..Query::default()
    };
    let (mut shaped, mut kept, mut identified) = (false, false, false);
    loop {
        let mut line = lines.required()?;
        let word = line.word()?;
        // The identities close the record.
        if identified && word != "end" {
            return Err(line.fail(Problem::Malformed));
        }
        match word {
            "end" => {
                line.keyword("query")?;
                line.finish()?;
                if !(shaped && kept) {
                    return Err(line.fail(Problem::Malformed));
                }
                // Without the line the tests are numbered by where they are.
                if !identified && !held.number() {
                    return Err(line.fail(Problem::Malformed));
                }
                reserve(&mut symbols.contents, line.number())?;
                let what = Held::Query(held);
                symbols.contents.push(Content { id, name, what });
                return Ok(());
            }
            "points" if !shaped => {
                generator(&mut line, &mut held, binds)?;
                shaped = true;
            }
            "ids" => {
                let (issued, identities) = counted(&mut line)?;
                if !held.identify(issued, &identities) {
                    return Err(line.fail(Problem::Malformed));
                }
                identified = true;
            }
            "test" => {
                admit(&line, held.tests.len(), MAX_QUERY_TESTS)?;
                reserve(&mut held.tests, line.number())?;
                test(&mut line, &mut held, binds)?;
            }
            "keep" if !kept => {
                held.pick =
                    QueryPick::of(line.word()?).map_err(|_| line.fail(Problem::Malformed))?;
                if held.pick.amount().is_some() {
                    let amount = line.word()?;
                    set(&line, &mut held, QueryField::Amount, amount, binds)?;
                }
                kept = true;
            }
            _ => return Err(line.fail(Problem::Malformed)),
        }
        line.finish()?;
    }
}

/// One number of the query: written in place, or the cell it is read from.
fn set(
    line: &Line<'_>,
    held: &mut Query,
    field: QueryField,
    text: &str,
    binds: bool,
) -> Result<(), FormatError> {
    let cell = text.starts_with('@');
    let taken = (binds || !cell) && held.take(field, text).is_ok();
    taken.then_some(()).ok_or(line.fail(Problem::Malformed))
}

fn generator(line: &mut Line<'_>, held: &mut Query, binds: bool) -> Result<(), FormatError> {
    let word = line.word()?;
    held.generator = QueryGenerator::of(word).map_err(|_| line.fail(Problem::Malformed))?;
    for at in 0..held.generator.numbers().count() {
        let number = line.word()?;
        set(line, held, QueryField::Number(at), number, binds)?;
    }
    Ok(())
}

/// One test, read through the same gestures that edit it; the whole query is
/// checked with the document.
fn test(line: &mut Line<'_>, held: &mut Query, binds: bool) -> Result<(), FormatError> {
    let word = line.word()?;
    let what = Measure::of(word).map_err(|_| line.fail(Problem::Malformed))?;
    held.tests.push(QueryTest::new(what));
    let at = held.tests.len() - 1;
    let from = line.word()?;
    let numbers = [line.word()?, line.word()?, line.word()?, line.word()?];
    let parts = [
        TestPart::Low,
        TestPart::High,
        TestPart::Weight,
        TestPart::Curve,
    ];
    let found = FROM.iter().position(|held| *held == from);
    let found = found.ok_or(line.fail(Problem::Malformed))?;
    let Some(test) = held.tests.get_mut(at) else {
        return Err(line.fail(Problem::Malformed));
    };
    test.from_target = found == 1;
    for (part, text) in parts.into_iter().zip(numbers) {
        set(line, held, QueryField::Test(at, part), text, binds)?;
    }
    Ok(())
}
