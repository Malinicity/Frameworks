//! Numbers bound to table cells, and several conditions of one state.

use super::support::{Fixture, Outcome};
use visual::authoring::Refactor;
use visual::document::{decode, encode};
use visual::semantic::{ContentError, Held, Query, QueryField, StateTree, TestPart};

const EMPTY_TREE: &str = "state \"Root\" root\n";

#[test]
fn a_number_bound_to_a_table_cell_is_kept_as_the_cell() -> Outcome {
    let mut fixture = Fixture::new()?;
    let id = fixture.declare(&Refactor::CreateQuery)?;
    let mut query = Query::default();
    for (field, text) in [
        (QueryField::Generator, "annulus"),
        (QueryField::Number(0), "@Ranges.Melee.inner"),
        (QueryField::Test(0, TestPart::High), "@Ranges.Melee.far"),
    ] {
        query.set(field, text).map_err(ContentError::message)?;
    }
    let what = Box::new(Held::Query(query));
    fixture.plan_commit(&Refactor::SetContent { id, what })?;
    let data = fixture.snapshot()?;
    let text = encode(&data).map_err(|_| "the document did not encode")?;
    assert_eq!(decode(&text).map_err(|_| "no decode")?, data);
    assert!(text.starts_with("frameworks-document 23\n"), "{text}");
    assert!(
        text.contains("points annulus @Ranges.Melee.inner 6 3 8"),
        "{text}"
    );
    assert!(text.contains(" @Ranges.Melee.far "), "{text}");
    let older = text.replacen("frameworks-document 23", "frameworks-document 22", 1);
    assert!(decode(&older).is_err());
    Ok(())
}

#[test]
fn a_wait_says_how_far_it_varies() -> Outcome {
    let mut fixture = Fixture::new()?;
    let id = fixture.declare(&Refactor::CreateStateTree)?;
    let what = Box::new(Held::StateTree(StateTree::new()));
    fixture.plan_commit(&Refactor::SetContent { id, what })?;
    let text = encode(&fixture.snapshot()?).map_err(|_| "the document did not encode")?;
    let said = "state \"Root\" root\nwait @Ranges.Melee.pause 0.5\nwait 1 0\n";
    let varying: String = text
        .replacen(EMPTY_TREE, said, 1)
        .lines()
        .filter(|line| !line.starts_with("ids "))
        .enumerate()
        .map(|(at, line)| match at {
            0 => "frameworks-document 27\n".into(),
            _ => [line, "\n"].concat(),
        })
        .collect();
    let again = decode(&varying).map_err(|_| ["not read:\n", &varying].concat())?;
    let back = encode(&again).map_err(|_| "the tree did not encode")?;
    assert_eq!(back, varying);
    let older = varying.replacen("frameworks-document 27", "frameworks-document 26", 1);
    assert!(
        decode(&older).is_err(),
        "a wait that varies under an older header"
    );
    Ok(())
}

#[test]
fn a_state_keeps_several_conditions_and_cells_for_its_waits() -> Outcome {
    let mut fixture = Fixture::new()?;
    let id = fixture.declare(&Refactor::CreateStateTree)?;
    let what = Box::new(Held::StateTree(StateTree::new()));
    fixture.plan_commit(&Refactor::SetContent { id, what })?;
    let data = fixture.snapshot()?;
    let text = encode(&data).map_err(|_| "the document did not encode")?;
    assert!(text.contains(EMPTY_TREE), "{text}");
    let said = concat!(
        "variable \"Seen\" whole 0\n",
        "state \"Root\" root\n",
        "needs 0 1\n",
        "needs 0 lt @Ranges.Melee.far\n",
        "needs or 0 ne 2\n",
        "wait @Ranges.Melee.pause\n",
        "rule after @Ranges.Melee.pause to=0 normal reselect\n",
    );
    // Without the line of identities the parts are numbered by their places.
    let several: String = text
        .replacen(EMPTY_TREE, said, 1)
        .lines()
        .filter(|line| !line.starts_with("ids "))
        .enumerate()
        .map(|(at, line)| match at {
            0 => "frameworks-document 23\n".into(),
            _ => [line, "\n"].concat(),
        })
        .collect();
    let again = decode(&several).map_err(|_| ["not read:\n", &several].concat())?;
    let back = encode(&again).map_err(|_| "the tree did not encode")?;
    assert_eq!(back, several);
    let older = several.replacen("frameworks-document 23", "frameworks-document 22", 1);
    assert!(decode(&older).is_err());
    Ok(())
}
