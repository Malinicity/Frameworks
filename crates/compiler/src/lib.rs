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
mod ability_names;
mod ability_rules;
mod aid;
mod attributes;
mod bound;
mod browse;
mod calculations;
mod construct;
mod cores;
mod dialogue;
mod emit;
mod fnv;
mod gas;
mod gather;
mod host;
mod identity;
mod input;
mod ir;
mod items;
mod limits;
mod link;
mod links;
mod live;
mod lower;
mod native;
mod origin;
mod quests;
mod readable;
mod refusal;
mod relations;
mod rows;
mod states;
mod structure;
mod tools;
mod translations;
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
pub use limits::Bound;
pub use link::{WorldLimit, WorldLimits};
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
/// Given to the game of a Debug build whose run is timed from its first frame:
/// it prints [`CLOCK_LINE`] then.
pub const CLOCK_ARGUMENT: &str = "--frameworks-clock";
pub const CLOCK_LINE: &str = "[run] first frame";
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

/// What of a program runs only where the game has its rules.
struct Ruled {
    /// It is a library of editor tools, which says nothing to a player.
    tools: bool,
    graphs: bool,
    calculations: bool,
}

/// Compile the closure of documents in `input` to Rust source.
/// Refused with everything that was found wrong, not only the first of it.
pub fn compile(input: &Input<'_>) -> Result<Generated, Refusals> {
    let done = std::thread::scope(|scope| {
        let worker = std::thread::Builder::new()
            .name(String::from("compiler"))
            .stack_size(STACK)
            .spawn_scoped(scope, || {
                let mut program = lower::program(input)?;
                let mut found = refusal::Gathered::default();
                tools::check(&program, &mut found)?;
                construct::check(&program, &mut found);
                emit::check_width(&program, &mut found);
                ability_rules::check(input, &program, &mut found)?;
                let named = ability_names::resolve(input, &program, &mut found);
                program.calculations = calculations::resolve(input, &program, &mut found)?;
                links::check(&program, &mut found);
                found.finish()?;
                verify::program(&program)?;
                // What was verified names its rows; what is written counts them.
                ability_names::apply(named, &mut program);
                let ruled = Ruled {
                    tools: program.tools,
                    graphs: !program.abilities.is_empty(),
                    calculations: !program.calculations.is_empty(),
                };
                let mut generated = emit::program(&program).map_err(Refusals::from)?;
                if program.tools {
                    (generated.offered, generated.left_out) = emit::offered(input, &program);
                }
                Ok::<_, Refusals>((generated, ruled))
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
        Ok((mut generated, needs)) => {
            generated.warnings.splice(0..0, told.iter().cloned());
            let documents = input.documents().map(|held| (held.id(), held.symbols()));
            let mut provider = None;
            let mut marks = Vec::new();
            let mut gathered = gather::gather(documents)?;
            if let Some(held) = &mut gathered {
                let tables: Vec<_> = input.documents().map(|held| held.symbols()).collect();
                let symbols = std::mem::take(&mut held.symbols);
                held.symbols = bound::baked(symbols, &tables).map_err(|(id, why, state)| {
                    let (document, symbol) = held.place(id);
                    let reason = match state {
                        Some(state) => Reason::StateContent { why, state },
                        None => Reason::GameContent(why),
                    };
                    Refusal::at(reason, Origin::declaration(document, symbol))
                })?;
            }
            if let Some(held) = &gathered {
                let wrote = written::sections_of(&held.symbols, &held.authored)
                    .and_then(|sections| Ok((sections.install()?, sections)));
                let (installs, sections) = wrote.map_err(|wrong| {
                    let why = wrong.why;
                    let at = |id| {
                        let (document, symbol) = held.place(id);
                        Origin::declaration(document, symbol)
                    };
                    match wrong.at {
                        Some(written::At::Beat(dialogue, beat)) => {
                            Refusal::at(Reason::BeatContent { why, beat }, at(dialogue))
                        }
                        Some(written::At::State(tree, state)) => {
                            Refusal::at(Reason::StateContent { why, state }, at(tree))
                        }
                        Some(written::At::Row(table, row)) => {
                            let reason = Reason::TableContent {
                                why,
                                field: false,
                                at: row,
                            };
                            Refusal::at(reason, at(table))
                        }
                        Some(written::At::Tree(tree)) => {
                            Refusal::at(Reason::GameContent(why), at(tree))
                        }
                        None => Refusal::at(
                            Reason::GameContent(why),
                            Origin::glue(held.first, "game content"),
                        ),
                    }
                })?;
                if let (Some(install), Some(text)) = (installs, sections.render()) {
                    marks = sections.marks(&text).collect();
                    provider = Some((text, install, sections.trees()));
                }
            }
            let ruled = matches!(
                provider,
                Some((
                    _,
                    written::Install::Gas { rules: true } | written::Install::Rpg { gas: true },
                    _
                ))
            );
            if needs.graphs && !ruled {
                return Err(Refusal::new(Reason::Ability(
                    "An ability graph runs in the gameplay world, which needs the rules of the game: a table of attributes, tags or effects.",
                ))
                .into());
            }
            if needs.calculations && !ruled {
                return Err(Refusal::new(Reason::GameContent(
                    "A Calculation or an Execution needs the rules of the game: a table of attributes, tags or effects.",
                ))
                .into());
            }
            if let Some(held) = &gathered
                && let Some((text, install, trees)) = provider
            {
                link::apply(&mut generated, &text, install, trees);
                link::mark(&mut generated, |symbol| held.place(symbol), marks);
            }
            if let Some(held) = gathered.as_ref().filter(|_| !needs.tools) {
                translations::apply(&mut generated, &translations::languages(held)?);
            }
            Ok(generated)
        }
        Err(refused) => Err(refused.with(told)),
    }
}
