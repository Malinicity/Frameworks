//! `editor mcp`: the machine interface as a server of the Model Context
//! Protocol over its standard streams. It speaks revision 2026-07-28, where
//! every request states its version, and answers the `initialize` handshake of
//! 2025-11-25. A tool is a verb of the interface: this adapter carries the
//! request and the answer and does none of the work itself.

mod edits;
mod protocol;
mod schema;
mod server;
#[cfg(test)]
mod tests;
mod tools;
mod wire;

use crate::api::{self, Permissions, Workspace};
use std::ffi::OsString;
use std::io::{self, Write};
use std::process::ExitCode;

/// The server ended because its client did.
const DONE: u8 = 0;
/// The project cannot be served, or the client can no longer be spoken to.
const REFUSED: u8 = 1;
/// The command line is wrong.
const MISUSED: u8 = 2;

const USAGE: &str = "editor mcp --project DIR [--allow-edit] [--allow-compile] [--allow-execute]
           [--allow-artifact-write] [--allow-export] [--allow-delete]
           [--allow-create] [--allow-all] [--godot EXE] [--trust]

A Model Context Protocol server on its input and output, for one project. Its
tools are the verbs of `editor api`, and the flags mean what they mean there:
without an --allow flag it only reads. It ends when its input does.
";

fn told(mut errors: impl Write, what: &str, code: u8) -> ExitCode {
    // The exit code says it failed even when this cannot be said.
    let _said = errors.write_all(what.as_bytes());
    ExitCode::from(code)
}

pub(crate) fn run(words: Vec<OsString>) -> ExitCode {
    let Some(asked) = api::asked(words) else {
        return told(io::stderr(), USAGE, MISUSED);
    };
    let workspace = match Workspace::open(&asked.root, Permissions::of(&asked.given)) {
        Ok(workspace) => workspace.with(asked.toolchain()),
        Err(why) => {
            let line = [&why.message, "\n"].concat();
            return told(io::stderr(), &line, REFUSED);
        }
    };
    let heard = server::serve(&workspace, io::stdin().lock(), io::stdout());
    ExitCode::from(if heard { DONE } else { REFUSED })
}
