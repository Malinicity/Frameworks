//! What an import run of the engine is taken to prove.

use super::*;

/// A stand-in for the engine: a program that does `body` in the project, which
/// is its third argument.
fn engine(root: &Path, body: &str) -> std::io::Result<PathBuf> {
    let engine = root.join("engine");
    let start = "use std::path::PathBuf;\nuse std::process::ExitCode;\n\
        fn main() -> ExitCode {\n\
        let Some(project) = std::env::args_os().nth(3).map(PathBuf::from) else {\n\
        return 9.into();\n};\n\
        let _ = &project;\n";
    crate::fake::program(&engine, &[start, body, "\n}\n"].concat())?;
    Ok(engine)
}

const COUNTED: &str = "let tries = std::fs::OpenOptions::new()\n\
    .append(true).create(true).open(project.join(\"tries\"));\n\
    let counted = tries.and_then(|mut held| std::io::Write::write_all(&mut held, b\"launch\\n\"));\n\
    if counted.is_err() { return 9.into(); }\n";
const PREPARED: &str =
    "if std::fs::create_dir_all(project.join(\".godot/imported\")).is_err() { return 9.into(); }\n";

fn tries(root: &Path) -> std::io::Result<usize> {
    Ok(fs::read_to_string(root.join("tries"))?.lines().count())
}

#[test]
fn a_partial_import_directory_is_not_a_completion_witness() -> Outcome {
    let root = folder("unimported")?;
    let cache = root.join(".godot");
    fs::create_dir_all(cache.join("imported"))?;
    assert!(super::super::never_imported(&root));
    let engine = engine(&root, &[COUNTED, "0.into()"].concat())?;
    let stopped = super::super::import(&engine, &root, &AtomicBool::new(true));
    assert!(matches!(&stopped, Err(error) if error.kind() == ErrorKind::Interrupted));
    assert!(!root.join("tries").exists(), "a stopped import started");
    assert!(super::super::never_imported(&root));

    super::super::import(&engine, &root, &AtomicBool::new(false))?;
    assert_eq!(tries(&root)?, 1);
    assert!(!super::super::never_imported(&root));
    fs::remove_dir_all(cache.join("imported"))?;
    assert!(super::super::never_imported(&root));
    Ok(())
}

/// Godot can crash once its work is done: asked again, it has nothing left.
#[test]
fn an_import_the_engine_ends_badly_is_asked_once_more() -> Outcome {
    let root = folder("import-again")?;
    let once = "let tried = project.join(\"tried\");\n\
        if tried.exists() { return 0.into(); }\n\
        if std::fs::write(tried, \"\").is_err() { return 9.into(); }\n\
        1.into()";
    let engine = engine(&root, &[COUNTED, PREPARED, once].concat())?;
    super::super::import(&engine, &root, &AtomicBool::new(false))?;
    assert_eq!(tries(&root)?, 2);
    assert!(!super::super::never_imported(&root));
    Ok(())
}

#[test]
fn an_import_that_fails_twice_leaves_no_completion_witness() -> Outcome {
    let root = folder("import-twice-bad")?;
    let engine = engine(&root, &[COUNTED, PREPARED, "1.into()"].concat())?;
    assert!(super::super::import(&engine, &root, &AtomicBool::new(false)).is_err());
    assert_eq!(tries(&root)?, 2);
    assert!(super::super::never_imported(&root));
    Ok(())
}

#[test]
fn a_completion_record_of_another_is_neither_trusted_nor_replaced() -> Outcome {
    let root = folder("import-foreign")?;
    let cache = root.join(".godot");
    fs::create_dir_all(cache.join("imported"))?;
    let record = cache.join("frameworks-import-ready");
    let engine = engine(&root, &[COUNTED, "0.into()"].concat())?;
    for held in ["mine", "a record longer than the one Frameworks writes"] {
        fs::write(&record, held)?;
        assert!(super::super::never_imported(&root));
        assert!(super::super::import(&engine, &root, &AtomicBool::new(false)).is_err());
        assert!(!root.join("tries").exists());
        assert_eq!(fs::read_to_string(&record)?, held);
    }
    fs::remove_file(&record)?;
    super::super::import(&engine, &root, &AtomicBool::new(false))?;
    assert!(!super::super::never_imported(&root));
    Ok(())
}

