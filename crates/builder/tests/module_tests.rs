//! The unit tests of the handwritten modules of a project run from the crate the
//! editor built, and those modules read the documents by their names.

#[path = "../../compiler/tests/cases/corpus.rs"]
mod corpus;
mod engine;
#[path = "engine/launch.rs"]
mod launch;
#[path = "../../compiler/tests/cases/support.rs"]
mod support;
#[path = "../../compiler/tests/tables/mod.rs"]
mod tables;

use builder::{Profile, Store};
use compiler::{Generated, Input, compile};
use engine::{generated, repository};
use launch::{clear, godot};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use support::{Fixture, Made, Outcome};
use tables::{Said, seconds, text};
use visual::authoring::Authoring;
use visual::graph::{Element, Literal, SymbolId};
use visual::semantic::{Case, Enumeration, RowLink, Source};

const MODULE: &str = "pub fn twice(held: i64) -> i64 {\n    held * 2\n}\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn doubled() {\n        assert_eq!(super::twice(2), 4);\n    }\n\n    #[test]\n    fn wrong_on_purpose() {\n        assert_eq!(super::twice(2), 5);\n    }\n}\n";

fn project() -> Made<PathBuf> {
    let project = repository().join("target/game-module-tests-project");
    clear(&project)?;
    fs::create_dir_all(project.join("rust_modules"))?;
    fs::write(project.join("project.godot"), "config_version=5\n")?;
    fs::write(project.join("rust_modules").join("maths.rs"), MODULE)?;
    Ok(project)
}

#[test]
fn the_tests_of_the_handwritten_modules_run_and_say_which_failed() -> Outcome {
    let root = repository().join("target/game-module-tests-store");
    clear(&root)?;
    let store = Store::open(&root)?
        .with_engine(godot()?)
        .with_project(&project()?);
    let cancel = AtomicBool::new(false);
    let made = generated()?;
    store.build(&made, Profile::Debug, &cancel)?;
    let (succeeded, said) = store.test_modules(&made, Profile::Debug, "modules::", &cancel)?;
    assert!(!succeeded, "{said}");
    assert!(said.contains("1 passed; 1 failed"), "{said}");
    assert!(said.contains("maths::tests::wrong_on_purpose"), "{said}");
    Ok(())
}

/// Every project shares the store of the editor, so another may be built between the build
/// of a project and the run of its tests.
#[test]
fn a_run_tests_its_own_project_though_another_was_built_since() -> Outcome {
    let cancel = AtomicBool::new(false);
    let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("shared-store");
    let mut stores = Vec::new();
    for name in ["first", "second"] {
        let project = base.join(name);
        clear(&project)?;
        fs::create_dir_all(project.join("rust_modules"))?;
        fs::write(project.join("project.godot"), "config_version=5\n")?;
        let module = [
            "#[cfg(test)]\nmod tests {\n    #[test]\n    fn of_the_",
            name,
            "() {}\n}\n",
        ];
        fs::write(project.join("rust_modules").join("own.rs"), module.concat())?;
        let store = Store::open(&base.join("store"))?
            .with_engine(godot()?)
            .with_project(&project);
        stores.push(store);
    }
    let [first, second] = stores.as_slice() else {
        return Err("two projects".into());
    };
    let made = generated()?;
    first.build(&made, Profile::Debug, &cancel)?;
    second.build(&made, Profile::Debug, &cancel)?;
    let (succeeded, said) = first.test_modules(&made, Profile::Debug, "modules::", &cancel)?;
    assert!(succeeded && said.contains("of_the_first"), "{said}");
    assert!(!said.contains("of_the_second"), "{said}");
    Ok(())
}

const READER: &str = r#"#[cfg(test)]
mod tests {
    use crate::data::{ActionMotion, DamageKind, motions};

    #[test]
    fn rows_are_read_by_name() {
        let heavy = ActionMotion {
            damage: 25.0,
            hit_count: 3,
            kind: DamageKind::Fire,
            r#move: String::from("Hard"),
        };
        assert_eq!(motions::names(), ["Light", "Heavy"]);
        assert_eq!(motions::row("Heavy"), Some(&heavy));
        let light = motions::row("Light").map(|row| (row.damage, row.kind));
        assert_eq!(light, Some((10.0, DamageKind::Physical)));
        assert_eq!(motions::row("Gone"), None);
    }

