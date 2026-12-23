//! The record of a query.

use super::super::{FormatError, Problem};
use super::lines::{Line, Lines};
use super::state_tree::counted;
use super::symbols::identity;
use super::{admit, reserve};
use crate::semantic::{
    Content, FROM, Held, MAX_QUERY_TESTS, Measure, Query, QueryGenerator, QueryPick, QueryTest,
    SPACES, Symbols, TestPart,
};

pub(super) fn query(
    mut head: Line<'_>,
    lines: &mut Lines<'_>,
    symbols: &mut Symbols,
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
                held.generator = generator(&mut line)?;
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
                test(&mut line, &mut held)?;
            }
            "keep" if !kept => {
                held.pick =
                    QueryPick::of(line.word()?).map_err(|_| line.fail(Problem::Malformed))?;
                if held.pick.amount().is_some() {
                    let amount = line.word()?;
                    held.pick
                        .set_amount(amount)
                        .map_err(|_| line.fail(Problem::Malformed))?;
                }
                kept = true;
            }
            _ => return Err(line.fail(Problem::Malformed)),
        }
        line.finish()?;
    }
}

fn generator(line: &mut Line<'_>) -> Result<QueryGenerator, FormatError> {
    let word = line.word()?;
    let mut held = QueryGenerator::of(word).map_err(|_| line.fail(Problem::Malformed))?;
    for at in 0..held.numbers().count() {
        let number = line.word()?;
        held.set(at, number)
            .map_err(|_| line.fail(Problem::Malformed))?;
    }
    Ok(held)
}

/// One test, read through the same gestures that edit it; the whole query is
/// checked with the document.
fn test(line: &mut Line<'_>, held: &mut Query) -> Result<(), FormatError> {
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
        test.set(part, text)
            .map_err(|_| line.fail(Problem::Malformed))?;
    }
    Ok(())
}
