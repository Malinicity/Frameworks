//! The words of the game in other languages. The rows of the table of the structure
//! `Translation` (the text the game asks `tr()` with in `Key`, and one text field for each
//! language, named by its locale code) are compiled into the library, which hands the
//! engine one translation for each language when it loads.

use crate::emit::{Generated, SourceFile, quoted};
use crate::gather::Gathered;
use crate::link;
use crate::origin::Origin;
use crate::refusal::{Reason, Refusal};
use crate::rows::table;
use std::collections::{BTreeMap, BTreeSet};
use visual::graph::Literal;
use visual::semantic::{Content, Dialogue, Held, Symbols};

const STRUCTURE: &str = "Translation";
const KEY: &str = "Key";
/// The language the lines of the dialogues are written in.
const WRITTEN: &str = "en";
const FILE: &str = "src/translations.rs";

const SEVERAL: &str = "A document holds one table of the structure Translation.";
const NO_KEY: &str = "The structure Translation has no field Key.";
const FIELD: &str = "A field of the structure Translation is neither Key nor a locale code, such as es, fr or pt_BR.";
const NOT_TEXT: &str = "Every field of the structure Translation holds text.";
const EMPTY: &str = "A row of the Translation table has an empty Key.";
const TWICE: &str = "A row of the Translation table repeats the Key of an earlier row.";

/// The messages of each language: each key with its words.
pub(crate) type Languages = BTreeMap<String, BTreeMap<String, String>>;

/// Whether `name` is a locale code as the engine writes one: a language, then a script or a
/// country or both.
fn is_locale(name: &str) -> bool {
    let mut parts = name.split('_');
    let all = |held: &str, is: fn(&u8) -> bool| held.bytes().all(|byte| is(&byte));
    let language = parts
        .next()
        .is_some_and(|held| (2..=3).contains(&held.len()) && all(held, u8::is_ascii_lowercase));
    let mut next = parts.next();
    if next.is_some_and(|held| {
        let mut letters = held.chars();
        held.len() == 4
            && letters
                .next()
                .is_some_and(|first| first.is_ascii_uppercase())
            && letters.all(|letter| letter.is_ascii_lowercase())
    }) {
        next = parts.next();
    }
    let country = next.is_none_or(|held| {
        held.len() == 2 && all(held, u8::is_ascii_uppercase)
            || held.len() == 3 && all(held, u8::is_ascii_digit)
    });
    language && country && parts.next().is_none()
}

/// The words of the lines that name themselves, and the rows of the table, which win.
pub(crate) fn languages(held: &Gathered<'_>) -> Result<Languages, Refusal> {
    let symbols: &Symbols = &held.symbols;
    let mut found = Languages::new();
    let dialogues = symbols.contents.iter().filter_map(Content::dialogue);
    for (key, words) in dialogues.flat_map(Dialogue::lines) {
        if key != words {
            let written = found.entry(String::from(WRITTEN)).or_default();
            written.insert(key, words);
        }
    }
    let at_first = |why| {
        Refusal::at(
            Reason::GameContent(why),
            Origin::glue(held.first, "translations"),
        )
    };
    let Some((structure, rows)) = table(symbols, STRUCTURE, SEVERAL).map_err(at_first)? else {
        return Ok(found);
    };
    let own = symbols
        .contents
        .iter()
        .find(|content| matches!(&content.what, Held::Table(table) if std::ptr::eq(table, rows)));
    let Some(own) = own else {
        return Err(Refusal::internal("a translation table that is gone"));
    };
    let (document, symbol) = held.place(own.id);
    let at = |why, field, place: u32| {
        let reason = Reason::TableContent {
            why,
            field,
            at: place,
        };
        Refusal::at(reason, Origin::declaration(document, symbol))
    };
    let Some(key) = structure.fields.iter().find(|port| *port.name == *KEY) else {
        return Err(Refusal::at(
            Reason::GameContent(NO_KEY),
            Origin::declaration(document, symbol),
        ));
    };
    for (place, field) in (1u32..).zip(&structure.fields) {
        if field.id != key.id && !is_locale(&field.name) {
            return Err(at(FIELD, true, place));
        }
    }
    let mut keys = BTreeSet::new();
    for (place, row) in (1u32..).zip(&rows.rows) {
        let Literal::Text(asked) = row.cell(key) else {
            return Err(at(NOT_TEXT, false, place));
        };
        if asked.is_empty() {
            return Err(at(EMPTY, false, place));
        }
        if !keys.insert(&**asked) {
            return Err(at(TWICE, false, place));
        }
        for field in structure.fields.iter().filter(|field| field.id != key.id) {
            let Literal::Text(words) = row.cell(field) else {
                return Err(at(NOT_TEXT, false, place));
            };
            if !words.is_empty() {
                let language = found.entry(String::from(&*field.name)).or_default();
                language.insert(String::from(&**asked), String::from(&**words));
            }
        }
    }
    Ok(found)
}

const HEAD: &str = "//! The words of the game in each language, handed to the engine when it loads.

use godot::classes::{Translation, TranslationServer};
use godot::obj::NewGd;
use godot::prelude::*;
use std::cell::RefCell;

/// Each locale with its messages: what is asked, and the words.
const LANGUAGES: &[(&str, &[(&str, &str)])] = &[
";

const TAIL: &str = "];

thread_local! {
    static HELD: RefCell<Vec<Gd<Translation>>> = const { RefCell::new(Vec::new()) };
}

pub fn install() {
    let mut server = TranslationServer::singleton();
    for (locale, messages) in LANGUAGES {
        let mut translation = Translation::new_gd();
        translation.set_locale(*locale);
        for (key, words) in *messages {
            translation.add_message(*key, *words);
        }
        server.add_translation(&translation);
        HELD.with_borrow_mut(|held| held.push(translation));
    }
}

pub fn forget() {
    let mut server = TranslationServer::singleton();
    for translation in HELD.with_borrow_mut(std::mem::take) {
        server.remove_translation(&translation);
    }
}
";

/// Adds the translations of `languages` to a compiled game, which hands them over when the
/// engine loads it.
pub(crate) fn apply(generated: &mut Generated, languages: &Languages) {
    if languages.is_empty() {
        return;
    }
    let mut text = String::from(HEAD);
    for (locale, messages) in languages {
        text.extend(["    (", &quoted(locale), ", &[\n"]);
        for (key, words) in messages {
            text.extend(["        (", &quoted(key), ", ", &quoted(words), "),\n"]);
        }
        text.push_str("    ]),\n");
    }
    text.push_str(TAIL);
    generated.files.push(SourceFile {
        path: String::from(FILE),
        text,
    });
    link::on_load(
        generated,
        ("mod translations", "crate::translations::install();"),
        "crate::translations::forget();",
    );
}
