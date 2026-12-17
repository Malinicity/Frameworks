//! Documents with nominal types are stored whole or refused whole.

use super::support::*;
use visual::authoring::Refactor;
use visual::document::{decode, encode};
use visual::graph::{Edit, GraphError, Kind, NodeId, Pin};

fn stored() -> Result<String, Box<dyn std::error::Error>> {
    let mut fixture = Fixture::new()?;
    fixture.declare(&Refactor::CreateStructure)?;
    fixture.declare(&Refactor::CreateEnumeration)?;
    fixture.declare(&Refactor::CreateClass)?;
    fixture.declare(&Refactor::CreateSignal { owner: None })?;
    fixture.declare(&Refactor::CreateMacro)?;
    let data = fixture.authoring.snapshot().map_err(|e| e.message())?;
    encode(&data).map_err(|_| "the document did not encode".into())
}

#[test]
fn every_new_declaration_survives_encoding_unchanged() -> Outcome {
    let text = stored()?;
    let data = decode(&text).map_err(|_| "the document did not decode")?;
    assert_eq!(data.schema(), 4);
    assert_eq!(encode(&data).map_err(|_| "it did not encode again")?, text);
    Ok(())
}

#[test]
fn a_document_cut_after_any_line_is_refused() -> Outcome {
    let text = stored()?;
    let mut end = 0;
    for line in text.split_inclusive('\n') {
        let cut = text
            .get(..end)
            .ok_or("a line boundary was not a boundary")?;
        assert!(
            decode(cut).is_err(),
            "accepted {end} bytes of {}",
            text.len()
        );
        end += line.len();
    }
    Ok(())
}

#[test]
fn an_unknown_record_is_refused_rather_than_skipped() -> Outcome {
    let text = stored()?;
    for keyword in ["struct", "enum", "class", "signal", "macro"] {
        let mut marker = String::from("\n");
        marker.push_str(keyword);
        marker.push(' ');
        let Some(at) = text.find(&marker) else {
            return Err(keyword.into());
        };
        let mut changed = text.clone();
        changed.insert_str(at + 1, "future-");
        assert!(decode(&changed).is_err(), "{keyword} was skipped");
    }
    Ok(())
}

/// Two events that lead to the same node, next to a structure, so the content
/// without the second connection is schema 4.
fn joined() -> Made<(Fixture, NodeId, NodeId)> {
    let mut fixture = Fixture::new()?;
    fixture.declare(&Refactor::CreateStructure)?;
    let first = fixture.place(Kind::Damage)?;
    let second = fixture.place(Kind::Damage)?;
    let join = fixture.place(Kind::Death)?;
    fixture.connect((first, Pin::Next), (join, Pin::Enter))?;
    assert_eq!(fixture.snapshot()?.schema(), 4);
    fixture.connect((second, Pin::Next), (join, Pin::Enter))?;
    Ok((fixture, second, join))
}

#[test]
fn joined_paths_are_written_in_the_schema_that_introduced_them() -> Outcome {
    let (fixture, _, _) = joined()?;
    let data = fixture.snapshot()?;
    let text = encode(&data).map_err(|_| "the document did not encode")?;
    assert_eq!(text.lines().next(), Some("frameworks-document 5"));
    assert_eq!(decode(&text).map_err(|_| "it did not decode")?, data);
    Ok(())
}

#[test]
fn a_document_that_no_longer_joins_paths_returns_to_its_older_schema() -> Outcome {
    let (mut fixture, second, join) = joined()?;
    let from = fixture.endpoint(second, Pin::Next);
    let to = fixture.endpoint(join, Pin::Enter);
    let unlinked = fixture.edit(Edit::Unlink(from, to));
    unlinked.map_err(GraphError::message)?;
    assert_eq!(fixture.snapshot()?.schema(), 4);
    Ok(())
}

#[test]
fn joined_paths_written_before_the_schema_existed_still_open() -> Outcome {
    let (fixture, _, _) = joined()?;
    let data = fixture.snapshot()?;
    let text = encode(&data).map_err(|_| "the document did not encode")?;
    let earlier = text.replacen("frameworks-document 5", "frameworks-document 4", 1);
    assert_eq!(decode(&earlier).map_err(|_| "it did not decode")?, data);
    Ok(())
}
