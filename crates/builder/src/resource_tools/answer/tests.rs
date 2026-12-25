use super::*;
use crate::json;
use crate::resource_tools::scratch::tests::folders;
use std::fs;
use std::path::PathBuf;

type Made<T> = Result<T, Box<dyn std::error::Error>>;

const TOP: &str = "[gd_scene format=3]\n[ext_resource type=\"Resource\" path=\"res://held.tres\" id=\"1\"]\n[node name=\"Top\" type=\"Node\"]\nprocess_priority = 1\n";
const HELD: &str = "[gd_resource format=3]\n[resource]\n";
const SET: &str = "{\"file\":\"res://top.tscn\",\"node\":\".\",\"property\":\"process_priority\",\"before\":\"1\",\"after\":\"2\"}";

/// A run as far as the answer: the scene copied, and what the tool left of its copy.
struct Run {
    project: PathBuf,
    copy: PathBuf,
    inputs: scratch::Inventory,
}

fn ran(name: &str) -> Made<Run> {
    let (project, copy) = folders(name, &[("top.tscn", TOP), ("held.tres", HELD)])?;
    let inputs = scratch::scene(&project, &copy, "res://top.tscn")?;
    fs::write(copy.join("top.tscn"), TOP.replace("= 1\n", "= 2\n"))?;
    Ok(Run {
        project,
        copy,
        inputs,
    })
}

impl Run {
    fn answer(&self, rows: &str) -> Made<Result<Proposal, StoreError>> {
        let text = [
            "{\"version\":1,\"token\":\"t\",\"status\":\"ok\",\"reports\":[],\"nodes\":[],",
            rows,
            "}",
        ]
        .concat();
        let held = json::parse(&text).ok_or("not json")?;
        Ok(read(
            &held,
            "t",
            (&self.project, "act"),
            &self.copy,
            self.inputs.clone(),
            &AtomicBool::new(false),
        ))
    }

    fn whole(&self) -> Made<Result<Proposal, StoreError>> {
        let rows = [
            "\"sets\":[",
            SET,
            "],\"moves\":[],\"files\":[\"res://top.tscn\"]",
        ];
        self.answer(&rows.concat())
    }
}

#[test]
fn what_was_saved_while_the_tool_ran_is_not_proposed_over() -> Made<()> {
    for (name, file, saved) in [
        ("own", "top.tscn", TOP.replace("\"Top\"", "\"Renamed\"")),
        (
            "dependency",
            "held.tres",
            [HELD, "resource_name = \"b\"\n"].concat(),
        ),
        ("sidecar", "held.tres.uid", String::from("uid://late\n")),
    ] {
        let run = ran(&["builder-unit-answer-", name].concat())?;
        fs::write(run.project.join(file), &saved)?;
        let refused = run.whole()?.err().ok_or(name)?;
        assert!(refused.to_string().contains("changed since"), "{refused}");
        assert_eq!(fs::read_to_string(run.project.join(file))?, saved);
    }
    Ok(())
}

#[test]
fn a_proposal_still_asks_for_what_it_only_read() -> Made<()> {
    let run = ran("builder-unit-answer-after")?;
    let proposal = run.whole()??;
    assert_eq!(proposal.unchanged(&run.project), Ok(()));
    let file = proposal.files.first().ok_or("no file")?;
    assert_eq!(file.before, TOP.as_bytes());
    fs::write(run.project.join("held.tres"), "[gd_resource format=3]\n")?;
    assert!(proposal.unchanged(&run.project).is_err());
    Ok(())
}

#[test]
fn nothing_is_proposed_in_what_others_installed() -> Made<()> {
    for folder in ["addons", "Frameworks"] {
        let name = ["builder-unit-answer-theirs-", folder].concat();
        let scene = [folder, "/top.tscn"].concat();
        let (project, copy) = folders(&name, &[(&scene, TOP), ("held.tres", HELD)])?;
        let inputs = scratch::scene(&project, &copy, &["res://", &scene].concat())?;
        fs::write(copy.join(&scene), TOP.replace("= 1\n", "= 2\n"))?;
        let run = Run {
            project,
            copy,
            inputs,
        };
        let named = ["\"res://", &scene, "\""].concat();
        let rows = [
            "\"sets\":[",
            &SET.replace("\"res://top.tscn\"", &named),
            "],\"moves\":[],\"files\":[",
            &named,
            "]",
        ];
        let refused = run.answer(&rows.concat())?.err().ok_or(folder)?;
        assert!(refused.to_string().contains("addons/"), "{refused}");
        // Composing it is refused before any engine is looked for.
        let request = crate::resource_tools::Composition {
            root: &run.project,
            engine: None,
            project: &run.project,
            scene: &["res://", &scene].concat(),
            edits: &[],
        };
        let cancel = AtomicBool::new(false);
        let refused = crate::resource_tools::compose(&request, &cancel).err();
        let refused = refused.ok_or(folder)?;
        assert!(refused.to_string().contains("addons/"), "{refused}");
    }
    Ok(())
}

#[test]
fn an_answer_that_is_not_whole_or_not_of_its_files_is_refused() -> Made<()> {
    let run = ran("builder-unit-answer-shape")?;
    let file = "\"res://top.tscn\"";
    let other = SET.replace("top.tscn", "held.tres");
    for rows in [
        // A list that is missing, or is not a list.
        ["\"moves\":[],\"files\":[]", "", "", "", ""].concat(),
        ["\"sets\":{},\"moves\":[],\"files\":[]", "", "", "", ""].concat(),
        // A file twice, a set twice.
        [
            "\"sets\":[",
            SET,
            "],\"moves\":[],\"files\":[",
            file,
            ",\"res://top.tscn\"]",
        ]
        .concat(),
        [
            "\"sets\":[",
            SET,
            ",",
            SET,
            "],\"moves\":[],\"files\":[\"res://top.tscn\"]",
        ]
        .concat(),
        // A set whose file was not saved, and a saved file no set explains.
        [
            "\"sets\":[",
            &other,
            "],\"moves\":[],\"files\":[",
            file,
            "]",
        ]
        .concat(),
        ["\"sets\":[],\"moves\":[],\"files\":[", file, "]", "", ""].concat(),
    ] {
        assert!(run.answer(&rows)?.is_err(), "{rows}");
    }
    // A change that the file does not hold is not one, unless it changed nothing.
    fs::write(run.copy.join("top.tscn"), TOP)?;
    assert!(run.whole()?.is_err());
    let still = SET.replace("\"after\":\"2\"", "\"after\":\"1\"");
    let rows = [
        "\"sets\":[",
        &still,
        "],\"moves\":[],\"files\":[",
        file,
        "]",
    ]
    .concat();
    assert!(run.answer(&rows)??.is_empty());
    Ok(())
}
