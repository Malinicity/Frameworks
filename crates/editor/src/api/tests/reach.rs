//! Renaming and deleting through the interface, with documents the request does not name.

use super::Outcome;
use builder::Json;
use std::fs;
use visual::authoring::Refactor;
use visual::graph::{
    AbilityNode, DataType, Edit, Endpoint, Kind, Literal, Pin, Position, Service, SymbolId,
};

pub(super) mod fixtures;
mod trade;

use fixtures::{Made, Project, blank, commit, declare, save, table, talk};

/// The request of `edit_document` over the revision the document is at.
fn edit(project: &Project, path: &str, edits: &str, rest: &str) -> Made<String> {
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

fn set_content(symbol: SymbolId, records: Vec<Json>) -> Made<String> {
    let records = Json::List(records).write().ok_or("not written")?;
    let number = symbol.number().to_string();
    let parts = [
        r#"{"op":"set_content","symbol":"#,
        &number,
        r#","records":"#,
        &records,
        "}",
    ];
    Ok(parts.concat())
}

fn follows(project: &Project, path: &str) -> Made<String> {
    let revision = project.revision(path)?;
    let parts = [
        r#","follows":[{"path":""#,
        path,
        r#"","revision":"#,
        &revision,
        "}]",
    ];
    Ok(parts.concat())
}

/// `tags.fwdoc` declares the tags and `talk.fwdoc`, which no request names, uses one.
fn tagged() -> Made<(Project, SymbolId)> {
    let project = Project::new()?;
    let mut tags = blank(0x7)?;
    let tags_table = table(&mut tags, "Tag", &["alert", "calm"])?;
    save(&project.scratch, "tags.fwdoc", &tags)?;
    let mut said = blank(0x8)?;
    talk(&mut said, "alert")?;
    save(&project.scratch, "talk.fwdoc", &said)?;
    Ok((project, tags_table))
}

const BOTH: [&str; 2] = ["tags.fwdoc", "talk.fwdoc"];

/// The records with the row `alert` called `warn`.
fn renamed(records: Vec<Json>) -> Made<Vec<Json>> {
    let held = records.iter().map(|line| {
        let line = line.text().ok_or("not text")?;
        Ok(Json::Text(line.replace("\"alert\"", "\"warn\"")))
    });
    let held: Made<Vec<Json>> = held.collect();
    let held = held?;
    assert_ne!(held, records);
    Ok(held)
}

#[test]
fn a_row_renamed_by_the_interface_reaches_a_closed_document_and_is_undone() -> Outcome {
    let (project, tags) = tagged()?;
    let records = renamed(project.records("tags.fwdoc", tags)?)?;
    let change = set_content(tags, records)?;
    let before = project.texts(&BOTH)?;

    let asked = edit(&project, "tags.fwdoc", &change, r#","dry_run":true"#)?;
    let dry = project.done("edit_document", &asked)?;
    let followed = dry.get("followed").ok_or("nothing follows")?.list();
    let path = followed.first().and_then(|held| held.get("document"));
    let path = path.and_then(|held| held.get("path")?.text());
    assert_eq!((followed.len(), path), (1, Some("talk.fwdoc")));
    assert_eq!(project.texts(&BOTH)?, before);

    // The documents that follow have to be stated, at the revision they are at.
    let asked = edit(&project, "tags.fwdoc", &change, "")?;
    let (code, message) = project.refused("edit_document", &asked)?;
    assert_eq!(code, "confirmation_required");
    assert!(message.contains("talk.fwdoc"), "{message}");
    let stated = follows(&project, "talk.fwdoc")?;
    let asked = edit(&project, "tags.fwdoc", &change, &stated)?;
    fs::write(
        project.scratch.file("talk.fwdoc"),
        [&before[1], "\n"].concat(),
    )?;
    let changed = project.texts(&BOTH)?;
    let (code, _) = project.refused("edit_document", &asked)?;
    assert_eq!(code, "stale_revision");
    assert_eq!(project.texts(&BOTH)?, changed);

    let stated = follows(&project, "talk.fwdoc")?;
    let asked = edit(&project, "tags.fwdoc", &change, &stated)?;
    let done = project.done("edit_document", &asked)?;
    for text in project.texts(&BOTH)? {
        assert!(text.contains("warn") && !text.contains("alert"), "{text}");
    }

    // One request takes both back, and its own takes them forth again.
    let undone = project.ran(done.get("undo").ok_or("no undo")?)?;
    for text in project.texts(&BOTH)? {
        assert!(text.contains("alert") && !text.contains("warn"), "{text}");
    }
    project.ran(undone.get("undo").ok_or("no redo")?)?;
    for text in project.texts(&BOTH)? {
        assert!(text.contains("warn") && !text.contains("alert"), "{text}");
    }
    Ok(())
}

#[test]
fn a_used_row_or_table_is_not_taken_away_unless_its_uses_go_with_it() -> Outcome {
    let (project, tags) = tagged()?;
    let mut records = project.records("tags.fwdoc", tags)?;
    records.retain(|line| !line.text().is_some_and(|line| line.contains("\"alert\"")));
    let change = set_content(tags, records)?;
    let before = project.texts(&BOTH)?;
    let remove = [
        r#"{"op":"remove_symbol","symbol":"#,
        &tags.number().to_string(),
        "}",
    ]
    .concat();
    for change in [&change, &remove] {
        for rest in ["", r#","confirm":true"#, r#","dry_run":true"#] {
            let asked = edit(&project, "tags.fwdoc", change, rest)?;
            let (code, message) = project.refused("edit_document", &asked)?;
            assert_eq!(code, "in_use", "{message}");
            assert!(message.contains("alert is used by talk.fwdoc"), "{message}");
        }
    }
    let params = [
        r#"{"path":"tags.fwdoc","confirm":true,"revision":"#,
        &project.revision("tags.fwdoc")?,
        "}",
    ]
    .concat();
    assert_eq!(project.refused("delete_document", &params)?.0, "in_use");
    assert_eq!(project.texts(&BOTH)?, before);

    // The same removal with the dialogue no longer naming the row, as one change.
    let described = project.done("list_symbols", r#"{"path":"talk.fwdoc"}"#)?;
    let mut symbols = described.get("items").ok_or("no symbols")?.list().iter();
    let dialogue = symbols.find_map(|held| held.get("symbol")?.whole());
    let dialogue = SymbolId::new(u32::try_from(dialogue.ok_or("no dialogue")?)?);
    let lines = project.records("talk.fwdoc", dialogue)?;
    let lines = lines.iter().map(|line| {
        let line = line.text().ok_or("not text")?;
        Ok(Json::Text(line.replace("\"alert\"", "\"calm\"")))
    });
    let other = set_content(dialogue, lines.collect::<Made<_>>()?)?;
    let one = |path: &str, change: &str| -> Made<String> {
        let revision = project.revision(path)?;
        let parts = [
            r#"{"path":""#,
            path,
            r#"","revision":"#,
            &revision,
            r#","edits":["#,
            change,
            "]}",
        ];
        Ok(parts.concat())
    };
    let asked = [
        r#"{"confirm":true,"upgrade":true,"documents":["#,
        &one("tags.fwdoc", &change)?,
        ",",
        &one("talk.fwdoc", &other)?,
        "]}",
    ]
    .concat();
    project.done("edit_documents", &asked)?;
    let texts = project.texts(&BOTH)?;
    assert!(
        texts.iter().all(|text| !text.contains("alert")),
        "{texts:?}"
    );
    Ok(())
}

/// An ability that applies the effect whose name it reads from a constant, which no
/// rename can rewrite.
fn ability(project: &Project) -> Made<()> {
    let mut held = blank(0x9)?;
    let class = declare(&mut held, &Refactor::CreateClass)?;
    let ability = true;
    commit(&mut held, &Refactor::SetAbility { class, ability })?;
    let plan = held.plan(&Refactor::CreateMethod(class));
    let plan = plan.map_err(|error| error.message())?;
    let made = held.commit(plan).map_err(|error| error.message())?;
    let graph = made.graph.ok_or("no graph")?;
    let id = declare(&mut held, &Refactor::CreateConstant(DataType::Text))?;
    let value = Literal::Text("Hurt".into());
    commit(&mut held, &Refactor::SetDefault { id, value })?;
    let apply = Kind::Service(Service::Ability(AbilityNode::Apply), None);
    let mut place = |kind, x| -> Made<_> {
        let placed = held.place(graph, kind, Position::new(x, 0));
        let placed = placed.map_err(|error| error.message())?;
        Ok(placed.ok_or("nothing placed")?)
    };
    let apply = place(apply, 0)?;
    let get = place(Kind::Get(id), 200)?;
    let session = held.session(graph).ok_or("no session")?;
    let revision = session.revision();
    let from = Endpoint {
        node: get,
        pin: Pin::Value,
    };
    let to = Endpoint {
        node: apply,
        pin: Pin::Slot(0),
    };
    let done = held.edit(graph).apply(revision, Edit::Connect(from, to));
    done.map_err(|error| error.message())?;
    save(&project.scratch, "ability.fwdoc", &held)
}

#[test]
fn a_rename_another_document_cannot_follow_changes_nothing() -> Outcome {
    let project = Project::new()?;
    let mut rules = blank(0x7)?;
    let effects = table(&mut rules, "Effect", &["Hurt"])?;
    save(&project.scratch, "rules.fwdoc", &rules)?;
    ability(&project)?;
    let before = project.texts(&["rules.fwdoc", "ability.fwdoc"])?;
    let records = project.records("rules.fwdoc", effects)?;
    let records = records.iter().map(|line| {
        let line = line.text().ok_or("not text")?;
        Ok(Json::Text(line.replace("\"Hurt\"", "\"Harm\"")))
    });
    let change = set_content(effects, records.collect::<Made<_>>()?)?;
    for rest in [r#","dry_run":true"#, ""] {
        let asked = edit(&project, "rules.fwdoc", &change, rest)?;
        let (code, message) = project.refused("edit_document", &asked)?;
        assert_eq!(code, "edit_refused", "{message}");
        assert!(message.starts_with("ability.fwdoc: "), "{message}");
    }
    assert_eq!(project.texts(&["rules.fwdoc", "ability.fwdoc"])?, before);
    Ok(())
}

#[test]
fn a_class_another_document_takes_is_renamed_there_and_is_not_deleted() -> Outcome {
    let project = Project::new()?;
    let mut hero = blank(0x1)?;
    let class = declare(&mut hero, &Refactor::CreateClass)?;
    let name = String::from("Hero");
    commit(&mut hero, &Refactor::Rename { id: class, name })?;
    save(&project.scratch, "hero.fwdoc", &hero)?;
    project.done("create_document", r#"{"path":"game.fwdoc"}"#)?;
    let number = class.number().to_string();
    let import = [
        r#"{"op":"import","path":"hero.fwdoc","symbol":"#,
        &number,
        "}",
    ]
    .concat();
    let asked = edit(&project, "game.fwdoc", &import, "")?;
    project.done("edit_document", &asked)?;

    let remove = [r#"{"op":"remove_symbol","symbol":"#, &number, "}"].concat();
    let asked = edit(&project, "hero.fwdoc", &remove, r#","confirm":true"#)?;
    let (code, message) = project.refused("edit_document", &asked)?;
    assert_eq!(code, "in_use", "{message}");
    assert!(message.contains("game.fwdoc"), "{message}");

    let rename = [
        r#"{"op":"rename","symbol":"#,
        &number,
        r#","name":"Fighter"}"#,
    ]
    .concat();
    let stated = follows(&project, "game.fwdoc")?;
    let asked = edit(&project, "hero.fwdoc", &rename, &stated)?;
    project.done("edit_document", &asked)?;
    let texts = project.texts(&["game.fwdoc"])?;
    assert!(
        texts.iter().all(|text| text.contains("Fighter")),
        "{texts:?}"
    );
    Ok(())
}
