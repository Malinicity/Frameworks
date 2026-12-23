use super::{Intent, List, MAX_ENTRIES, Refused, read, reset, update};
use crate::storage::tests::Scratch;
use std::cell::Cell;
use std::error::Error;
use std::path::{Path, PathBuf};

type Outcome = Result<(), Box<dyn Error>>;

/// A list file in a folder that lasts as long as the guard.
fn scratch(name: &str) -> Result<(Scratch, PathBuf), Box<dyn Error>> {
    let folder = Scratch::named(&["recent-projects-", name].concat())?;
    let file = folder.file("recent-projects.txt");
    Ok((folder, file))
}

fn root(number: usize) -> PathBuf {
    PathBuf::from([r"C:\Games\", &number.to_string()].concat())
}

fn alike(first: &Path, second: &Path) -> bool {
    first.as_os_str().eq_ignore_ascii_case(second.as_os_str())
}

fn done(file: &Path, intent: Intent) -> Result<super::Stored, &'static str> {
    update(file, &intent, alike).map_err(Refused::message)
}

fn touch(file: &Path, number: usize) -> Result<super::Stored, &'static str> {
    let at = number as u64;
    done(
        file,
        Intent::Touch {
            root: root(number),
            at,
        },
    )
}

fn pin(file: &Path, number: usize) -> Result<super::Stored, &'static str> {
    let root = root(number);
    done(file, Intent::SetPinned { root, pinned: true })
}

fn roots(list: &List) -> Vec<&Path> {
    list.entries().iter().map(super::Entry::root).collect()
}

#[test]
fn use_moves_to_the_front_pins_show_first_and_remove_takes_only_the_row() -> Outcome {
    let (_folder, file) = scratch("order")?;
    assert!(super::file().is_none_or(|held| held.ends_with("recent-projects.txt")));
    assert_eq!(read(&file), Ok(List::default()));
    for number in [1, 2, 3] {
        touch(&file, number)?;
    }
    pin(&file, 1)?;
    let list = touch(&file, 2)?.list;
    assert_eq!(roots(&list), [root(2), root(3), root(1)]);
    let shown: Vec<_> = list
        .shown()
        .map(|held| (held.root(), held.pinned()))
        .collect();
    let expected = [root(1), root(2), root(3)];
    assert_eq!(
        shown,
        [
            (&*expected[0], true),
            (&*expected[1], false),
            (&*expected[2], false)
        ]
    );
    let text = std::fs::read_to_string(&file)?;
    assert_eq!(
        text,
        "frameworks-recent-projects 1\n0\t2\tC:\\Games\\2\n0\t3\tC:\\Games\\3\n1\t1\tC:\\Games\\1\n"
    );
    std::fs::write(&file, text.replace('\n', "\r\n"))?;
    assert_eq!(read(&file), Ok(list));

    let list = done(&file, Intent::Remove { root: root(3) })?.list;
    assert_eq!(roots(&list), [root(2), root(1)]);
    assert_eq!(list.entries().first().map(super::Entry::used), Some(2));
    Ok(())
}

#[test]
fn a_relocated_row_that_meets_another_becomes_one_and_stays_pinned() -> Outcome {
    let (_folder, file) = scratch("relocate")?;
    for number in [1, 2, 3] {
        touch(&file, number)?;
    }
    pin(&file, 1)?;
    let to = PathBuf::from(r"c:\games\3");
    let from = root(1);
    let list = done(
        &file,
        Intent::Relocate {
            from,
            to: to.clone(),
            at: 9,
        },
    )?
    .list;
    assert_eq!(roots(&list), [to, root(2)]);
    assert!(list.entries().first().is_some_and(super::Entry::pinned));
    Ok(())
}

#[test]
fn the_oldest_unpinned_row_makes_room_and_a_list_of_pins_takes_no_more() -> Outcome {
    let (_folder, file) = scratch("limit")?;
    for number in 0..MAX_ENTRIES {
        touch(&file, number)?;
    }
    pin(&file, 0)?;
    let stored = touch(&file, 100)?;
    assert!(!stored.full);
    assert_eq!(stored.list.entries().len(), MAX_ENTRIES);
    assert!(roots(&stored.list).contains(&root(0).as_path()));
    assert!(!roots(&stored.list).contains(&root(1).as_path()));

    for number in (2..MAX_ENTRIES).chain([100]) {
        pin(&file, number)?;
    }
    let before = std::fs::read(&file)?;
    let stored = touch(&file, 101)?;
    assert!(stored.full && !super::FULL.is_empty());
    assert_eq!(stored.list.entries().len(), MAX_ENTRIES);
    assert_eq!(std::fs::read(&file)?, before);
    Ok(())
}

#[test]
fn an_unpinned_row_is_shown_by_its_use_again_and_can_make_room() -> Outcome {
    let (_folder, file) = scratch("unpin")?;
    for number in 0..MAX_ENTRIES {
        touch(&file, number)?;
    }
    pin(&file, 0)?;
    let unpin = Intent::SetPinned {
        root: root(0),
        pinned: false,
    };
    let list = done(&file, unpin)?.list;
    assert!(list.entries().iter().all(|held| !held.pinned()));
    let last = list.shown().last().map(super::Entry::root);
    assert_eq!(last, Some(root(0).as_path()));
    assert_eq!(read(&file), Ok(list));

    let list = touch(&file, 100)?.list;
    assert_eq!(list.entries().len(), MAX_ENTRIES);
    assert!(!roots(&list).contains(&root(0).as_path()));
    Ok(())
}

