//! Waiting for the thread that writes a change.

use crate::storage::resource_tools::settled;
use crate::storage::tests::Scratch;
use std::fs;
use std::io;
use std::time::{Duration, Instant};

/// Return once `top.tscn` holds the change and the record of the write is gone: the
/// file is put back afterwards, and the folder of that record is read.
pub(super) fn arrived(scratch: &Scratch) -> io::Result<()> {
    let end = Instant::now() + Duration::from_secs(30);
    let state = scratch.file("state");
    while !fs::read_to_string(scratch.file("top.tscn"))?.contains("\"C\"")
        || settled(&state, scratch.path()).is_err()
    {
        assert!(Instant::now() < end, "the write did not arrive");
        std::thread::sleep(Duration::from_millis(1));
    }
    Ok(())
}

use super::{Desk, Field, Msg, Outcome, SceneEdit, Tree};

#[test]
fn a_navigation_region_stages_the_bake_of_its_mesh() -> Outcome {
    let mut desk = Desk::open()?;
    desk.say(Msg::Select(".".into()));
    desk.typed(Field::Class, "NavigationRegion3D");
    desk.typed(Field::Child, "Region");
    desk.say(Msg::Add);
    desk.say(Msg::Select("Region".into()));
    drop(Tree::new(desk.studio.view().as_widget()));
    desk.say(Msg::Bake);
    let asked = SceneEdit::BakeNavigation {
        node: "Region".into(),
        outline: None,
    };
    assert_eq!(desk.state()?.staged.last(), Some(&asked));
    Ok(())
}