/// Godot ends well after an import that lost a file: its words and its record say so.
#[test]
fn an_import_that_lost_a_file_is_not_taken_for_done() -> Outcome {
    let root = folder("import-lost")?;
    let said = "let error = b\"ERROR: Error importing 'res://dot.svg'.\\n\";\n\
        if std::io::Write::write_all(&mut std::io::stderr(), error).is_err() { return 9.into(); }\n\
        0.into()";
    let loud = engine(&root, &[COUNTED, PREPARED, said].concat())?;
    assert!(super::super::import(&loud, &root, &AtomicBool::new(false)).is_err());
    assert_eq!(tries(&root)?, 1);
    assert!(super::super::never_imported(&root));
    // A silent run whose record says the file is not valid is refused too.
    fs::write(root.join("dot.svg"), "not an svg")?;
    let record = "[remap]\n\nimporter=\"texture\"\nvalid=false\n";
    fs::write(root.join("dot.svg.import"), record)?;
    let silent = engine(&root, "0.into()")?;
    let refused = super::super::import(&silent, &root, &AtomicBool::new(false));
    assert!(matches!(&refused, Err(error) if error.to_string().contains("dot.svg")));
    assert!(super::super::never_imported(&root));
    // Once the record is repaired the same run is done.
    fs::write(
        root.join("dot.svg.import"),
        "[remap]\n\nimporter=\"texture\"\nvalid=true\n",
    )?;
    super::super::import(&silent, &root, &AtomicBool::new(false))?;
    assert!(!super::super::never_imported(&root));
    Ok(())
}

/// A warning says nothing of a lost file: one run is enough to take it for done.
#[test]
fn a_warning_of_the_engine_does_not_refuse_the_import() -> Outcome {
    let root = folder("import-warned")?;
    let warned = "let warning = b\"WARNING: a texture was rescaled\\n\";\n\
        if std::io::Write::write_all(&mut std::io::stderr(), warning).is_err() { return 9.into(); }\n\
        0.into()";
    let engine = engine(&root, &[COUNTED, PREPARED, warned].concat())?;
    super::super::import(&engine, &root, &AtomicBool::new(false))?;
    assert_eq!(tries(&root)?, 1);
    assert!(!super::super::never_imported(&root));
    Ok(())
}

/// Words that did not fit cannot say that nothing was lost, on either stream.
#[test]
fn an_answer_too_long_to_keep_is_not_read_as_done() -> Outcome {
    for (name, redirect) in [("import-long-out", "stdout"), ("import-long-err", "stderr")] {
        let root = folder(name)?;
        fs::write(
            root.join("said.txt"),
            "a line of no matter\n".repeat(1 << 16),
        )?;
        let said = [
            "let Ok(said) = std::fs::read(project.join(\"said.txt\")) else { return 9.into(); };\n\
            if std::io::Write::write_all(&mut std::io::",
            redirect,
            "(), &said).is_err() { return 9.into(); }\n0.into()",
        ]
        .concat();
        let engine = engine(&root, &[COUNTED, PREPARED, &said].concat())?;
        let refused = super::super::import(&engine, &root, &AtomicBool::new(false));
        assert!(
            matches!(&refused, Err(error) if error.to_string().contains("truncated")),
            "{name}: {refused:?}"
        );
        assert_eq!(tries(&root)?, 1);
        assert!(super::super::never_imported(&root));
    }
    Ok(())
}

/// Godot does not try an invalid file again by itself: the mark is taken off
/// for it, and put back when Godot did not write the record anew.
#[test]
fn a_file_marked_invalid_is_offered_again_and_stays_marked_when_not_tried() -> Outcome {
    let root = folder("import-retried")?;
    let record = root.join("dot.svg.import");
    let marked = "[remap]\n\nimporter=\"texture\"\nuid=\"uid://dot\"\nvalid=false\n";
    fs::write(root.join("dot.svg"), "repaired")?;
    fs::write(&record, marked)?;
    let looking = "let record = std::fs::read_to_string(project.join(\"dot.svg.import\"));\n\
        if record.is_ok_and(|held| held.contains(\"valid\")) { return 0.into(); }\n\
        if std::fs::write(project.join(\"offered\"), \"once\").is_err() { return 9.into(); }\n\
        0.into()";
    let engine = engine(&root, &[COUNTED, PREPARED, looking].concat())?;
    assert!(super::super::import(&engine, &root, &AtomicBool::new(false)).is_err());
    assert!(root.join("offered").exists(), "the mark was still there");
    assert_eq!(fs::read_to_string(&record)?, marked);
    assert!(super::super::never_imported(&root));
    Ok(())
}

