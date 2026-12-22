use super::*;
use crate::storage::tests::Scratch;
use std::process::Command;

type Outcome = Result<(), Box<dyn std::error::Error>>;

fn said(error: StoreError) -> &'static str {
    error.message()
}

#[test]
fn both_forms_go_round_as_the_same_bytes() -> Outcome {
    let visual = encode(Some(Path::new("graphs/main.fwdoc"))).map_err(Problem::message)?;
    assert_eq!(visual, b"frameworks-project 1\nentry graphs/main.fwdoc\n");
    assert_eq!(parse(&visual), Ok(Some("graphs/main.fwdoc")));
    let bare = encode(None).map_err(Problem::message)?;
    assert_eq!(bare, b"frameworks-project 1\n");
    assert_eq!(parse(&bare), Ok(None));
    let spaced = Path::new("Jardín 庭").join("my level.v2.FWDOC");
    let bytes = encode(Some(&spaced)).map_err(Problem::message)?;
    assert_eq!(parse(&bytes), Ok(Some("Jardín 庭/my level.v2.FWDOC")));
    Ok(())
}

#[test]
fn a_bom_and_either_line_end_are_read() {
    for text in [
        "\u{feff}frameworks-project 1\r\nentry a.fwdoc\r\n",
        "frameworks-project 1\nentry a.fwdoc",
        "\u{feff}frameworks-project 1\nentry a.fwdoc\n",
    ] {
        assert_eq!(parse(text.as_bytes()), Ok(Some("a.fwdoc")), "{text:?}");
    }
    assert_eq!(parse(b"frameworks-project 1"), Ok(None));
}

#[test]
fn what_is_not_this_format_is_told_apart() {
    let cases: [(&[u8], Problem); 15] = [
        (b"", Problem::Header),
        (b"frameworks-document 1\n", Problem::Header),
        (b"frameworks-project \n", Problem::Header),
        (b"frameworks-project 1 \n", Problem::Header),
        (b"frameworks-project 1\r", Problem::Header),
        (b"\n", Problem::Header),
        (b"frameworks-project 2\n", Problem::Unsupported),
        (b"frameworks-project 10\nwhatever\n", Problem::Unsupported),
        (b"frameworks-project 1\n\n", Problem::Layout),
        (b"frameworks-project 1\n# note\n", Problem::Layout),
        (b"frameworks-project 1\nmode visual\n", Problem::Layout),
        (
            b"frameworks-project 1\nentry a.fwdoc\nentry a.fwdoc\n",
            Problem::Layout,
        ),
        (b"frameworks-project 1\nentry a.fwdoc\n\n", Problem::Layout),
        (b"frameworks-project 1\nentry \n", Problem::Entry),
        (b"frameworks-project 1\n\xff\n", Problem::NotUtf8),
    ];
    for (bytes, problem) in cases {
        assert_eq!(parse(bytes), Err(problem), "{bytes:?}");
    }
}

#[test]
fn an_entry_stays_inside_the_project_and_names_a_document() -> Outcome {
    for value in ["main.fwdoc", "a b/c.d.fwdoc", "%2e/$HOME/~.fwdoc"] {
        validate_entry(value).map_err(Problem::message)?;
    }
    for value in [
        "",
        "/main.fwdoc",
        "//host/share/main.fwdoc",
        "C:/main.fwdoc",
        "C:main.fwdoc",
        "file://main.fwdoc",
        "main.fwdoc:stream",
        "../main.fwdoc",
        "graphs/./main.fwdoc",
        "graphs//main.fwdoc",
        "graphs\\main.fwdoc",
        "graphs/main.fwdoc/",
        "graphs /main.fwdoc",
        "graphs./main.fwdoc",
        "\"main\".fwdoc",
        "con/main.fwdoc",
        "graphs/nul.fwdoc",
        "a\tb.fwdoc",
        " main.fwdoc ",
        "main.tscn",
        ".fwdoc",
    ] {
        assert_eq!(validate_entry(value), Err(Problem::Entry), "{value:?}");
    }
    for path in ["", "..\\a.fwdoc", ".\\a.fwdoc", "C:\\a.fwdoc", "\\a.fwdoc"] {
        assert_eq!(encode(Some(Path::new(path))), Err(Problem::Entry), "{path}");
    }
    Ok(())
}

#[test]
fn the_limit_is_the_same_both_ways() -> Outcome {
    // Folders of one hundred units and a last name that makes up the rest.
    let fixed = HEAD.len() + 1 + ENTRY.len() + ".fwdoc".len() + 1;
    let mut value = String::new();
    while fixed + value.len() + 101 < LIMIT {
        value.push_str(&"a".repeat(99));
        value.push('/');
    }
    value.push_str(&"b".repeat(LIMIT - fixed - value.len()));
    value.push_str(".fwdoc");
    let bytes = encode(Some(Path::new(&value))).map_err(Problem::message)?;
    assert_eq!(bytes.len(), LIMIT);
    assert_eq!(parse(&bytes), Ok(Some(value.as_str())));
    let longer = ["b", &value].concat();
    assert_eq!(encode(Some(Path::new(&longer))), Err(Problem::TooLarge));
    let mut over = bytes;
    over.push(b'\n');
    assert_eq!(parse(&over), Err(Problem::TooLarge));
    Ok(())
}

