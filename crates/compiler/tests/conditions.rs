//! Several conditions on one answer or branch are written as one expression that stops at
//! the first that fails.

use visual::graph::SymbolId;
use visual::semantic::{Beat, Check, Content, Dialogue, Held, Offer, Symbols, Then};

fn items(count: u32) -> Vec<Check> {
    (0..count)
        .map(|key| Check::Item {
            key: key.into(),
            at_least: 1,
        })
        .collect()
}

fn written(beat: Beat) -> Option<String> {
    let say = Beat::Say {
        speaker: 1,
        text: "Hail.".into(),
        then: Then::End,
    };
    let mut symbols = Symbols::default();
    symbols.contents.push(Content {
        id: SymbolId::new(1),
        name: "Guard".into(),
        what: Held::Dialogue(Dialogue {
            beats: vec![beat, say],
        }),
    });
    compiler::content(&symbols).ok().flatten()
}

fn answer(shown: Vec<Check>, usable: Vec<Check>) -> Beat {
    Beat::Offer {
        options: vec![Offer {
            text: "Pass.".into(),
            disabled: None,
            shown,
            usable,
            then: Then::Beat(1),
        }],
    }
}

fn branch(checks: Vec<Check>) -> Beat {
    Beat::Branch {
        checks,
        then: Then::Beat(1),
        otherwise: Then::End,
    }
}

/// The conditions of `items`, joined, each asked once.
fn joined(count: u32) -> String {
    let asked: Vec<String> = (0..count)
        .map(|key| ["cx.view.item_count(", &key.to_string(), ") >= 1"].concat())
        .collect();
    asked.join(" && ")
}

#[test]
fn one_and_eight_conditions_are_written_and_none_or_nine_are_refused() -> Result<(), &'static str> {
    for count in [1, 8] {
        let text = written(answer(vec![Check::Always], items(count))).ok_or("no answer")?;
        let set = ["set.set(0, shown(true, ", &joined(count), "));"].concat();
        assert!(text.contains(&set), "{set}\n{text}");
        assert_eq!(text.matches("item_count(").count(), count as usize);
        let text = written(branch(items(count))).ok_or("no branch")?;
        let asked = ["state = if ", &joined(count), " { 2 } else { 4 };"].concat();
        assert!(text.contains(&asked), "{asked}\n{text}");
    }
    for count in [0, 9] {
        assert!(written(answer(items(count), items(1))).is_none(), "{count}");
        assert!(written(answer(items(1), items(count))).is_none(), "{count}");
        assert!(written(branch(items(count))).is_none(), "{count}");
    }
    Ok(())
}

#[test]
fn a_condition_that_is_written_twice_or_asks_nothing_is_not_repeated() -> Result<(), &'static str> {
    let mut twice = items(1);
    twice.extend([Check::Always, Check::Tag { key: 4.into() }]);
    twice.extend(items(1));
    let text = written(answer(twice, vec![Check::Always, Check::Always])).ok_or("no answer")?;
    let set = "set.set(0, shown(cx.view.item_count(0) >= 1 && cx.view.has_tag(4), true));";
    assert!(text.contains(set), "{text}");
    let open = written(answer(vec![Check::Always; 2], vec![Check::Always])).ok_or("no answer")?;
    assert!(!open.contains("set.set("), "{open}");
    Ok(())
}
