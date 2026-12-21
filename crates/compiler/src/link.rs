//! A game whose document says everything the cores need (the items, quests and
//! rules that make its content) links them: the compiler writes the content and
//! what installs it into the crate, and lays the cores out beside it.

use crate::cores;
use crate::emit::{Generated, SourceFile};

const CONTENT: &str = "pub fn content(";

/// What the library does with the content when the engine loads it: one world,
/// and the adapters of the cores that stand on it.
const INSTALL: &str = "
/// Hands the rules and the content of the game to the adapters: the one
/// library of the game holds the one world.
pub fn install() {
    let mut declared = gas_core::tags::TagDeclarations::default();
    // @tags
    let (Ok(table), Ok(held)) = (
        gas_core::tags::TagTable::build(&declared),
        gas_core::tags::TagTable::build(&declared),
    ) else {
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
    let mut library = gas_core::library::Library::default();
    // @declare
    let Some(content) = content(&library, &held) else {
        return fault(\"the content of the game could not be built from its rules\");
    };
    rpg_godot::install(content);
    gas_godot::install(world, library);
}

pub fn forget() {
    rpg_godot::forget();
    gas_godot::shutdown();
}

fn fault(what: &str) {
    godot::global::push_error(&[godot::prelude::ToGodot::to_variant(&godot::prelude::GString::from(what))]);
}
";

const TAGS: &str = "if tags(&mut declared).is_none() {
        return fault(\"the tags of the game could not be declared\");
    }";
const DECLARE: &str = "if declare(&mut library, &held).is_none() {
        return fault(\"the rules of the game could not be declared\");
    }";

fn install(content: &str) -> String {
    let tags = if content.contains("pub fn tags(") {
        TAGS
    } else {
        ""
    };
    let declare = if content.contains("pub fn declare(") {
        DECLARE
    } else {
        ""
    };
    INSTALL
        .replacen("// @tags", tags, 1)
        .replacen("// @declare", declare, 1)
}

/// Whether `content` is whole: the one function that builds what is installed.
pub(crate) fn whole(content: &str) -> bool {
    content.contains(CONTENT)
}

fn replaced(generated: &mut Generated, path: &str, edit: impl Fn(&str) -> String) {
    if let Some(file) = generated.files.iter_mut().find(|file| file.path == path) {
        file.text = edit(&file.text);
    }
}

/// Add the content, what installs it and the cores to a compiled game.
pub(crate) fn apply(generated: &mut Generated, content: &str) {
    generated.files.push(SourceFile {
        path: String::from("src/content.rs"),
        text: [content, &install(content)].concat(),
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