#[test]
fn reading_keeps_what_was_wrong_apart_from_what_could_not_be_read() -> Outcome {
    let folder = Scratch::new()?;
    let path = folder.file("Game.fwks");
    let missing = read(&path).err().ok_or("read nothing")?;
    assert_eq!(missing.cause(), Cause::File(StoreError::NotFound));
    assert_eq!(missing.path(), path);
    let bytes = b"\xef\xbb\xbfframeworks-project 1\r\nentry graphs/main.fwdoc\r\n";
    fs::write(&path, bytes)?;
    let manifest = read(&path).map_err(|failure| failure.message())?;
    assert_eq!(manifest.path(), path);
    assert_eq!(manifest.entry(), Some(Path::new("graphs/main.fwdoc")));
    assert_eq!(manifest.base(), Base::of(bytes));
    fs::write(&path, "nonsense")?;
    let damaged = read(&path).err().ok_or("read nonsense")?;
    assert_eq!(damaged.cause(), Cause::Content(Problem::Header));
    fs::write(&path, vec![b'a'; LIMIT + 5])?;
    let large = read(&path).err().ok_or("read it all")?;
    assert_eq!(large.cause(), Cause::Content(Problem::TooLarge));
    Ok(())
}

#[test]
fn every_child_that_takes_the_suffix_is_a_candidate() -> Outcome {
    let folder = Scratch::new()?;
    for name in ["b.fwks", ".hidden.FwKs", ".fwks", "notes.txt", "afwks"] {
        fs::write(folder.file(name), "")?;
    }
    fs::create_dir(folder.file("folder.fwks"))?;
    fs::write(folder.file("folder.fwks").join("nested.fwks"), "")?;
    let outside = Scratch::new()?;
    junction(&folder.file("linked.fwks"), outside.path())?;
    let found = candidates(folder.path()).map_err(said)?;
    let held: Vec<_> = found
        .iter()
        .map(|candidate| {
            let name = candidate.path().file_name().and_then(|name| name.to_str());
            (name, candidate.irregular())
        })
        .collect();
    assert_eq!(
        held,
        [
            (Some(".fwks"), Some(Irregular::Unnamed)),
            (Some(".hidden.FwKs"), None),
            (Some("b.fwks"), None),
            (Some("folder.fwks"), Some(Irregular::Folder)),
            (Some("linked.fwks"), Some(Irregular::Link)),
        ]
    );
    let mut irregular = found.iter().filter_map(Candidate::irregular);
    assert!(irregular.all(|why| !why.message().is_empty()));
    assert_eq!(
        candidates(&folder.file("absent")),
        Err(StoreError::NotFound)
    );
    Ok(())
}

#[test]
fn a_name_is_added_to_the_whole_name_or_falls_back() {
    assert_eq!(new_name("Garden 2.5"), Ok(String::from("Garden 2.5.fwks")));
    for refused in ["", "a.", "CON", "a/b", &"a".repeat(251)] {
        assert_eq!(new_name(refused), Err(StoreError::InvalidPath), "{refused}");
    }
    assert_eq!(folder_name(Path::new("games/Garden.v2")), "Garden.v2.fwks");
    assert_eq!(folder_name(Path::new("games/nul")), "project.fwks");
    assert_eq!(folder_name(Path::new("C:\\")), "project.fwks");
}

pub(crate) fn junction(at: &Path, to: &Path) -> Outcome {
    let plain = |path: &Path| crate::storage::display(path);
    let made = Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(plain(at))
        .arg(plain(to))
        .output()?;
    if made.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&made.stderr).into_owned().into())
    }
}

#[test]
fn nothing_on_the_way_may_lead_elsewhere() -> Outcome {
    let folder = Scratch::new()?;
    let outside = Scratch::new()?;
    let root = folder.file("game");
    fs::create_dir_all(root.join("graphs"))?;
    fs::write(root.join("graphs/main.fwdoc"), "")?;
    fs::write(outside.file("main.fwdoc"), "")?;
    fs::write(outside.file("Game.fwks"), "frameworks-project 1\n")?;
    let inside = contained(&root, Path::new("graphs/main.fwdoc")).map_err(said)?;
    assert_eq!(inside, root.join("graphs").join("main.fwdoc"));
    let absent = contained(&root, Path::new("new/main.fwdoc")).map_err(said)?;
    assert_eq!(absent, root.join("new").join("main.fwdoc"));
    for path in ["../main.fwdoc", "graphs/../../x", "C:\\x", "\\x", "a:b", ""] {
        let refused = contained(&root, Path::new(path));
        assert_eq!(refused, Err(StoreError::InvalidPath), "{path}");
    }
    junction(&root.join("away"), outside.path())?;
    let linked = contained(&root, Path::new("away/main.fwdoc"));
    assert_eq!(linked, Err(StoreError::Moved));
    let folder_at_end = contained(&root, Path::new("graphs"));
    assert_eq!(folder_at_end, Err(StoreError::Moved));
    // A root reached through a junction is the folder it leads to.
    junction(&folder.file("alias"), &root)?;
    let real = contained(&folder.file("alias"), Path::new("graphs/main.fwdoc"));
    assert_eq!(real, Ok(root.join("graphs").join("main.fwdoc")));
    junction(&root.join("Game.fwks"), outside.path())?;
    let refused = read(&root.join("Game.fwks")).err().ok_or("read a link")?;
    assert_eq!(refused.cause(), Cause::File(StoreError::Moved));
    Ok(())
}