/// The record of the version that trusted an exit code is not trusted any more.
#[test]
fn the_record_of_the_earlier_proof_is_dropped_and_the_import_redone() -> Outcome {
    let root = folder("import-old-proof")?;
    let cache = root.join(".godot");
    fs::create_dir_all(cache.join("imported"))?;
    fs::write(
        cache.join("frameworks-import-ready"),
        "Frameworks first import 1\n",
    )?;
    assert!(super::super::never_imported(&root));
    let engine = engine(&root, &[COUNTED, "0.into()"].concat())?;
    super::super::import(&engine, &root, &AtomicBool::new(false))?;
    assert_eq!(tries(&root)?, 1);
    assert!(!super::super::never_imported(&root));
    Ok(())
}

/// A file added or changed after the import is imported before the next Run.
#[test]
fn a_new_or_changed_source_is_due_for_import() -> Outcome {
    let root = folder("import-due")?;
    let cache = root.join(".godot");
    fs::create_dir_all(cache.join("imported"))?;
    let engine = engine(&root, &[COUNTED, "0.into()"].concat())?;
    let due = |root: &Path| super::super::import_due(root, &AtomicBool::new(false));
    assert!(due(&root)?);
    super::super::import(&engine, &root, &AtomicBool::new(false))?;
    assert!(!due(&root)?);
    let picture = root.join("dot.png");
    fs::write(&picture, "picture")?;
    assert!(due(&root)?, "a picture without its record");
    fs::write(root.join("dot.png.import"), "[remap]\n")?;
    super::super::import(&engine, &root, &AtomicBool::new(false))?;
    assert!(!due(&root)?);
    let later =
        fs::metadata(cache.join("frameworks-import-ready"))?.modified()? + Duration::from_secs(5);
    fs::File::options()
        .write(true)
        .open(&picture)?
        .set_modified(later)?;
    assert!(due(&root)?, "a picture changed after the import");
    Ok(())
}

#[test]
fn an_import_stopped_before_it_starts_launches_nothing() -> Outcome {
    let root = folder("import-stopped-before")?;
    let engine = engine(&root, &[COUNTED, "0.into()"].concat())?;
    let result = super::super::import(&engine, &root, &AtomicBool::new(true));
    assert!(matches!(&result, Err(error) if error.kind() == ErrorKind::Interrupted));
    assert!(!root.join("tries").exists());
    Ok(())
}

#[test]
fn stopping_an_import_does_not_start_another_process() -> Outcome {
    let root = folder("import-stopped-in-flight")?;
    let hold = "loop { std::thread::sleep(std::time::Duration::from_millis(50)); }";
    let held = [COUNTED, PREPARED, hold].concat();
    let engine = engine(&root, &held)?;
    let cancel = AtomicBool::new(false);
    let result = std::thread::scope(|scope| {
        let worker = scope.spawn(|| super::super::import(&engine, &root, &cancel));
        let started = Instant::now();
        while !root.join(".godot/imported").is_dir() && started.elapsed() < Duration::from_secs(10)
        {
            std::thread::sleep(Duration::from_millis(10));
        }
        cancel.store(true, Ordering::Release);
        worker.join()
    });
    let result = result.map_err(|_| "the import thread failed")?;
    assert!(matches!(&result, Err(error) if error.kind() == ErrorKind::Interrupted));
    assert_eq!(tries(&root)?, 1);
    assert!(super::super::never_imported(&root));
    Ok(())
}

/// Godot keeps the record of a picture that was deleted outside its editor:
/// it is not a file of the project any more.
#[test]
fn a_record_whose_file_is_gone_is_no_resource() -> Outcome {
    let root = folder("orphan-record")?;
    let record = "[remap]\n\nimporter=\"texture\"\ntype=\"CompressedTexture2D\"\n";
    fs::write(root.join("held.png.import"), record)?;
    fs::write(root.join("held.png"), "")?;
    fs::write(root.join("gone.png.import"), record)?;
    let found = crate::project::imported(&root, &AtomicBool::new(false))?;
    let paths: Vec<_> = found.iter().map(|held| held.path.as_str()).collect();
    assert_eq!(paths, ["res://held.png"]);
    Ok(())
}

/// Godot skips a file whose name starts with a dot on Linux and keeps no
/// record of it: it cannot leave the project waiting for an import.
#[test]
fn a_hidden_file_is_no_source_to_import() -> Outcome {
    let root = folder("import-hidden")?;
    fs::create_dir_all(root.join(".godot/imported"))?;
    let engine = engine(&root, &[COUNTED, "0.into()"].concat())?;
    let cancel = AtomicBool::new(false);
    super::super::import(&engine, &root, &cancel)?;
    let mark = super::super::import_mark(&root, &cancel)?;
    fs::write(root.join(".held.png"), "hidden")?;
    assert!(!super::super::import_due(&root, &cancel)?);
    assert_eq!(super::super::import_mark(&root, &cancel)?, mark);
    Ok(())
}
