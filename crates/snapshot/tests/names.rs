//! What a saved record calls the things of the content, and how a name it no longer has is
//! followed.

use snapshot::{MAX_NAME, Moved, NameError, Names, Reader, Resolved, SnapshotError, Writer};

#[test]
fn a_name_is_followed_through_the_rows_that_moved_it() {
    let mut names: Names<u8> = Names::default();
    assert!(names.is_empty());
    assert_eq!(names.set(&[("sword", 1), ("axe", 2)]), Ok(()));
    names.set_moved(&[
        ("blade", "edge"),
        ("edge", "sword"),
        ("bow", ""),
        ("round", "about"),
        ("about", "round"),
        // A name the content has means itself, whatever a row says of it.
        ("axe", ""),
    ]);
    assert_eq!(names.resolve("blade"), Resolved::Found(1));
    assert_eq!(names.resolve("axe"), Resolved::Found(2));
    assert_eq!(names.resolve("bow"), Resolved::Removed);
    assert_eq!(names.resolve("staff"), Resolved::Unknown);
    assert_eq!(names.resolve("round"), Resolved::Unknown);
    assert_eq!((names.find("axe"), names.find("blade")), (Some(2), None));
    assert_eq!((names.name(1), names.name(3)), (Some("sword"), None));
    assert_eq!(names.moved_len(), 6);

    let rows = Moved::new(&[("old", "new")]);
    let found = |name: &str| (name == "new").then_some(7);
    assert_eq!(rows.follow("old", found), Resolved::Found(7));
}

#[test]
fn a_name_that_cannot_be_kept_is_refused_and_changes_nothing() {
    let mut names: Names<u8> = Names::default();
    assert_eq!(names.set(&[("sword", 1)]), Ok(()));
    let long = "a".repeat(MAX_NAME + 1);
    for (given, why) in [
        (vec![("", 2)], NameError::Empty),
        (vec![(long.as_str(), 2)], NameError::TooLong),
        (vec![("axe", 2), ("axe", 3)], NameError::Repeated),
        (vec![("axe", 2), ("bow", 2)], NameError::Repeated),
    ] {
        assert_eq!(names.set(&given), Err(why));
    }
    assert_eq!(names.name(1), Some("sword"));
}

#[test]
fn a_record_holds_names_and_refuses_one_that_is_none() -> Result<(), SnapshotError> {
    let mut writer = Writer::new(1, 1);
    writer.name("sword")?;
    writer.name("")?;
    writer.name("")?;
    writer.bytes(&[0xff])?;
    let bytes = writer.finish()?;
    let mut reader = Reader::open(&bytes, 1, 1, 4096)?;
    assert_eq!(reader.name()?, "sword");
    assert_eq!(reader.optional_name()?, None);
    assert_eq!(reader.name(), Err(SnapshotError::Invalid));
    assert_eq!(reader.name(), Err(SnapshotError::Invalid));
    reader.end()
}
