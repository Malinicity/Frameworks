//! Documents with nominal types are stored whole or refused whole.

use super::support::*;
use visual::authoring::Refactor;
use visual::document::{decode, encode};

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
