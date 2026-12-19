//! Functions others can ask for: what the engine is told of them, and what
//! lets a request in.

use super::names::{Names, ident};
use crate::ir::{Function, Program, Variant};
use crate::refusal::Refusal;
use visual::semantic::{Caller, Remote, Transfer};

pub(super) fn attribute(remote: &Remote) -> String {
    let caller = match remote.caller {
        Caller::Authority => "authority",
        Caller::Anyone => "any_peer",
    };
    let transfer = match remote.transfer {
        Transfer::Reliable => "reliable",
        Transfer::Unreliable => "unreliable",
        Transfer::Ordered => "unreliable_ordered",
    };
    let here = if remote.local {
        "call_local"
    } else {
        "call_remote"
    };
    let channel = ["channel = ", &remote.channel.to_string()].concat();
    let words = [caller, transfer, here, channel.as_str()];
    ["#[rpc(", &words.join(", "), ")]"].concat()
}

/// A call of `function` with `args` once its check lets it in.
pub(super) fn guarded(
    (program, names): (&Program, &Names<'_>),
    function: &Function,
    (args, site): (&[String], &str),
) -> Result<String, Refusal> {
    let check = function.remote.and_then(|(_, check)| check);
    let mut checks = program.functions.iter().filter(|held| {
        Some(held.id) == check && held.owner == function.owner && held.variant == Variant::Plain
    });
    let check = checks.next();
    let check = check.ok_or(Refusal::internal("a check that is gone"))?;
    // The first argument is two: the object and how it is referred to.
    let places: Vec<String> = (0..=args.len())
        .map(|at| ["given.", &at.to_string()].concat())
        .collect();
    let copies: Vec<String> = places
        .iter()
        .enumerate()
        .map(|(at, place)| match at {
            0 => place.clone(),
            _ => [place, ".clone()"].concat(),
        })
        .collect();
    let name = ident(&function.name);
    Ok([
        "{ let given = (",
        &args.join(", "),
        ",); if functions::",
        &names.of(check),
        "(",
        &copies.join(", "),
        ")? { functions::",
        &names.of(function),
        "(",
        &places.join(", "),
        ") } else { support::turn_away(&given.1, \"",
        &name,
        "\", ",
        site,
        ") } }",
    ]
    .concat())
}
