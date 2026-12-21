//! A game whose document says everything the cores need (the items, quests and
//! rules that make its content) links them: the compiler writes the content and
//! what installs it into the crate, and lays the cores out beside it.

use crate::cores;
use crate::emit::{Generated, SourceFile};

use crate::written::Install;

/// The start of what the library does when the engine loads it: the tags and rules the game
/// declares, and the one world they make.
fn setup(gas: bool) -> String {
    let (declared, library) = if gas {
        ("let mut declared", "let mut library")
    } else {
        ("let declared", "let library")
    };
    let tags = if gas {
        "\n    if tags(&mut declared).is_none() {\n        return fault(\"the tags of the game could not be declared\");\n    }"
    } else {
        ""
    };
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
        tags,
        "
    let Ok(table) = gas_core::tags::TagTable::build(&declared) else {
        return fault(\"the tags of the game could not be built\");
    };
    let config = gas_core::world::WorldConfig {
        limits: gas_core::world::Limits::default(),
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
        "\n",
    ]
    .concat()
}

const FAULT: &str = "
fn fault(what: &str) {
    godot::global::push_error(&[godot::prelude::ToGodot::to_variant(&godot::prelude::GString::from(what))]);
}
";

/// What the library does with the content when the engine loads it, by what the document
/// holds: the world alone, or the world and the content of the cores that stand on it.
fn template(install: Install) -> String {
    match install {
        Install::Gas => [
            &setup(true),
            "    if gas_godot::install(world, library).is_err() {
        return fault(\"the game was already installed, or its world is at work\");
    }
}

pub fn forget() {
    gas_godot::shutdown();
}
",
            FAULT,
        ]
        .concat(),
        Install::Rpg { gas } => [
            &setup(gas),
            "    let Some(content) = content(&library, world.table()) else {
        return fault(\"the content of the game could not be built from its rules\");
    };
    if rpg_godot::install_game(world, library, content).is_err() {
        return fault(\"the game was already installed, or its world is at work\");
    }
}

pub fn forget() {
    rpg_godot::forget_game();
}
",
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
pub(crate) fn apply(generated: &mut Generated, content: &str, install: Install) {
    generated.files.push(SourceFile {
        path: String::from("src/content.rs"),
        text: [content, &template(install)].concat(),
    });
    replaced(generated, "Cargo.toml", |text| {
        text.replacen(
            "\n\n[lints.rust]",
            &["\n", cores::DEPENDENCIES, "\n[lints.rust]"].concat(),
            1,
        )
    });
    replaced(generated, "src/lib.rs", |text| {
        text.replacen("mod construct;", "mod construct;\npub mod content;", 1)
            .replacen(
                "// @init",
                "fn on_stage_init(stage: InitStage) {\n            if stage == InitStage::Scene {\n                crate::content::install();\n            }\n        }\n",
                1,
            )
            .replacen("// @forget", "crate::content::forget();", 1)
    });
    generated.cores = cores::files();
}
