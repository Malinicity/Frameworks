//! A column removed where a structure is declared is not kept where it was borrowed.

use super::*;
use crate::api::tests::reach::fixtures::Project;

/// The `edit_document` request over the revision the document is at.
fn asked(project: &Project, path: &str, edits: &str, rest: &str) -> Made<String> {
    let revision = project.revision(path)?;
    let parts = [
        r#"{"path":""#,
        path,
        r#"","revision":"#,
        &revision,
        r#","upgrade":true,"edits":["#,
        edits,
        "]",
        rest,
        "}",
    ];
    Ok(parts.concat())
}

/// `loot` declares a structure of two columns, with or without a table of it, and `hall`
/// borrows it. The second column is then removed through the interface.
fn removed(tabled: bool) -> Outcome {
    let project = Project::new()?;
    let mut loot = blank(0xD)?;
    let row = commit(&mut loot, &Refactor::CreateStructure)?.symbol;
    let row = row.ok_or("no structure")?;
    fields(&mut loot, row, &["wide", "tall"])?;
    let taken = if tabled {
        let table = commit(&mut loot, &Refactor::CreateTable(row))?.symbol;
        table.ok_or("no table")?
    } else {
        row
    };
    let held = loot.symbols().structure(row);
    let wide = held.and_then(|held| held.fields.first());
    let wide = wide.ok_or("no column")?.id.number().to_string();
    save(&project.scratch, "loot.fwdoc", &loot)?;
    save(&project.scratch, "hall.fwdoc", &blank(0xA)?)?;

    let number = taken.number().to_string();
    let import = [
        r#"{"op":"import","path":"loot.fwdoc","symbol":"#,
        &number,
        "}",
    ]
    .concat();
    let import = asked(&project, "hall.fwdoc", &import, "")?;
    project.done("edit_document", &import)?;
    let read = |name: &str| fs::read_to_string(project.scratch.file(name));
    assert!(read("hall.fwdoc")?.contains("\"tall\""));

    let number = row.number().to_string();
    let remove = [
        r#"{"op":"set_signature","symbol":"#,
        &number,
        r#","inputs":[{"symbol":"#,
        &wide,
        "}]}",
    ]
    .concat();
    let dry = asked(&project, "loot.fwdoc", &remove, r#","dry_run":true"#)?;
    let dry = project.done("edit_document", &dry)?;
    let followed = dry.get("followed").ok_or("nothing follows")?;
    assert_eq!(followed.list().len(), 1);

    let stated = [
        r#","follows":[{"path":"hall.fwdoc","revision":"#,
        &project.revision("hall.fwdoc")?,
        "}]",
    ]
    .concat();
    let remove = asked(&project, "loot.fwdoc", &remove, &stated)?;
    project.done("edit_document", &remove)?;
    for name in ["loot.fwdoc", "hall.fwdoc"] {
        let text = read(name)?;
        assert!(text.contains("\"wide\""), "{text}");
        assert!(!text.contains("\"tall\""), "{name}\n{text}");
    }
    Ok(())
}

#[test]
fn a_removed_column_of_a_table_leaves_the_documents_that_borrowed_it() -> Outcome {
    removed(true)
}

#[test]
fn a_removed_column_of_a_structure_alone_leaves_the_documents_that_borrowed_it() -> Outcome {
    removed(false)
}
