//! The World Capacity of Project Settings and of the machine interface.

use super::{Outcome, SETTINGS, form, held, opened, say, send, working};
use crate::studio::files::{Action, FileCommand};
use crate::studio::project_settings::machine::change_settings;
use crate::studio::project_settings::{Asked, Kept, Msg, shown_settings};
use builder::Writer;
use compiler::WorldLimit;
use std::path::Path;
use std::sync::atomic::AtomicBool;

#[test]
fn a_capacity_is_written_read_back_and_left_to_the_core_again() -> Outcome {
    let (mut studio, dir) = opened("capacity", SETTINGS)?;
    assert_eq!(form(&studio)?.limit(WorldLimit::Entities), "");
    assert!(form(&studio)?.capacity_summary().contains("256 entities"));
    say(
        &mut studio,
        Msg::Limit(WorldLimit::Entities, " 512 ".into()),
    );
    assert!(form(&studio)?.capacity_summary().contains("512 entities"));
    send(&mut studio, Action::Submit);
    let section = "\r\n[frameworks]\r\n\r\ngas/limits/entities=512\r\n";
    let written = [SETTINGS, section].concat();
    assert_eq!(held(&dir)?, written);

    send(&mut studio, Action::Command(FileCommand::ProjectSettings));
    assert_eq!(form(&studio)?.limit(WorldLimit::Entities), "512");
    say(&mut studio, Msg::Limit(WorldLimit::Entities, String::new()));
    send(&mut studio, Action::Submit);
    assert_eq!(held(&dir)?, [SETTINGS, "\r\n[frameworks]\r\n\r\n"].concat());
    Ok(())
}

#[test]
fn a_value_outside_the_range_is_refused_and_nothing_is_written() -> Outcome {
    let (mut studio, dir) = opened("capacity-range", SETTINGS)?;
    for typed in ["0", "65537", "many"] {
        say(&mut studio, Msg::Limit(WorldLimit::Entities, typed.into()));
        send(&mut studio, Action::Submit);
        let why = "gas/limits/entities must be a whole number from 1 to 65536";
        assert_eq!(form(&studio)?.error(), Some(why), "{typed}");
        assert_eq!(held(&dir)?, SETTINGS);
    }
    Ok(())
}

/// What a file says that is not a capacity is shown, so that it can be put
/// right, and does not stop saving the rest.
#[test]
fn a_broken_value_is_shown_and_can_be_put_right() -> Outcome {
    let broken = [SETTINGS, "\r\n[frameworks]\r\n\r\ngas/limits/tags=0\r\n"].concat();
    let (mut studio, dir) = opened("capacity-broken", &broken)?;
    assert_eq!(form(&studio)?.limit(WorldLimit::Tags), "0");
    assert!(
        form(&studio)?
            .capacity_summary()
            .contains("gas/limits/tags")
    );
    say(&mut studio, Msg::Limit(WorldLimit::Tags, "64".into()));
    send(&mut studio, Action::Submit);
    assert_eq!(held(&dir)?, broken.replacen("tags=0", "tags=64", 1));
    Ok(())
}

#[test]
fn the_machine_change_writes_capacities_and_refuses_one_out_of_range() -> Outcome {
    let (_studio, dir) = working("capacity-machine", SETTINGS)?;
    let cancel = AtomicBool::new(false);
    let writer = Writer {
        engine: None,
        scratch: Path::new(""),
        cancel: &cancel,
    };
    let none = || Asked {
        name: None,
        main_scene: None,
        input: None,
        layers: Vec::new(),
        display: Vec::new(),
        application: Vec::new(),
    };
    let base = shown_settings(&dir)?.base;
    let over = [(WorldLimit::Instances, Some(65))];
    let refused = change_settings(&dir, base, none(), &over, &writer, false);
    assert!(matches!(refused, Err(Kept::Refused(_))));
    assert_eq!(held(&dir)?, SETTINGS);
    let asked = [(WorldLimit::Instances, Some(8))];
    let changed = change_settings(&dir, base, none(), &asked, &writer, false);
    assert!(matches!(changed, Ok(true)));
    assert!(held(&dir)?.ends_with("gas/limits/instances=8\r\n"));
    Ok(())
}
