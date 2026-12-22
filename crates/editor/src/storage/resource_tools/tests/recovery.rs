//! One writer at a time, records that cannot be read, and a process that really ends.

use super::*;

const ABORT: &str = "FRAMEWORKS_TEST_ABORT_AT_COMMIT";

#[test]
fn a_second_writer_is_refused_from_the_record_to_the_last_row() -> Made<()> {
    let (game, state) = project("editor-unit-intent-busy")?;
    let batch = made(&game)?;
    let mut looked = 0;
    apply(&state, &game, &batch, |step| {
        assert_eq!(
            recover_project(&state, &game),
            Err(StoreError::Busy),
            "{step:?}"
        );
        assert_eq!(
            apply(&state, &game, &batch, |_| Ok(())),
            Err(BUSY.to_owned())
        );
        looked += 1;
        Ok(())
    })?;
    assert_eq!(looked, 8);
    assert_eq!(files(&game), ["after", "0", "0", "1", "1"]);
    Ok(())
}

#[test]
fn two_projects_that_share_a_state_folder_keep_their_own_records() -> Made<()> {
    let (game, state) = project("editor-unit-intent-shared")?;
    let other = state.with_file_name("other");
    fs::create_dir_all(&other)?;
    let batch = made(&game)?;
    cut(&state, &game, &batch, 2)?;
    assert_eq!(recover_project(&state, &other), Ok(Recovery::Clean));
    assert_eq!(settled(&state, &other), Ok(()));
    assert_eq!(files(&game)[0], "after");
    assert_eq!(records(&state)?, 1);
    assert_eq!(recover_project(&state, &game), Ok(Recovery::Reversed));
    Ok(())
}

#[test]
fn a_record_that_cannot_be_read_is_kept_with_the_files() -> Made<()> {
    for damage in ["plan", "cut", "copy", "state"] {
        let (game, state) = project("editor-unit-intent-damaged")?;
        let batch = made(&game)?;
        let dir = cut(&state, &game, &batch, 2)?;
        let before = files(&game);
        match damage {
            "plan" => fs::write(dir.join(record::PLAN), "frameworks-resource-intent 9\n")?,
            "cut" => {
                let held = fs::read(dir.join(record::PLAN))?;
                let half = held.get(..held.len() / 2).ok_or("empty plan")?;
                fs::write(dir.join(record::PLAN), half)?;
            }
            "copy" => fs::remove_file(dir.join("0.before"))?,
            _ => fs::remove_file(dir.join(STATE))?,
        }
        assert_eq!(
            recover_project(&state, &game),
            Err(StoreError::Damaged),
            "{damage}"
        );
        assert!(settled(&state, &game).is_err(), "{damage}");
        assert_eq!(files(&game), before, "{damage}");
        assert!(dir.join(record::PLAN).exists(), "{damage}");
    }
    Ok(())
}

#[test]
fn a_cleanup_that_fails_after_the_commit_is_success_and_only_cleanup_is_left() -> Made<()> {
    let (game, state) = project("editor-unit-intent-cleanup")?;
    let batch = made(&game)?;
    apply(&state, &game, &batch, |step| {
        if step == Step::Cleanup {
            return Err(io::Error::other("held"));
        }
        Ok(())
    })?;
    assert_eq!(records(&state)?, 1);
    assert_eq!(recover_project(&state, &game), Ok(Recovery::Finished));
    assert_eq!(recover_project(&state, &game), Ok(Recovery::Clean));
    assert_eq!(files(&game), ["after", "0", "0", "1", "1"]);
    Ok(())
}

#[test]
fn an_earlier_record_is_put_back_only_when_it_can_be_read_without_guessing() -> Made<()> {
    let (game, state) = project("editor-unit-intent-earlier")?;
    let batch = made(&game)?;
    let earlier = state.join(FOLDER).join(EARLIER);
    for (line, settles) in [
        ("move 9 42 art/Hero Idle.png new/Hero Idle.png\n", false),
        ("", true),
    ] {
        fs::create_dir_all(&earlier)?;
        fs::write(earlier.join("0.before"), "before")?;
        fs::write(earlier.join("0.after"), "after")?;
        fs::write(game.join("top.txt"), "after")?;
        let plan = [
            "frameworks-resource-intent 1\nproject ",
            &game.to_string_lossy(),
            "\nreplace 0 top.txt\n",
            line,
        ];
        fs::write(earlier.join(record::PLAN), plan.concat())?;
        fs::write(earlier.join(STATE), PENDING)?;
        let found = recover_project(&state, &game).map_err(StoreError::message)?;
        if settles {
            assert_eq!(found, Recovery::Reversed);
            assert_eq!(files(&game)[0], "before");
        } else {
            assert!(matches!(found, Recovery::Conflict(_)), "{found:?}");
            assert_eq!(files(&game)[0], "after");
            assert!(earlier.join(record::PLAN).exists());
            assert!(apply(&state, &game, &batch, |_| Ok(())).is_err());
        }
    }
    Ok(())
}

