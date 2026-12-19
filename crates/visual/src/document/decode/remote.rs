//! What a function says of being asked for by the games of others:
//! `remote=<caller> <transfer> channel=<number> [local] [check=<function>]`.

use super::super::FormatError;
use super::super::encode::{CALLERS, TRANSFERS};
use super::super::names::value;
use super::Problem;
use super::exports::passed;
use super::lines::Line;
use crate::graph::SymbolId;
use crate::semantic::Remote;

pub(super) const REMOTE: &str = "remote=";
const CHECK: &str = "check=";

pub(super) fn read(caller: &str, line: &mut Line<'_>) -> Result<Remote, FormatError> {
    let malformed = line.fail(Problem::Malformed);
    let caller = value(&CALLERS, caller).ok_or(malformed)?;
    let malformed = line.fail(Problem::Malformed);
    let transfer = value(&TRANSFERS, line.word()?).ok_or(malformed)?;
    let channel = line.assignment("channel=")?;
    let local = passed(line, "local");
    let checked = line.rest().trim_start_matches(' ').starts_with(CHECK);
    let check = if checked {
        Some(SymbolId::new(line.assignment(CHECK)?))
    } else {
        None
    };
    Ok(Remote {
        caller,
        local,
        transfer,
        channel,
        check,
    })
}