    #[test]
    fn a_row_is_lent_and_named_by_its_variant() {
        use motions::Row;
        assert_eq!(Row::ALL, [Row::Light, Row::Heavy]);
        assert_eq!(Row::Heavy.name(), "Heavy");
        assert_eq!(Row::from_name("Light"), Some(Row::Light));
        assert_eq!(Row::from_name("Gone"), None);
        assert_eq!(Row::Heavy.get().hit_count, 3);
        // A row is built once: reading it again lends the same one.
        let (first, again) = (Row::Heavy.get(), motions::row("Heavy"));
        assert!(again.is_some_and(|again| std::ptr::eq(first, again)));
    }
}
"#;

const ESCAPED: &str = r#"#[cfg(test)]
mod tests {
    use crate::data::{DamageKind, motions};

    #[test]
    fn escaped_names_are_read() {
        let row = motions::row("Heavy").map(|row| (row.self_, row.kind));
        assert_eq!(row, Some((3, DamageKind::Self_)));
    }
}
"#;

const KIND: u32 = 80_000;

/// A table no graph reads, of a structure with an enumeration among its fields.
fn document(second_field: &str, second_case: &str, also: &[&str]) -> Made<Authoring> {
    let fixture = Fixture::new(0x7D)?;
    let mut data = fixture
        .authoring
        .snapshot()
        .map_err(|error| error.message())?;
    let case = |at, name: &str| Case {
        id: SymbolId::new(KIND + at),
        name: name.into(),
        discriminant: i64::from(at),
    };
    data.symbols.enumerations.push(Enumeration {
        id: SymbolId::new(KIND),
        name: "DamageKind".into(),
        next: 3,
        source: Source::Here,
        cases: vec![case(1, "Physical"), case(2, second_case)],
    });
    let kind = |at| Literal::Case {
        of: SymbolId::new(KIND),
        case: SymbolId::new(KIND + at),
    };
    let defaults = [
        ("damage", seconds(10.0)),
        (second_field, Literal::Integer(1)),
        ("kind", kind(1)),
        ("move", text("Soft")),
    ];
    let heavy: Said<'_> = vec![
        ("damage", seconds(25.0)),
        (second_field, Literal::Integer(3)),
        ("kind", kind(2)),
        ("move", text("Hard")),
    ];
    let mut rows = vec![("Light", Vec::new()), ("Heavy", heavy)];
    rows.extend(also.iter().map(|name| (*name, Vec::new())));
    tables::add(&mut data.symbols, 90_000, "ActionMotion", &defaults, &rows);
    // A document names each thing once, and a table is added under its structure's name.
    for held in &mut data.symbols.contents {
        held.name = "Motions".into();
    }
    data.next_symbol = 10_100_000;
    Ok(Authoring::restore(&data).map_err(|error| error.message())?)
}

fn typed(second_field: &str, second_case: &str) -> Made<Generated> {
    built(&document(second_field, second_case, &[])?)
}

fn built(authoring: &Authoring) -> Made<Generated> {
    let input = Input::project([authoring])?;
    Ok(compile(&input)?)
}

fn reading(name: &str, module: &str) -> Made<Store> {
    let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let (root, project) = (base.join("store"), base.join("project"));
    clear(&project)?;
    fs::create_dir_all(project.join("rust_modules"))?;
    fs::write(project.join("project.godot"), "config_version=5\n")?;
    fs::write(project.join("rust_modules").join("reader.rs"), module)?;
    Ok(Store::open(&root)?
        .with_engine(godot()?)
        .with_project(&project))
}

#[test]
fn a_handwritten_module_reads_a_table_by_its_names() -> Outcome {
    let store = reading("typed-data", READER)?;
    let cancel = AtomicBool::new(false);
    let made = typed("hitCount", "Fire")?;
    store.build(&made, Profile::Debug, &cancel)?;
    let (succeeded, said) = store.test_modules(&made, Profile::Debug, "modules::", &cancel)?;
    assert!(succeeded, "{said}");
    assert!(said.contains("2 passed; 0 failed"), "{said}");
    Ok(())
}

