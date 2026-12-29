//! The rows of the `Translation` table become the translations of the library.

#[path = "cases/support.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod support;
#[path = "tables/mod.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod tables;

use compiler::{Generated, Input, Refusals, compile};
use support::{Fixture, Made, Outcome};
use tables::{Said, text};
use visual::authoring::Authoring;
use visual::graph::SymbolId;
use visual::semantic::{Beat, Content, Dialogue, Held, Symbols, Then};

/// The columns and rows of a table, and what is said of it.
type Case = (
    &'static [&'static str],
    Vec<(&'static str, Said<'static>)>,
    &'static str,
);

fn document(document: u128, edit: impl FnOnce(&mut Symbols)) -> Made<Authoring> {
    let fixture = Fixture::new(document)?;
    let mut data = fixture
        .authoring
        .snapshot()
        .map_err(|error| error.message())?;
    edit(&mut data.symbols);
    // A document names each thing once, and a table is added under its structure's name.
    for held in &mut data.symbols.contents {
        if &*held.name == "Translation" {
            held.name = "Words".into();
        }
    }
    data.next_symbol = 10_100_000;
    Ok(Authoring::restore(&data).map_err(|error| error.message())?)
}

fn translations(columns: &[&str], rows: &[(&str, Said)]) -> Made<Authoring> {
    let columns: Vec<_> = columns.iter().map(|name| (*name, text(""))).collect();
    document(0x7A, |symbols| {
        tables::add(symbols, 90_000, "Translation", &columns, rows);
    })
}

fn lines() -> Made<Authoring> {
    let say = |words: &str| Beat::Say {
        speaker: 0,
        text: words.into(),
        then: Then::End,
    };
    let beats = vec![
        say("Well met.{key guard.hello}"),
        say("Good night.{key guard.night}"),
        say("Plain words."),
    ];
    document(0x7B, |symbols| {
        symbols.contents.push(Content {
            id: SymbolId::new(96_100),
            name: "guard".into(),
            what: Held::Dialogue(Dialogue { beats }),
        });
    })
}

fn built(documents: &[&Authoring]) -> Made<Result<Generated, Refusals>> {
    let input = Input::project(documents.iter().copied())?;
    Ok(compile(&input))
}

fn file<'a>(generated: &'a Generated, path: &str) -> Option<&'a str> {
    let found = generated.files.iter().find(|file| file.path == path);
    found.map(|file| file.text.as_str())
}

#[test]
fn the_rows_and_the_keyed_lines_become_the_languages_of_the_library() -> Outcome {
    let rows = [
        (
            "hello",
            vec![
                ("Key", text("guard.hello")),
                ("es", text("Bien hallado.")),
                ("en", text("Well met indeed.")),
            ],
        ),
        (
            "play",
            vec![("Key", text("Play")), ("pt_BR", text("Jogar"))],
        ),
    ];
    let table = translations(&["Key", "es", "en", "pt_BR"], &rows)?;
    let talk = lines()?;
    let generated = built(&[&table, &talk])??;
    let held = file(&generated, "src/translations.rs").ok_or("no translations")?;
    let wanted = "    (\"en\", &[
        (\"guard.hello\", \"Well met indeed.\"),
        (\"guard.night\", \"Good night.\"),
    ]),
    (\"es\", &[
        (\"guard.hello\", \"Bien hallado.\"),
    ]),
    (\"pt_BR\", &[
        (\"Play\", \"Jogar\"),
    ]),
];";
    assert!(held.contains(wanted), "{held}");
    let library = file(&generated, "src/lib.rs").ok_or("no library")?;
    for part in [
        "mod translations;",
        "fn on_stage_init",
        "crate::translations::install();",
        "crate::translations::forget();",
    ] {
        assert!(library.contains(part), "{part}\n{library}");
    }
    Ok(())
}

#[test]
fn a_game_with_nothing_to_translate_has_no_translations() -> Outcome {
    let generated = built(&[&document(0x7C, |_| {})?])??;
    assert_eq!(file(&generated, "src/translations.rs"), None);
    Ok(())
}

#[test]
fn a_table_that_cannot_translate_is_refused_where_it_is_wrong() -> Outcome {
    let asks = |key: &str| vec![("Key", text(key))];
    let cases: [Case; 4] = [
        (
            &["Key", "es"],
            vec![("one", asks("Play")), ("two", asks("Play"))],
            "repeats the Key of an earlier row.) at row 2",
        ),
        (
            &["Key", "es"],
            vec![("one", Vec::new())],
            "has an empty Key.) at row 1",
        ),
        (
            &["Key", "es", "note"],
            Vec::new(),
            "neither Key nor a locale code, such as es, fr or pt_BR.) at field 3",
        ),
        (&["es"], Vec::new(), "has no field Key."),
    ];
    for (columns, rows, why) in cases {
        let table = translations(columns, &rows)?;
        let Err(refused) = built(&[&table])? else {
            return Err(["accepted: ", why].concat().into());
        };
        assert!(refused.to_string().contains(why), "{refused}");
        let origin = refused.all().first().and_then(|held| held.origin.as_ref());
        assert_eq!(origin.map(compiler::Origin::document), Some(0x7A));
    }
    Ok(())
}
