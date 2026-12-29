//! Several conditions on one answer or branch: how many, how a document keeps them and how
//! they are added and taken away.

use super::support::{Fixture, Made, Outcome};
use visual::authoring::Refactor;
use visual::document::{DocumentData, Proposal, decode, differences, encode};
use visual::graph::SymbolId;
use visual::semantic::{
    Answer, Beat, Check, ContentError, Dialogue, Gate, Held, MAX_CHECKS, Offer, Part, Then,
};

fn tags(count: u32) -> Vec<Check> {
    (0..count)
        .map(|key| Check::Tag { key: key.into() })
        .collect()
}

fn offer(shown: Vec<Check>, usable: Vec<Check>) -> Dialogue {
    let answer = Offer {
        text: "Ask.".into(),
        disabled: None,
        shown,
        usable,
        then: Then::End,
    };
    Dialogue {
        beats: vec![Beat::Offer {
            options: vec![answer],
        }],
    }
}

fn branch(checks: Vec<Check>) -> Dialogue {
    Dialogue {
        beats: vec![Beat::Branch {
            checks,
            then: Then::End,
            otherwise: Then::End,
        }],
    }
}

fn kept(what: Dialogue) -> Made<(Fixture, SymbolId)> {
    let mut fixture = Fixture::new()?;
    let id = fixture.declare(&Refactor::CreateDialogue)?;
    let what = Box::new(Held::Dialogue(what));
    fixture.plan_commit(&Refactor::SetContent { id, what })?;
    Ok((fixture, id))
}

fn written(data: &DocumentData) -> Made<String> {
    let text = encode(data).map_err(|_| "the document did not encode")?;
    let again = decode(&text).map_err(|_| "the document did not decode")?;
    let second = encode(&again).map_err(|_| "it did not encode again")?;
    if again != *data || second != text {
        return Err("it changed on the way".into());
    }
    Ok(text)
}

#[test]
fn a_list_holds_from_one_to_eight_conditions() {
    let eight = 8;
    assert_eq!(MAX_CHECKS, 8);
    for count in [1, eight] {
        assert!(offer(tags(count), tags(count)).admit().is_ok(), "{count}");
        assert!(branch(tags(count)).admit().is_ok(), "{count}");
    }
    for count in [0, eight + 1] {
        for refused in [
            offer(tags(count), tags(1)),
            offer(tags(1), tags(count)),
            branch(tags(count)),
        ] {
            assert_eq!(refused.admit(), Err(ContentError::Conditions), "{count}");
            assert!(kept(refused).is_err());
        }
    }
    // An answer that asks nothing says so once; a branch has to ask something.
    assert!(
        offer(vec![Check::Always], vec![Check::Always])
            .admit()
            .is_ok()
    );
    let mut beside = tags(1);
    beside.push(Check::Always);
    assert!(branch(beside).admit().is_err());
}

#[test]
fn one_condition_is_written_as_before_and_an_old_document_is_not_rewritten() -> Outcome {
    let (fixture, id) = kept(offer(vec![Check::Always], tags(1)))?;
    let data = fixture.snapshot()?;
    let text = written(&data)?;
    assert!(
        text.contains("option \"Ask.\" plain always tag 0 0 end\n"),
        "{text}"
    );
    assert!(!text.contains("frameworks-document 21"), "{text}");
    // Opening it reads each condition as a list of one, and saving gives the same bytes.
    let old = decode(&text).map_err(|_| "the old document did not decode")?;
    let held = old.symbols.content(id).and_then(|held| held.dialogue());
    assert_eq!(held, Some(&offer(vec![Check::Always], tags(1))));
    assert_eq!(encode(&old).map_err(|_| "it did not encode")?, text);
    Ok(())
}

#[test]
fn several_conditions_need_the_newest_schema_and_have_one_written_form() -> Outcome {
    for count in [2, 8] {
        let (fixture, _) = kept(offer(tags(count), tags(count)))?;
        let text = written(&fixture.snapshot()?)?;
        assert!(text.starts_with("frameworks-document 21\n"), "{text}");
        let listed = [" all ", &count.to_string(), " tag 0 0 tag 1 0"].concat();
        assert!(text.contains(&listed), "{text}");
    }
    let (fixture, _) = kept(branch(tags(2)))?;
    let text = written(&fixture.snapshot()?)?;
    assert!(
        text.contains("branch all 2 tag 0 0 tag 1 0 end end\n"),
        "{text}"
    );
    // A build of the schema before does not take it, and no other count is written so.
    let older = text.replacen("frameworks-document 21", "frameworks-document 20", 1);
    assert!(decode(&older).is_err());
    for wrong in ["all 0", "all 1 tag 0 0", "all 9 tag 0 0 tag 1 0"] {
        let broken = text.replacen("all 2 tag 0 0 tag 1 0", wrong, 1);
        assert!(decode(&broken).is_err(), "{wrong}");
    }
    Ok(())
}

#[test]
fn a_comparison_and_a_merge_see_a_condition_that_was_added() -> Outcome {
    let (mut fixture, id) = kept(offer(tags(1), tags(1)))?;
    let before = fixture.snapshot()?;
    let what = Box::new(Held::Dialogue(offer(tags(1), tags(3))));
    fixture.plan_commit(&Refactor::SetContent { id, what })?;
    let after = fixture.snapshot()?;
    assert!(!differences(&before, &after).is_empty());
    let proposal = Proposal::new(&before, &before, &after);
    let proposal = proposal.map_err(visual::document::MergeError::message)?;
    let merged = proposal.resolve(&[]).map_err(|error| error.message())?;
    let held = merged.symbols.content(id).and_then(|held| held.dialogue());
    assert_eq!(held, Some(&offer(tags(1), tags(3))));
    Ok(())
}

#[test]
fn a_condition_is_added_changed_and_taken_away_by_its_place() -> Outcome {
    let mut held = offer(vec![Check::Always], vec![Check::Always]);
    let beat = held.beats.first_mut().ok_or("no beat")?;
    let gate = Gate::Usable(0);
    assert!(!beat.remove_condition(gate, 0));
    assert!(beat.add_condition(gate));
    beat.set(Part::Answer(0, Answer::Usable(1)), "item")?;
    beat.set(Part::Answer(0, Answer::UsableValue(1)), "3")?;
    assert!(
        beat.set(Part::Answer(0, Answer::Usable(2)), "item")
            .is_err()
    );
    let item = Check::Item {
        key: 0.into(),
        at_least: 3,
    };
    assert_eq!(beat.conditions(gate), [Check::Always, item.clone()]);
    let labels: Vec<&str> = beat.fields().iter().map(|field| field.label).collect();
    assert!(labels.contains(&"And usable if"), "{labels:?}");
    while beat.add_condition(gate) {}
    assert_eq!(beat.conditions(gate).len(), MAX_CHECKS);
    assert!(beat.remove_condition(gate, 0));
    assert_eq!(beat.conditions(gate).first(), Some(&item));
    assert_eq!(beat.conditions(Gate::Shown(0)), [Check::Always]);
    assert!(!beat.add_condition(Gate::Branch));

    let mut held = branch(tags(1));
    let beat = held.beats.first_mut().ok_or("no beat")?;
    assert!(beat.add_condition(Gate::Branch));
    assert!(held.admit().is_ok());
    Ok(())
}
