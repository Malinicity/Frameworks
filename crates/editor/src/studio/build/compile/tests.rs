//! What a build says of a file that keeps a column its lender removed.

use super::{Part, part, refreshed};
use std::error::Error;
use visual::authoring::{Authoring, PortDraft, Refactor};
use visual::document::DocumentId;
use visual::graph::{Literal, Session, SymbolId};

type Made<T> = Result<T, Box<dyn Error>>;

fn blank(id: u128) -> Made<Authoring> {
    let session = Session::new(64, 64).map_err(|error| error.message())?;
    let made = Authoring::new(DocumentId::new(id), [(Box::from("Main"), session)]);
    Ok(made.map_err(|error| error.message())?)
}

fn commit(held: &mut Authoring, refactor: &Refactor) -> Made<Option<SymbolId>> {
    let plan = held.plan(refactor).map_err(|error| error.message())?;
    let done = held.commit(plan).map_err(|error| error.message())?;
    Ok(done.symbol)
}

fn columns(held: &mut Authoring, id: SymbolId, names: &[&str]) -> Made<()> {
    let port = |name: &&str| PortDraft {
        id: None,
        name: String::from(*name),
        default: Literal::Integer(0),
    };
    let fields = names.iter().map(port).collect();
    commit(held, &Refactor::SetFields { id, fields })?;
    Ok(())
}

fn read(name: &str, held: &Authoring) -> Made<Part> {
    let data = held.snapshot().map_err(|error| error.message())?;
    Ok(part(None, String::from(name), &data)
        .ok()
        .ok_or("not read")?)
}

#[test]
fn a_build_tells_of_a_column_a_file_still_holds() -> Made<()> {
    let mut lender = blank(0xD)?;
    let row = commit(&mut lender, &Refactor::CreateStructure)?.ok_or("no structure")?;
    columns(&mut lender, row, &["wide", "tall"])?;
    let mut user = blank(0xA)?;
    let loans = lender.lend(&[row]).map_err(|error| error.message())?;
    commit(&mut user, &Refactor::Borrow(Box::new(loans)))?;

    let held = lender.symbols().structure(row).ok_or("no structure")?;
    let fields = held.fields.iter().take(1).map(|port| PortDraft {
        id: Some(port.id),
        name: String::from(&*port.name),
        default: port.default.clone(),
    });
    let fields = fields.collect();
    commit(&mut lender, &Refactor::SetFields { id: row, fields })?;

    let mut parts = Vec::from([read("loot.fwdoc", &lender)?, read("hall.fwdoc", &user)?]);
    let told: Vec<String> = refreshed(&mut parts)
        .into_iter()
        .map(|line| line.text)
        .collect();
    assert_eq!(told.len(), 1, "{told:?}");
    let said = told.concat();
    for part in ["hall.fwdoc", ".tall", "update_import"] {
        assert!(said.contains(part), "{said}");
    }
    // Once the file holds it as it is declared, nothing is told.
    let mut parts = Vec::from([
        read("loot.fwdoc", &lender)?,
        read("hall.fwdoc", &parts.pop().ok_or("no part")?.authoring)?,
    ]);
    assert!(refreshed(&mut parts).is_empty());
    Ok(())
}
