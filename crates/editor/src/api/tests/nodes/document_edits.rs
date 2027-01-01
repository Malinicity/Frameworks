//! Edits that change one part of a declaration and keep the rest: the fields of
//! a structure, the rows of a table and the controls of a widget.

use super::{Desk, desk};
use crate::api::tests::Outcome;
use builder::Json;
use std::error::Error;

type Made<T> = Result<T, Box<dyn Error>>;

impl Desk {
    /// The records of a declaration, as `describe_symbol` answers them.
    fn records(&self, symbol: &str) -> Made<String> {
        let params = [r#"{"path":"a.fwdoc","symbol":"#, symbol, "}"].concat();
        let result = self.done("describe_symbol", &params)?;
        let definition = result.get("definition").ok_or("no definition")?;
        let lines = definition.get("records").ok_or("no records")?.list();
        let lines = lines.iter().filter_map(Json::text);
        Ok(lines.collect::<Vec<_>>().join("\n"))
    }

    /// The answer to the edits with more said of the request.
    fn said(&self, more: &str, edits: &str) -> Made<Json> {
        self.asked("edit_document", &self.batch(more, edits)?)
    }
}

/// The symbol the edit named `label` made.
fn created(result: &Json, label: &str) -> Made<String> {
    let made = result.get("created").ok_or("nothing made")?.list();
    let mut made = made.iter();
    let found = made.find(|held| held.get("as").and_then(Json::text) == Some(label));
    let symbol = found.and_then(|held| held.get("symbol"));
    Ok(symbol.and_then(Json::write).ok_or("no symbol")?)
}

fn why(answer: &Json) -> Made<&str> {
    let refusal = answer.get("refusal").ok_or("it was taken")?;
    let message = refusal.get("message").and_then(Json::text);
    Ok(message.ok_or("no message")?)
}

/// The structure `Role` of the fields `Speed` and `Title`, and its table
/// `Roles` of the row `hero`. Their identities are answered with the desk.
fn roles() -> Made<(Desk, String, String)> {
    let desk = desk()?;
    let made = desk.edited(
        r#"{"op":"add_symbol","sort":"structure","name":"Role","as":"role"},
        {"op":"set_signature","symbol":"@role","inputs":[
            {"name":"Speed","type":"i64"},{"name":"Title","type":"string"}]},
        {"op":"add_symbol","sort":"table","name":"Roles","owner":"@role","as":"roles"}"#,
    )?;
    let (role, roles) = (created(&made, "role")?, created(&made, "roles")?);
    let first: u32 = role.parse()?;
    let (speed, title) = ((first + 1).to_string(), (first + 2).to_string());
    let header = ["table ", &roles, r#" "Roles" of="#, &role].concat();
    let row = [
        r#"row "hero" struct="#,
        &role,
        " { ",
        &speed,
        " i64 5 ",
        &title,
        r#" string "Ace" }"#,
    ]
    .concat();
    let lines = [header, row, String::from("end table")];
    let lines = Json::List(lines.into_iter().map(Json::Text).collect());
    let lines = lines.write().ok_or("not written")?;
    let edit = [r#"{"op":"set_content","symbol":"#, &roles, r#","records":"#].concat();
    desk.edited(&[&edit, &lines, "}"].concat())?;
    Ok((desk, role, roles))
}

fn signature(role: &str, inputs: &str) -> String {
    [
        r#"{"op":"set_signature","symbol":"#,
        role,
        r#","inputs":["#,
        inputs,
        "]}",
    ]
    .concat()
}

/// The receipt of the edits, and the request its `undo` states.
fn written(desk: &Desk, edits: &str) -> Made<(String, Json)> {
    let result = desk.edited(edits)?;
    let undo = result.get("undo").and_then(|held| held.get("params"));
    let undo = undo.ok_or("no undo")?.clone();
    Ok((result.write().ok_or("not written")?, undo))
}

/// Ask what `undo` states, as it stands.
fn taken_back(desk: &Desk, undo: &Json) -> Outcome {
    let params = undo.write().ok_or("not written")?;
    desk.done("edit_document", &params)?;
    Ok(())
}

/// One edit of the table or widget `symbol`.
fn edit(op: &str, symbol: &str, more: &str) -> String {
    [r#"{"op":""#, op, r#"","symbol":"#, symbol, ",", more, "}"].concat()
}

#[test]
fn one_row_is_added_changed_renamed_and_removed_and_each_is_taken_back() -> Outcome {
    let (desk, _, roles) = roles()?;
    let start = desk.records(&roles)?;
    let changes = [
        edit(
            "add_row",
            &roles,
            r#""row":"villain","values":{"Title":"string \"Mox\""},"before":"hero""#,
        ),
        edit(
            "set_cell",
            &roles,
            r#""row":"hero","column":"Speed","value":"i64 9""#,
        ),
        edit(
            "set_row",
            &roles,
            r#""row":"hero","name":"lead","values":{"Title":null}"#,
        ),
        edit("remove_row", &roles, r#""row":"hero""#),
    ];
    let shows = [r#"row "villain""#, "i64 9", r#"row "lead""#, r#"table "#];
    for (change, shows) in changes.iter().zip(shows) {
        let (receipt, undo) = written(&desk, change)?;
        let now = desk.records(&roles)?;
        assert!(now != start && now.contains(shows), "{now}");
        // Neither the receipt nor its undo repeats the document.
        assert!(!receipt.contains("end table"), "{receipt}");
        taken_back(&desk, &undo)?;
        assert_eq!(desk.records(&roles)?, start);
    }
    let unfit = edit(
        "set_cell",
        &roles,
        r#""row":"hero","column":"Speed","value":"9""#,
    );
    let why = desk.refused_with(&unfit)?;
    assert!(why.contains("`i64 0`"), "{why}");
    let unknown = edit("remove_row", &roles, r#""row":"nobody""#);
    assert!(desk.refused_with(&unknown)?.contains("`nobody`"));
    Ok(())
}

#[test]
fn a_cell_that_was_cleared_before_another_is_set_again() -> Outcome {
    let (desk, _, roles) = roles()?;
    let start = desk.records(&roles)?;
    let speed = |value: &str| {
        let more = [r#""row":"hero","column":"Speed","value":"#, value].concat();
        edit("set_cell", &roles, &more)
    };
    // `Speed` is the field before `Title`, which the row goes on holding.
    desk.edited(&speed("null"))?;
    let (_, undo) = written(&desk, &speed(r#""i64 5""#))?;
    assert_eq!(desk.records(&roles)?, start);
    // Its undo clears the cell, which `set_row` sets again.
    taken_back(&desk, &undo)?;
    let more = r#""row":"hero","values":{"Speed":"i64 5"}"#;
    desk.edited(&edit("set_row", &roles, more))?;
    assert_eq!(desk.records(&roles)?, start);
    // A new row whose values are stated against the order of the fields.
    let more = r#""row":"villain","values":{"Title":"string \"Mox\"","Speed":"i64 2"}"#;
    desk.edited(&edit("add_row", &roles, more))?;
    let rows = desk.records(&roles)?;
    assert!(
        rows.contains("i64 2") && rows.contains(r#"string "Mox""#),
        "{rows}"
    );
    Ok(())
}

#[test]
fn one_control_is_added_changed_moved_and_removed_by_its_path_and_taken_back() -> Outcome {
    let desk = desk()?;
    let made = desk.said(
        r#","upgrade":true"#,
        r#"{"op":"add_symbol","sort":"widget","name":"Hud","as":"hud"}"#,
    )?;
    let written_as = made.write().ok_or("not written")?;
    let made = made.get("receipt").and_then(|held| held.get("result"));
    let hud = created(made.ok_or(written_as)?, "hud")?;
    for more in [
        r#""class":"VBoxContainer","name":"Panel""#,
        r#""parent":"Panel","class":"Label","name":"Foot""#,
    ] {
        desk.edited(&edit("add_widget", &hud, more))?;
    }
    let start = desk.records(&hud)?;
    let changes = [
        (
            edit(
                "add_widget",
                &hud,
                r#""parent":"Panel","class":"Label","name":"Title","before":"Foot",
                "records":["text \"Hi\""]"#,
            ),
            r#"text "Hi""#,
        ),
        (
            edit(
                "set_widget",
                &hud,
                r#""control":"Panel/Foot","records":["text \"Bye\"","hidden"],"name":"End""#,
            ),
            r#"Label "End""#,
        ),
        (
            edit("set_widget", &hud, r#""control":"Panel/Foot","parent":".""#),
            "under=1 Label",
        ),
        (
            edit("remove_widget", &hud, r#""control":"Panel/Foot""#),
            r#"VBoxContainer "Panel""#,
        ),
    ];
    for (change, shows) in &changes {
        let (receipt, undo) = written(&desk, change)?;
        let now = desk.records(&hud)?;
        assert!(now != start && now.contains(shows), "{now}");
        // A control that was removed takes its identity back only with the document.
        let whole = change.contains("remove_widget");
        assert_eq!(receipt.contains("end widget"), whole, "{receipt}");
        taken_back(&desk, &undo)?;
        // An identity once given is not given again.
        let same = |held: &str| {
            let lines = held.lines().filter(|line| !line.starts_with("ids "));
            lines.collect::<Vec<_>>().join("\n")
        };
        assert_eq!(same(&desk.records(&hud)?), same(&start), "{change}");
    }
    let lost = edit("remove_widget", &hud, r#""control":"Panel/Nobody""#);
    assert!(desk.refused_with(&lost)?.contains("`Panel/Foot`"));
    let unread = r#""control":"Panel","records":["node 9 root Label \"x\""]"#;
    let why = desk.refused_with(&edit("set_widget", &hud, unread))?;
    assert!(why.contains("records[0]"), "{why}");
    let unbound = r#""control":"Panel/Foot","records":["on pressed 999"]"#;
    desk.refused_with(&edit("set_widget", &hud, unbound))?;
    assert!(desk.records(&hud)?.contains(r#"Label "Foot""#));
    Ok(())
}

#[test]
fn a_field_names_the_rows_of_a_table_and_its_records_keep_it() -> Outcome {
    let (desk, role, _) = roles()?;
    let made = desk.edited(
        r#"{"op":"add_symbol","sort":"structure","name":"Squad","as":"squad"},
        {"op":"set_signature","symbol":"@squad","inputs":[{"name":"Lead","type":"string"}]}"#,
    )?;
    let squad = created(&made, "squad")?;
    let lead = (squad.parse::<u32>()? + 1).to_string();
    let link = [r#""field":"#, &lead, r#","rows":"#, &role].concat();
    // A link is a record of a newer format.
    let link = edit("set_row_link", &squad, &link);
    let answer = desk.said(r#","upgrade":true"#, &link)?;
    assert!(answer.get("refusal").is_none(), "{:?}", answer.write());
    let record = ["rows ", &lead, " ", &role].concat();
    let linked = desk.records(&squad)?;
    assert!(linked.lines().any(|line| line == record), "{linked}");
    // Records state the links: without the record the field names nothing.
    let put = |records: &str| -> Outcome {
        let lines = records.lines().map(|line| Json::Text(line.into()));
        let lines = Json::List(lines.collect()).write().ok_or("not written")?;
        let more = [r#""records":"#, &lines].concat();
        let answer = desk.said(r#","upgrade":true"#, &edit("set_content", &squad, &more))?;
        assert!(answer.get("refusal").is_none(), "{:?}", answer.write());
        Ok(())
    };
    let free: Vec<&str> = linked.lines().filter(|line| *line != record).collect();
    put(&free.join("\n"))?;
    assert_eq!(desk.records(&squad)?, free.join("\n"));
    put(&linked)?;
    assert_eq!(desk.records(&squad)?, linked);
    Ok(())
}

#[test]
fn a_sort_that_makes_several_tables_takes_no_name() -> Outcome {
    let desk = desk()?;
    for sort in ["items", "quests", "rules", "host"] {
        let edit = [
            r#"{"op":"add_symbol","sort":""#,
            sort,
            r#"","name":"Mine"}"#,
        ];
        let why = desk.refused_with(&edit.concat())?;
        assert!(why.contains("name"), "{sort}: {why}");
    }
    desk.edited(r#"{"op":"add_symbol","sort":"host"}"#)?;
    Ok(())
}

#[test]
fn a_field_named_again_keeps_what_the_rows_hold_of_it() -> Outcome {
    let (desk, role, roles) = roles()?;
    let kept = |desk: &Desk| -> Outcome {
        let rows = desk.records(&roles)?;
        assert!(
            rows.contains("i64 5") && rows.contains(r#"string "Ace""#),
            "{rows}"
        );
        Ok(())
    };
    // By name alone, in another order and beside a new one: the same fields.
    let inputs = r#"{"name":"Title","type":"string"},{"name":"Speed","type":"i64"},
        {"name":"Rank","type":"i64"}"#;
    desk.edited(&signature(&role, inputs))?;
    kept(&desk)?;
    // Other names are other fields, which would leave the row with nothing:
    // refused, accepted or not.
    let renamed = r#"{"name":"Pace","type":"i64"},{"name":"Label","type":"string"}"#;
    for more in ["", r#","confirm":true"#] {
        let answer = desk.said(more, &signature(&role, renamed))?;
        let why = why(&answer)?;
        assert!(why.contains("1 row") && why.contains("`symbol`"), "{why}");
    }
    kept(&desk)?;
    // Taking the fields away on purpose says how many rows end with nothing.
    let dry = desk.said(r#","dry_run":true,"confirm":true"#, &signature(&role, ""))?;
    let result = dry.get("receipt").and_then(|held| held.get("result"));
    let removes = result.and_then(|held| held.get("removes"));
    let emptied = removes.and_then(|held| held.get("emptied_rows"));
    let written = dry.write().ok_or("not written")?;
    assert_eq!(emptied.and_then(Json::whole), Some(1), "{written}");
    Ok(())
}