#[test]
fn two_rows_rust_would_write_alike_are_refused_and_named() -> Outcome {
    let store = reading("typed-data-alike", READER)?;
    let cancel = AtomicBool::new(false);
    let made = built(&document("hitCount", "Fire", &["light"])?)?;
    let Err(refused) = store.build(&made, Profile::Debug, &cancel) else {
        return Err("it was built".into());
    };
    let said = refused.to_string();
    let named = "row 'light' of table 'Motions': two rows would be called Light";
    assert!(said.contains(named), "{said}");
    Ok(())
}

const LINKED: &str = r#"#[cfg(test)]
mod tests {
    use crate::data::{cards, motions};

    #[test]
    fn a_linked_cell_is_a_row_of_its_table() {
        let strike = cards::Row::Strike.get();
        assert_eq!(strike.motion, Some(motions::Row::Heavy));
        assert_eq!(strike.chain, [motions::Row::Light, motions::Row::Heavy]);
        assert_eq!(cards::Row::Guard.get().motion, None);
        assert_eq!(strike.motion.map(|row| row.get().hit_count), Some(3));
    }
}
"#;

/// The motions, and the table `Card` whose fields `motion` and `chain` name them.
fn linked(motion: &str) -> Made<Authoring> {
    let authoring = document("hitCount", "Fire", &[])?;
    let mut data = authoring.snapshot().map_err(|error| error.message())?;
    let listed = |names: &[&str]| Literal::List {
        of: Element::Text,
        items: names.iter().map(|name| text(name)).collect(),
    };
    let defaults = [("motion", text("")), ("chain", listed(&[]))];
    let strike: Said<'_> = vec![
        ("motion", text(motion)),
        ("chain", listed(&["Light", "Heavy"])),
    ];
    let rows = [("Strike", strike), ("Guard", Vec::new())];
    tables::add(&mut data.symbols, 91_000, "Card", &defaults, &rows);
    // The table is added under its structure's name, which is taken.
    if let Some(table) = data.symbols.contents.last_mut() {
        table.name = "Cards".into();
    }
    let card = SymbolId::new(91_000);
    let mut structures = data.symbols.structures.iter_mut();
    let structure = structures.find(|held| held.id == card).ok_or("no card")?;
    structure.row_links = [9_100_001, 9_100_002]
        .map(|field| RowLink {
            field: SymbolId::new(field),
            of: SymbolId::new(90_000),
        })
        .into();
    Ok(Authoring::restore(&data).map_err(|error| error.message())?)
}

#[test]
fn a_linked_cell_is_read_as_a_row_of_its_table() -> Outcome {
    let store = reading("typed-data-linked", LINKED)?;
    let cancel = AtomicBool::new(false);
    let made = built(&linked("Heavy")?)?;
    store.build(&made, Profile::Debug, &cancel)?;
    let (succeeded, said) = store.test_modules(&made, Profile::Debug, "modules::", &cancel)?;
    assert!(succeeded, "{said}");
    assert!(said.contains("1 passed; 0 failed"), "{said}");
    Ok(())
}

#[test]
fn a_linked_cell_naming_no_row_is_refused() -> Outcome {
    let Err(refused) = built(&linked("Gone")?) else {
        return Err("it was compiled".into());
    };
    let said = refused.to_string();
    assert!(said.contains("does not have"), "{said}");
    Ok(())
}

#[test]
fn a_word_of_rust_is_written_with_an_underscore() -> Outcome {
    let store = reading("typed-data-escaped", ESCAPED)?;
    let cancel = AtomicBool::new(false);
    let made = typed("self", "Self")?;
    store.build(&made, Profile::Debug, &cancel)?;
    let (succeeded, said) = store.test_modules(&made, Profile::Debug, "modules::", &cancel)?;
    assert!(succeeded, "{said}");
    assert!(said.contains("1 passed; 0 failed"), "{said}");
    Ok(())
}

#[test]
fn two_names_rust_would_write_alike_are_refused_and_named() -> Outcome {
    let store = reading("typed-data-refused", READER)?;
    let cancel = AtomicBool::new(false);
    let Err(refused) = store.build(&typed("damage_", "Fire")?, Profile::Debug, &cancel) else {
        return Err("it was built".into());
    };
    let said = refused.to_string();
    assert!(
        said.contains("two fields") && said.contains("ActionMotion"),
        "{said}"
    );
    Ok(())
}
