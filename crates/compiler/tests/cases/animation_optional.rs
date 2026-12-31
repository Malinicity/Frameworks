//! A state a machine may be without: an instance whose player lacks its clip
//! has the tree without it, the transitions that touch it and its marks.

use super::{compiled, edit, machine, position};
use crate::support::{Fixture, Made, Outcome};
use visual::semantic::{AnimationEdit, PartId};

fn classes(fixture: &Fixture) -> Made<String> {
    let generated = compiled(fixture)?;
    let mut files = generated.files.into_iter();
    let found = files.find(|file| file.path == "src/classes.rs");
    Ok(found.ok_or("no classes.rs")?.text)
}

#[test]
fn an_optional_state_is_left_out_where_its_clip_is_not() -> Outcome {
    let mut fixture = Fixture::new(0xa9)?;
    let held = machine(&mut fixture)?;
    let optional = |state| AnimationEdit::SetOptional {
        state,
        optional: true,
    };
    assert!(edit(&mut fixture, held.id, optional(PartId(1))).is_err());
    edit(&mut fixture, held.id, optional(held.run))?;
    fixture.signal(held.class, "stepped", Vec::new())?;
    let notify = AnimationEdit::AddNotify {
        part: held.run,
        clip: "run".into(),
        name: "stepped".into(),
    };
    edit(&mut fixture, held.id, notify)?;
    let classes = classes(&fixture)?;

    let has = ["has_s", &held.run.0.to_string()].concat();
    let told = "no clip run of the state Run";
    assert!(!classes.contains(told), "{classes}");
    let read = ["let ", &has, " = player.has_animation(\"run\");"];
    let guard = ["if ", &has, " {"].concat();
    let rest = &classes[position(&classes, &read.concat())?..];
    // The node, both transitions that lead to it and its copy are guarded.
    let node = position(rest, "machine.add_node(\"Run\"")?;
    assert!(position(rest, &guard)? < node, "{classes}");
    let join = "machine.add_transition(\"Idle\", \"Run\", &held);";
    let at = position(rest, join)?;
    let before = &rest[..at];
    let opened = before
        .rfind(&guard)
        .ok_or("the transition is not guarded")?;
    assert!(!before[opened..].contains("machine.add_node("), "{classes}");
    // The guard of the copy of its marked clip comes before the copy.
    assert!(position(rest, &guard)? < position(rest, "player.get_animation(\"run\") else")?);
    position(&classes, "current_position\")).is_nil()")?;
    // What is not optional is as strict as before.
    position(&classes, "no clip walk of the state Walk")?;
    Ok(())
}
