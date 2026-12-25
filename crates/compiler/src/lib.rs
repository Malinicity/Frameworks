//! Ahead-of-time compiler from visual documents to safe Rust.
//!
//! The crate is pure: it reads immutable authoring documents and produces
//! source text and the map that ties it back to the graph. It starts no
//! process and touches no file; it works on a thread of its own, which it
//! joins before it returns. Building and publishing the result is the job
//! of the `builder` crate.

#![forbid(unsafe_code)]
#![deny(clippy::panic, clippy::indexing_slicing)]

mod abilities;
mod aid;
mod attributes;
mod browse;
mod construct;
mod cores;
mod dialogue;
mod emit;
mod fnv;
mod gas;
mod host;
mod identity;
mod input;
mod ir;
mod items;
mod limits;
mod link;
mod live;
mod lower;
mod native;
mod origin;
mod quests;
mod readable;
mod refusal;
mod rows;
mod states;
mod structure;
mod tools;
// The documents the behaviour tests build, for tests of what is private here.
#[cfg(test)]
#[path = "../tests/cases/support.rs"]
mod support;
mod verify;
mod written;

pub use browse::browse;
pub use cores::cores_digest;
pub use dialogue::{WRITTEN, accepted_events};
pub use emit::{
    BoundaryType, Contract, Declared, Export, Generated, Kept, LeftOut, ParamKind, Position,
    Relied, Resumption, SOURCES, Seen, Sort, SourceFile, Tool, ToolParam,
};
pub use fnv::Fnv;
pub use identity::{CATALOG, SCHEMA, VERSION};
pub use input::Input;
pub use origin::{Continued, Map, Origin, Part, PartKind, ReceiverRole, Site, SiteId, Span, Use};
pub use readable::{Instanced, Label, Readable, Scalar, Value};
pub use written::content;
/// The names, in the symbols of a Debug build of the game, of the tables that
/// record where execution has been, what its waits did and what each node and
/// function cost.
pub const PASSED_SYMBOL: &str = "frameworks_game::trace::PASSED";
pub const WAITS_SYMBOL: &str = "frameworks_game::trace::WAITED";
pub const PROFILE_SYMBOL: &str = "frameworks_game::trace::PROFILE";
/// The table of a Debug build where the values its frames cannot give are
/// written, once a debugger says in its first word that it is there.
pub const VALUES_SYMBOL: &str = "frameworks_game::shows::SHOWN";
/// The function a Debug build calls as its library closes, the last time
/// those tables can be read.
pub const CLOSING_SYMBOL: &str = "frameworks_game::trace::closing";
/// The table of a Debug build that links the cores, where it writes what the
/// inspector of ability systems shows while a debugger says it is shown.
pub const INSPECTED_SYMBOL: &str = "frameworks_game::content::INSPECTED";
pub use refusal::{Reason, Refusal, Refusals, Warning};

/// The stack the compilation works on. Lowering follows chains of nodes by
/// recursion, bounded by the document; a thread of its own makes the bound a
/// matter of this number and not of the stack of whoever calls: the main
/// thread of a program may have 1 MiB. The memory is reserved, not used.
const STACK: usize = 64 * 1024 * 1024;

/// Compile the closure of documents in `input` to Rust source.
/// Refused with everything that was found wrong, not only the first of it.
pub fn compile(input: &Input<'_>) -> Result<Generated, Refusals> {
    let done = std::thread::scope(|scope| {
        let worker = std::thread::Builder::new()
            .name(String::from("compiler"))
            .stack_size(STACK)
            .spawn_scoped(scope, || {
                let program = lower::program(input)?;
                let mut found = refusal::Gathered::default();
                tools::check(&program, &mut found)?;
                construct::check(&program, &mut found);
                found.finish()?;
                verify::program(&program)?;
                let mut generated = emit::program(&program).map_err(Refusals::from)?;
                if program.tools {
                    (generated.offered, generated.left_out) = emit::offered(input, &program);
                }
                Ok::<_, Refusals>(generated)
            });
        match worker {
            Ok(running) => match running.join() {
                Ok(done) => done,
                Err(_) => Err(Refusal::internal("the compiler stopped unexpectedly").into()),
            },
            Err(_) => Err(Refusal::internal("a thread for the compiler could not start").into()),
        }
    });
    let told = input.warnings();
    match done {
        Ok(mut generated) => {
            generated.warnings.splice(0..0, told.iter().cloned());
            let mut provider: Option<(
                visual::document::DocumentId,
                String,
                written::Install,
                bool,
            )> = None;
            let mut marks = Vec::new();
            for document in input.documents() {
                let wrote = written::sections(document.symbols())
                    .and_then(|sections| Ok((sections.install()?, sections)));
                let (installs, sections) = match wrote {
                    Ok(done) => done,
                    Err(wrong) => {
                        let why = wrong.why;
                        let refused = match wrong.at {
                            Some(written::At::Beat(dialogue, beat)) => Refusal::at(
                                Reason::BeatContent { why, beat },
                                Origin::declaration(document.id(), dialogue),
                            ),
                            Some(written::At::State(tree, state)) => Refusal::at(
                                Reason::StateContent { why, state },
                                Origin::declaration(document.id(), tree),
                            ),
                            Some(written::At::Tree(tree)) => Refusal::at(
                                Reason::GameContent(why),
                                Origin::declaration(document.id(), tree),
                            ),
                            None => Refusal::at(
                                Reason::GameContent(why),
                                Origin::glue(document.id(), "game content"),
                            ),
                        };
                        return Err(refused.into());
                    }
                };
                let (Some(install), Some(text)) = (installs, sections.render()) else {
                    continue;
                };
                if let Some((first, ..)) = &provider {
                    let second = Refusal::at(
                        Reason::GameContent("Only one game content provider is supported"),
                        Origin::glue(document.id(), "game content"),
                    )
                    .and([Origin::glue(*first, "other provider")]);
                    return Err(second.into());
                }
                marks = sections.marks(&text).collect();
                provider = Some((document.id(), text, install, sections.trees()));
            }
            if let Some((document, text, install, trees)) = provider {
                link::apply(&mut generated, &text, install, trees);
                link::mark(&mut generated, document.number(), marks);
            }
            Ok(generated)
        }
        Err(refused) => Err(refused.with(told)),
    }
}
