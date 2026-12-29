//! A timeline written whole through the interface: its records are read back
//! as they were given, a graph of its class gets its tracks, and what cannot
//! be kept is refused with the reason.

use super::Outcome;
use super::reach::fixtures::{Made, Project};
use builder::Json;
use visual::graph::SymbolId;

const PATH: &str = "arena.fwdoc";

/// The request of `edit_document` over the revision the document is at.
fn edit(project: &Project, edits: &str) -> Made<String> {
    let revision = project.revision(PATH)?;
    let parts = [
        r#"{"path":""#,
        PATH,
        r#"","revision":"#,
        &revision,
        r#","edits":["#,
        edits,
        "]}",
    ];
    Ok(parts.concat())
}

fn set_content(records: &[&str]) -> Made<String> {
    let records = records.iter().map(|line| Json::Text(String::from(*line)));
    let records = Json::List(records.collect()).write().ok_or("not written")?;
    let parts = [
        r#"{"op":"set_content","symbol":1,"records":"#,
        &records,
        "}",
    ];
    Ok(parts.concat())
}

fn read(project: &Project) -> Made<Vec<String>> {
    let held = project.records(PATH, SymbolId::new(1))?;
    let held = held.iter().map(|line| line.text().map(String::from));
    Ok(held.collect::<Option<_>>().ok_or("not text")?)
}

/// A class with a timeline, which is symbol 1, and a function of the class.
fn made() -> Made<Project> {
    let project = Project::new()?;
    project.done("create_document", &[r#"{"path":""#, PATH, r#""}"#].concat())?;
    let edits = concat!(
        r#"{"op":"add_symbol","sort":"class","name":"Boss","as":"c"},"#,
        r#"{"op":"add_symbol","sort":"timeline","name":"Clip","owner":"@c"},"#,
        r#"{"op":"add_symbol","sort":"function","name":"present","owner":"@c"}"#,
    );
    project.done("edit_document", &edit(&project, edits)?)?;
    Ok(project)
}

const EVERY_SORT: [&str; 17] = [
    r#"timeline 1 "Clip" owner=0 tracks=5 keys=10 length=1.5 physics repeats starts"#,
    r#"track 0 float "Fade""#,
    "key 0 0 0 constant",
    "key 1 0.5 1 cubic 0 2",
    "key 2 1.5 1",
    r#"track 1 vector2 "Offset""#,
    "key 3 0 0 -8",
    "key 4 1.5 0 0",
    r#"track 2 vector3 "Spin""#,
    "key 5 0.5 1 2 3",
    r#"track 3 color "Tint""#,
    "key 6 0 1 1 1 0",
    "key 7 0.75 1 1 1 1",
    r#"track 4 event "Mark""#,
    "key 8 0.75",
    "key 9 0.75",
    "end timeline",
];

#[test]
fn every_sort_of_track_and_curve_is_read_back_and_reaches_its_node() -> Outcome {
    let project = made()?;
    let records = set_content(&EVERY_SORT)?;
    project.done("edit_document", &edit(&project, &records)?)?;
    assert_eq!(read(&project)?, EVERY_SORT);

    let described = project.done(
        "describe_symbol",
        &[r#"{"path":""#, PATH, r#"","symbol":2}"#].concat(),
    )?;
    let lines = described
        .get("definition")
        .and_then(|held| held.get("records"));
    let first = lines
        .and_then(|held| held.list().first())
        .and_then(Json::text);
    let graph = first.and_then(|line| line.split("graph=").nth(1));
    let graph = graph
        .and_then(|rest| rest.split(' ').next())
        .ok_or("no graph")?;
    let node = [
        r#"{"op":"add_node","graph":"#,
        graph,
        r#","kind":"timeline=1"}"#,
    ]
    .concat();
    let made = project.done("edit_document", &edit(&project, &node)?)?;
    let made = made.get("created").and_then(|held| held.list().first());
    let node = made.and_then(|held| held.get("node")).and_then(Json::whole);
    let node = node.ok_or("no node")?.to_string();
    let params = [
        r#"{"path":""#,
        PATH,
        r#"","graph":"#,
        graph,
        r#","node":"#,
        &node,
        "}",
    ];
    let pins = project.done("describe_node", &params.concat())?;
    let pins = pins.write().ok_or("not written")?;
    for name in [
        "Play from start",
        "Stop",
        "Update",
        "Finished",
        "Tint",
        "Mark",
        "Time",
    ] {
        assert!(
            pins.contains(&["\"", name, "\""].concat()),
            "{name}: {pins}"
        );
    }
    Ok(())
}

#[test]
fn what_a_timeline_cannot_keep_is_refused_with_the_reason() -> Outcome {
    let project = made()?;
    let good = [
        r#"timeline 1 "Clip" owner=0 tracks=1 keys=2 length=1.5 idle"#,
        r#"track 0 float "Fade""#,
        "key 0 0 0",
        "key 1 1.5 1",
        "end timeline",
    ];
    project.done("edit_document", &edit(&project, &set_content(&good)?)?)?;
    let revision = project.revision(PATH)?;
    let cases = [
        (
            2,
            "key 0 zero 0",
            "records[2] `key 0 zero 0`: A record is malformed.",
        ),
        (3, "key 1 2 1", "between the start and the length"),
        (3, "key 1 0 1", "Two keys of a track"),
        (3, "key 0 1.5 1", "a number of its own"),
        (
            0,
            r#"timeline 1 "Clip" owner=2 tracks=1 keys=2 length=1.5 idle"#,
            "stays with its class",
        ),
        (
            0,
            r#"timeline 1 "Clip" owner=0 tracks=1 keys=1 length=1.5 idle"#,
            "do not go back: this timeline is at tracks=1 keys=2",
        ),
        (
            0,
            r#"timeline 1 "Clip" owner=0 tracks=1 keys=2 length=0 idle repeats"#,
            "needs a length above zero",
        ),
        (
            1,
            r#"track 0 float "two words""#,
            "A name starts with a letter",
        ),
    ];
    for (at, line, why) in cases {
        let mut records = good;
        *records.get_mut(at).ok_or("no record")? = line;
        let params = edit(&project, &set_content(&records)?)?;
        let (code, message) = project.refused("edit_document", &params)?;
        assert_eq!(code, "edit_refused", "{line}");
        assert!(message.contains(why), "{line}: {message}");
    }
    assert_eq!(project.revision(PATH)?, revision);
    assert_eq!(read(&project)?, good);
    Ok(())
}
