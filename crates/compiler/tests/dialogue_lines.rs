//! What is written for a random point, for a quest that is ready and for a line with a key.

use visual::graph::SymbolId;
use visual::semantic::{Beat, Check, Content, Dialogue, Held, Offer, Symbols, Then};

fn say(text: &str, then: Then) -> Beat {
    Beat::Say {
        speaker: 1,
        text: text.into(),
        then,
    }
}

fn symbols(beats: Vec<Beat>) -> Symbols {
    let mut symbols = Symbols::default();
    symbols.contents.push(Content {
        id: SymbolId::new(1),
        name: "Greeter".into(),
        what: Held::Dialogue(Dialogue { beats }),
    });
    symbols
}

fn written(beats: Vec<Beat>) -> Option<String> {
    compiler::content(&symbols(beats)).ok().flatten()
}

#[test]
fn a_random_point_asks_the_core_to_draw_a_way() -> Result<(), &'static str> {
    let ways = vec![(3, Then::Beat(1)), (1, Then::Beat(2))];
    let text = written(vec![
        Beat::Random { ways },
        say("Good day.", Then::End),
        say("Hail.", Then::End),
    ])
    .ok_or("nothing was written")?;
    for line in [
        "state = match cx.pick(StateId(0), &[3, 1]) {",
        "Ok(0) => 2,",
        "Ok(_) => 4,",
        "Err(error) => return Step::Failed(error),",
    ] {
        assert!(text.contains(line), "{line}\n{text}");
    }
    Ok(())
}

#[test]
fn a_quest_that_is_ready_is_asked_as_such() -> Result<(), &'static str> {
    let ready = Check::Quest {
        key: 2.into(),
        state: Check::READY,
    };
    let text = written(vec![
        Beat::Branch {
            checks: vec![ready],
            then: Then::Beat(1),
            otherwise: Then::End,
        },
        say("Well done.", Then::End),
    ])
    .ok_or("nothing was written")?;
    assert!(text.contains("cx.view.quest_ready(2)"), "{text}");
    assert!(!text.contains("quest_state"), "{text}");
    Ok(())
}

#[test]
fn a_key_goes_first_and_is_not_part_of_the_words() -> Result<(), &'static str> {
    let line = "Hello {0}{key smith.hello}, {key two words}";
    let text = written(vec![say(line, Then::End)]).ok_or("nothing was written")?;
    let key = text.find("Segment::Key(\"smith.hello\")").ok_or("no key")?;
    let words = text.find("Segment::Plain(\"Hello \")").ok_or("no words")?;
    assert!(key < words, "{text}");
    assert!(
        text.contains("Segment::Plain(\", {key two words}\")"),
        "{text}"
    );
    Ok(())
}

#[test]
fn a_key_belongs_to_one_line_or_answer() {
    let two = |first: &str, second: &str| {
        let beats = vec![say(first, Then::Beat(1)), say(second, Then::End)];
        compiler::content(&symbols(beats)).is_ok()
    };
    assert!(two("Hail.{key hail}", "Hail.{key bye}"));
    assert!(!two("Hail.{key hail}", "{key hail}Hail."));
    assert!(!two("Hail.{key hail}", "Good day.{key hail}"));
    let answer = |text: &str, disabled: Option<&str>| Offer {
        text: text.into(),
        disabled: disabled.map(Into::into),
        shown: vec![Check::Always],
        usable: vec![Check::Always],
        then: Then::End,
    };
    let offered = |options| {
        let beats = vec![
            say("Hail.{key hail}", Then::Beat(1)),
            Beat::Offer { options },
        ];
        compiler::content(&symbols(beats)).is_ok()
    };
    assert!(offered(vec![answer(
        "Buy.{key buy}",
        Some("Buy.{key buy}")
    )]));
    assert!(offered(vec![answer(
        "Buy.{key buy}",
        Some("No coin.{key poor}")
    )]));
    assert!(!offered(vec![answer(
        "Buy.{key buy}",
        Some("No coin.{key buy}")
    )]));
    assert!(!offered(vec![
        answer("Buy.{key buy}", None),
        answer("Buy.{key buy}", None)
    ]));
    assert!(!offered(vec![answer("Buy.{key hail}", None)]));
    assert!(!offered(vec![answer("Buy.", Some("No coin.{key hail}"))]));
}

#[test]
fn a_key_is_one_in_the_whole_project() {
    let mut held = symbols(vec![say("Hail.{key hail}", Then::End)]);
    held.contents.push(Content {
        id: SymbolId::new(2),
        name: "Other".into(),
        what: Held::Dialogue(Dialogue {
            beats: vec![say("Hail.{key hail}", Then::End)],
        }),
    });
    assert!(compiler::content(&held).is_err());
}

#[test]
fn a_key_mark_with_no_name_is_refused() {
    for line in ["Hail.{key}", "Hail.{key }", "{key   }Hail.", "{Hail {key }"] {
        let beats = vec![say(line, Then::End)];
        assert!(compiler::content(&symbols(beats)).is_err(), "{line}");
    }
    let beats = vec![say("The {keys} are {key two words}.", Then::End)];
    assert!(compiler::content(&symbols(beats)).is_ok());
}