/// The child applies and aborts for real at each transition; the parent admits
/// the project after it, twice.
#[test]
fn a_process_that_ends_at_any_transition_is_settled_by_the_next() -> Made<()> {
    let name = "editor-unit-intent-abort";
    if let Some(at) = std::env::var_os(ABORT) {
        let at: usize = at.to_string_lossy().parse()?;
        let (game, state) = place(name);
        let batch = made(&game)?;
        let mut seen = 0;
        apply(&state, &game, &batch, |_| {
            if seen == at {
                std::process::abort();
            }
            seen += 1;
            Ok(())
        })?;
        return Err("the child was not stopped".into());
    }
    // Before and after each of the three rows, then the mark and the cleanup.
    for at in 0..8 {
        let (game, state) = project(name)?;
        let before = files(&game);
        let ran = std::process::Command::new(std::env::current_exe()?)
            .args([
                "--exact",
                "storage::resource_tools::tests::recovery::a_process_that_ends_at_any_transition_is_settled_by_the_next",
            ])
            .env(ABORT, at.to_string())
            .output()?;
        assert!(!ran.status.success(), "{at}");
        assert_eq!(records(&state)?, 1, "{at}");
        // Only the cleanup comes after the change was marked as finished.
        let (expected, held) = if at == 7 {
            let after = ["after", "0", "0", "1", "1"].map(String::from);
            (Recovery::Finished, after.to_vec())
        } else {
            (Recovery::Reversed, before)
        };
        assert_eq!(recover_project(&state, &game), Ok(expected), "{at}");
        assert_eq!(recover_project(&state, &game), Ok(Recovery::Clean), "{at}");
        assert_eq!(files(&game), held, "{at}");
    }
    Ok(())
}

/// A project with the plugin an earlier version enabled, with only the file that is empty.
fn legacy(name: &str) -> Made<(PathBuf, PathBuf)> {
    let (game, state) = project(name)?;
    fs::create_dir_all(game.join("addons/frameworks_bridge"))?;
    fs::write(game.join("addons/frameworks_bridge/.gdignore"), "")?;
    fs::write(game.join("project.godot"), SETTINGS)?;
    Ok((game, state))
}

const SETTINGS: &str = "[editor_plugins]\n\nenabled=PackedStringArray(\"res://addons/frameworks_bridge/plugin.cfg\")\n";

#[test]
fn a_legacy_removal_is_only_what_was_shown_and_is_recovered_like_any_change() -> Made<()> {
    let (game, state) = legacy("editor-unit-intent-legacy")?;
    let backup = state.with_file_name("backup");
    let shown = builder::find(&game)?;
    fs::write(game.join("project.godot"), [SETTINGS, "; mine\n"].concat())?;
    let said = remove_legacy(&state, &game, &backup, &shown)
        .err()
        .ok_or("it removed what was not shown")?;
    assert!(said.contains("since it was shown"), "{said}");
    assert!(game.join("addons/frameworks_bridge/.gdignore").exists());
    // A process that ends after the files were removed leaves a record that puts them back.
    fs::write(game.join("project.godot"), SETTINGS)?;
    let (_, changes) = builder::Legacy::changes(&game)?;
    let intent = record::Intent {
        files: changes
            .into_iter()
            .map(|(path, before, after)| record::FileRow {
                path,
                before,
                after,
                identity: None,
            })
            .collect(),
        moves: Vec::new(),
    };
    let guard = Guard::take(&state, &game).map_err(StoreError::message)?;
    guard.publish(&intent)?;
    drop(guard);
    builder::remove(&game, &backup)?;
    assert!(!game.join("addons/frameworks_bridge").exists());
    assert_eq!(recover_project(&state, &game), Ok(Recovery::Reversed));
    assert!(game.join("addons/frameworks_bridge/.gdignore").is_file());
    assert_eq!(fs::read_to_string(game.join("project.godot"))?, SETTINGS);
    // And the removal that was shown is done whole.
    let shown = builder::find(&game)?;
    let again = state.with_file_name("backup-again");
    assert!(!remove_legacy(&state, &game, &again, &shown)?.is_empty());
    assert!(builder::find(&game)?.is_empty());
    assert_eq!(records(&state)?, 0);
    Ok(())
}

/// The names beside the files of `game` that only a staged copy has.
fn staged(game: &Path) -> Made<Vec<String>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(game)? {
        let name = entry?.file_name().to_string_lossy().into_owned();
        if name.ends_with(".frameworks.tmp") {
            found.push(name);
        }
    }
    Ok(found)
}

#[test]
fn a_staged_copy_has_a_name_of_its_own_and_a_refusal_leaves_none() -> Made<()> {
    let (game, _) = project("editor-unit-intent-staged")?;
    let top = game.join("top.txt");
    // What a process that ended between writing its copy and renaming it leaves.
    let left = "top.txt.1.frameworks.tmp";
    fs::write(game.join(left), "left")?;
    rows::replaced(&top, b"before", None, b"after").map_err(|failed| failed.why)?;
    assert_eq!(fs::read(&top)?, b"after");
    assert_eq!(fs::read(game.join(left))?, b"left");

    // The rename itself is refused, after the copy was written.
    let open = fs::metadata(&top)?.permissions();
    let mut locked = open.clone();
    locked.set_readonly(true);
    fs::set_permissions(&top, locked)?;
    let refused = rows::replaced(&top, b"after", None, b"again");
    fs::set_permissions(&top, open)?;
    assert!(refused.is_err_and(|failed| !failed.begun));
    assert_eq!(fs::read(&top)?, b"after");
    assert_eq!(staged(&game)?, [left]);
    Ok(())
}
