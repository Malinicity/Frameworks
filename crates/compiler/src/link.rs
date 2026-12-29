//! A game whose document says everything the cores need (the items, quests and
//! rules that make its content) links them: the compiler writes the content and
//! what installs it into the crate, and lays the cores out beside it.

use crate::cores;
use crate::emit::{Generated, SourceFile};
use crate::origin::{Origin, ReceiverRole, SiteId, Span};
use crate::readable::{Label, Readable, Scalar, Value};
use crate::states::{Mark, Marked, Read};
use crate::written::Install;
use std::collections::BTreeMap;
use visual::document::DocumentId;
use visual::graph::SymbolId;

mod limits;
pub use limits::{WorldLimit, WorldLimits};

/// Where the content of the document is written.
const CONTENT: &str = "src/content.rs";

/// The start of what the library does when the engine loads it: the tags and rules the game
/// declares, and the one world they make.
fn setup(gas: bool, trees: bool) -> String {
    let declared = if gas || trees {
        "let mut declared"
    } else {
        "let declared"
    };
    let library = if gas {
        "let mut library"
    } else {
        "let library"
    };
    let mut tags = String::new();
    if gas {
        tags.push_str("\n    if tags(&mut declared).is_none() {\n        return fault(\"the tags of the game could not be declared\");\n    }");
    }
    if trees {
        tags.push_str("\n    if state_tags(&mut declared).is_none() {\n        return fault(\"the tags of the state trees could not be declared\");\n    }");
    }
    let declare = if gas {
        "\n    if declare(&mut library, world.table()).is_none() {\n        return fault(\"the rules of the game could not be declared\");\n    }"
    } else {
        ""
    };
    [
        "
/// Hands the rules and the content of the game to the adapters: the one
/// library of the game holds the one world.
pub fn install() {
    ",
        declared,
        " = gas_core::tags::TagDeclarations::default();",
        &tags,
        "
    let Ok(table) = gas_core::tags::TagTable::build(&declared) else {
        return fault(\"the tags of the game could not be built\");
    };
    let config = gas_core::world::WorldConfig {
        limits: limits::world(),
        table,
        random: Box::new(gas_godot::GodotRandom),
    };
    let Ok(world) = gas_core::world::World::new(config) else {
        return fault(\"the world of the game could not be built\");
    };
    ",
        library,
        " = gas_core::library::Library::default();",
        declare,
        "\n    #[cfg(debug_assertions)]\n    gas_godot::inspect(&INSPECTED);\n",
    ]
    .concat()
}

/// Where a Debug build writes what the inspector of a debugger shows. The
/// library of the game holds it, so that its symbols name it.
const INSPECTOR: &str = "
#[cfg(debug_assertions)]
pub static INSPECTED: gas_godot::Inspection = gas_godot::Inspection::new();
";

/// The content takes the room of the world from the source beside it, which is
/// written again when the project chooses another.
const ROOM: &str = "
#[path = \"limits.rs\"]
mod limits;
";

const FAULT: &str = "
fn fault(what: &str) {
    godot::global::push_error(&[godot::prelude::ToGodot::to_variant(&godot::prelude::GString::from(what))]);
}
";

/// What the library does with the content when the engine loads it, by what the document
/// holds: the world alone, or the world and the content of the cores that stand on it.
fn template(install: Install, trees: bool) -> String {
    let (register, unregister) = if trees {
        (
            "    states_godot::install(TREES, QUERIES);\n",
            "    states_godot::forget();\n",
        )
    } else {
        // The crate is a dependency of every game with content; naming it keeps
        // a game without trees from being warned about it.
        ("    use states_godot as _;\n", "")
    };
    match install {
        Install::Gas { rules } => [
            &setup(rules, trees),
            "    if gas_godot::install(world, library).is_err() {
        return fault(\"the game was already installed, or its world is at work\");
    }
",
            register,
            "}\n\npub fn forget() {\n",
            unregister,
            "    gas_godot::shutdown();\n}\n",
            FAULT,
        ]
        .concat(),
        Install::Rpg { gas } => [
            &setup(gas, trees),
            "    let Some(content) = content(&library, world.table()) else {
        return fault(\"the content of the game could not be built from its rules\");
    };
    if rpg_godot::install_game(world, library, content).is_err() {
        return fault(\"the game was already installed, or its world is at work\");
    }
",
            register,
            "}\n\npub fn forget() {\n",
            unregister,
            "    rpg_godot::forget_game();\n}\n",
            FAULT,
        ]
        .concat(),
    }
}

fn replaced(generated: &mut Generated, path: &str, edit: impl Fn(&str) -> String) {
    if let Some(file) = generated.files.iter_mut().find(|file| file.path == path) {
        file.text = edit(&file.text);
    }
}

/// Add the content, what installs it and the cores to a compiled game.
pub(crate) fn apply(generated: &mut Generated, content: &str, install: Install, trees: bool) {
    generated.files.push(limits::file(&WorldLimits::default()));
    generated.files.push(SourceFile {
        path: String::from(CONTENT),
        text: [content, &template(install, trees), ROOM, INSPECTOR].concat(),
    });
    replaced(generated, "Cargo.toml", |text| {
        text.replacen(
            "\n\n[lints.rust]",
            &["\n", cores::DEPENDENCIES, "\n[lints.rust]"].concat(),
            1,
        )
    });
    on_load(
        generated,
        ("pub mod content", "crate::content::install();"),
        "crate::content::forget();",
    );
    generated.cores = cores::files();
}

/// What the library does when the engine loads it, before the calls of [`on_load`].
const ON_STAGE_INIT: &str = "fn on_stage_init(stage: InitStage) {
            if stage == InitStage::Scene {
                // @load
            }
        }
";

/// Adds the declaration `module` to the library, which runs `load` when the engine loads it and
/// `unload` when it lets it go.
pub(crate) fn on_load(generated: &mut Generated, (module, load): (&str, &str), unload: &str) {
    replaced(generated, "src/lib.rs", |text| {
        let declared = ["mod construct;\n", module, ";"].concat();
        let mut text = text.replacen("mod construct;", &declared, 1);
        if !text.contains("// @load") {
            text = text.replacen("// @init", ON_STAGE_INIT, 1);
        }
        text.replacen(
            "// @load",
            &[load, "\n                // @load"].concat(),
            1,
        )
        .replacen(
            "// @forget",
            &[unload, "\n                // @forget"].concat(),
            1,
        )
    });
}

/// What a debugger reads at the line, from `start` to `end`, where the state
/// of `site` is entered.
fn readable(file: u32, (start, end): (u32, u32), site: SiteId, reads: &[Read]) -> Readable {
    let values = reads.iter().map(|read| Value {
        site,
        label: Label::Variable(SymbolId::new(read.identity)),
        local: ["_held_", &read.board.to_string()].concat(),
        scalar: Some(read.scalar),
        ty: String::from(match read.scalar {
            Scalar::Integer => "int",
            Scalar::Float => "float",
            Scalar::Boolean => "bool",
        }),
    });
    let values: Vec<Value> = values.collect();
    let every = (0u32..).zip(&values).map(|(at, _)| at).collect();
    Readable {
        file,
        start,
        end,
        stops: BTreeMap::from([(site, every)]),
        values,
    }
}

/// Map the lines of the content where states are entered, so that a debugger
/// stops there, and those of rules, tasks and query tests, so that one there
/// names them. Must follow [`apply`], whose last file is the content.
pub(crate) fn mark(
    generated: &mut Generated,
    place: impl Fn(SymbolId) -> (DocumentId, SymbolId),
    marks: Vec<Mark>,
) {
    let content = generated
        .files
        .iter()
        .position(|file| file.path == CONTENT)
        .and_then(|at| u32::try_from(at).ok());
    let Some(file) = content else {
        return;
    };
    for (occurrence, held) in (0u32..).zip(marks) {
        let (document, symbol) = place(held.tree);
        let document = document.number();
        let (start, end) = (
            crate::origin::number(held.at.start),
            crate::origin::number(held.at.end),
        );
        let mut reads = Vec::new();
        let site = generated.map.sites.intern(match held.what {
            Marked::State {
                state,
                name,
                reads: offered,
            } => {
                reads = offered;
                Origin::State {
                    document,
                    symbol,
                    state,
                    name,
                }
            }
            Marked::Part(part) => Origin::Part {
                document,
                symbol,
                part,
            },
        });
        if !reads.is_empty() {
            let found = readable(file, (start, end), site, &reads);
            generated.map.readable.push(found);
        }
        generated.map.spans.push(Span {
            file,
            start,
            end,
            site,
            role: ReceiverRole::Free,
            stop: true,
            occurrence,
        });
    }
}