#[test]
fn a_path_outside_ascii_is_read_back_as_it_was() -> Outcome {
    let (_folder, file) = scratch("unicode")?;
    let held = PathBuf::from("C:\\Juegos\\Mi jard\u{ed}n \u{5ead} \u{1f331}");
    let intent = Intent::Touch {
        root: held.clone(),
        at: 7,
    };
    let list = done(&file, intent)?.list;
    assert_eq!(roots(&list), [held.as_path()]);
    assert_eq!(read(&file), Ok(list));
    let intent = Intent::SetPinned {
        root: held.clone(),
        pinned: true,
    };
    done(&file, intent)?;
    let text = std::fs::read_to_string(&file)?;
    let row = "1\t7\tC:\\Juegos\\Mi jard\u{ed}n \u{5ead} \u{1f331}\n";
    assert_eq!(text, ["frameworks-recent-projects 1\n", row].concat());
    Ok(())
}

#[test]
fn a_file_that_cannot_be_used_is_kept_until_it_is_reset() -> Outcome {
    let (_folder, file) = scratch("broken")?;
    let head = "frameworks-recent-projects 1\n";
    let rows = [
        "2\t1\tC:\\a\n",
        "0\t-1\tC:\\a\n",
        "0\t+1\tC:\\a\n",
        "0\t1\trelative\n",
        "0\t1\tC:\\a\tb\n",
        "0\t1\tC:\\a",
        "\n",
    ];
    let mut broken: Vec<(String, Refused)> = rows
        .map(|row| ([head, row].concat(), Refused::Damaged))
        .into();
    broken.push(("frameworks-recent-projects 2\n".into(), Refused::Version));
    broken.push(("something else\n".into(), Refused::Damaged));
    let long = [head, &"x".repeat(256 * 1024)].concat();
    broken.push((long, Refused::Read(crate::storage::StoreError::TooLarge)));
    for (text, why) in broken {
        std::fs::write(&file, &text)?;
        assert_eq!(read(&file), Err(why), "{:?}", text.get(..60));
        let intent = Intent::Touch {
            root: root(1),
            at: 1,
        };
        assert_eq!(update(&file, &intent, alike), Err(why));
        assert!(why.resettable() && !why.message().is_empty());
        assert_eq!(std::fs::read_to_string(&file)?, text);
    }
    assert_eq!(reset(&file), Ok(None));
    assert_eq!(read(&file), Ok(List::default()));
    Ok(())
}

#[test]
fn a_path_that_no_row_can_hold_is_refused_and_nothing_is_written() -> Outcome {
    let (_folder, file) = scratch("path")?;
    for held in ["relative", "C:\\a\nb", "C:\\a\tb"] {
        let intent = Intent::Touch {
            root: held.into(),
            at: 1,
        };
        assert_eq!(
            update(&file, &intent, alike),
            Err(Refused::Path),
            "{held:?}"
        );
    }
    assert!(!file.exists());
    Ok(())
}

#[test]
fn a_change_by_another_editor_is_read_again_once_and_then_left_alone() -> Outcome {
    let (_folder, file) = scratch("conflict")?;
    touch(&file, 1)?;
    let other = "frameworks-recent-projects 1\n0\t5\tC:\\Games\\5\n0\t1\tC:\\Games\\1\n";
    // The comparison runs between the reading and the writing.
    let writes = Cell::new(1_u32);
    let intrude = |first: &Path, second: &Path| {
        if writes.get() > 0 {
            writes.set(writes.get() - 1);
            drop(std::fs::write(&file, other));
        }
        alike(first, second)
    };
    let intent = Intent::SetPinned {
        root: root(5),
        pinned: true,
    };
    std::fs::write(&file, "frameworks-recent-projects 1\n0\t5\tC:\\GAMES\\5\n")?;
    let stored = update(&file, &intent, intrude).map_err(Refused::message)?;
    assert_eq!(roots(&stored.list), [root(5), root(1)]);
    assert!(
        stored
            .list
            .entries()
            .first()
            .is_some_and(super::Entry::pinned)
    );
    assert_eq!(read(&file), Ok(stored.list));

    let turn = Cell::new(0_u64);
    let always = |first: &Path, second: &Path| {
        turn.set(turn.get() + 1);
        let row = ["0\t", &turn.get().to_string(), "\tC:\\Games\\7\n"].concat();
        drop(std::fs::write(
            &file,
            ["frameworks-recent-projects 1\n", &row].concat(),
        ));
        alike(first, second) || second == root(5)
    };
    let intent = Intent::Remove { root: root(5) };
    assert_eq!(update(&file, &intent, always), Err(Refused::Conflict));
    assert!(std::fs::read_to_string(&file)?.contains("\t2\tC:\\Games\\7"));
    assert!(!Refused::Conflict.resettable());
    Ok(())
}
