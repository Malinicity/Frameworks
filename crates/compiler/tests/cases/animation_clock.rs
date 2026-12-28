//! A machine of the physics step: what is generated for it, in what order, and
//! that the document keeps which step moves it.

use super::{compiled, edit, machine, position};
use crate::support::{Fixture, Outcome};
use visual::authoring::Authoring;
use visual::document::{SCHEMA_VERSION, decode, encode};
use visual::semantic::{AnimationEdit, Clock};

fn classes(fixture: &Fixture) -> crate::support::Made<String> {
    let generated = compiled(fixture)?;
    let mut files = generated.files.into_iter();
    let found = files.find(|file| file.path == "src/classes.rs");
    Ok(found.ok_or("no classes.rs")?.text)
}

#[test]
fn a_machine_of_the_physics_step_is_advanced_by_hand_between_its_writes_and_reads() -> Outcome {
    let mut fixture = Fixture::new(0xab)?;
    let held = machine(&mut fixture)?;
    let notify = AnimationEdit::AddNotify {
        part: held.walk,
        clip: "walk".into(),
        name: "stepped".into(),
    };
    edit(&mut fixture, held.id, notify)?;
    fixture.signal(held.class, "stepped", Vec::new())?;

    // The idle step is what a machine takes unless it is told otherwise.
    let idle = classes(&fixture)?;
    position(&idle, "fn process(")?;
    assert!(!idle.contains("MANUAL"), "{idle}");
    assert!(!idle.contains("tree.advance("), "{idle}");
    assert!(!idle.contains("fn physics_process("), "{idle}");

    edit(
        &mut fixture,
        held.id,
        AnimationEdit::SetClock(Clock::Physics),
    )?;
    let made = classes(&fixture)?;
    position(&made, "AnimationCallbackModeProcess::MANUAL")?;
    position(&made, "set_physics_process(true)")?;
    assert!(!made.contains("fn process("), "{made}");
    assert!(!made.contains("set_process(true)"), "{made}");
    let step = made.get(position(&made, "fn physics_process(")?..);
    let step = step.ok_or("no step")?;
    let written = position(step, "tree.set(name")?;
    let advanced = position(step, "tree.advance(p1)")?;
    let read = position(step, "kept.get_meta")?;
    let told = position(step, "emit_signal")?;
    assert!(
        written < advanced && advanced < read && read < told,
        "{step}"
    );
    Ok(())
}

#[test]
fn a_document_keeps_the_step_of_its_machine() -> Outcome {
    let mut fixture = Fixture::new(0xac)?;
    let held = machine(&mut fixture)?;
    for clock in [Clock::Physics, Clock::Idle] {
        edit(&mut fixture, held.id, AnimationEdit::SetClock(clock))?;
        let data = fixture.authoring.snapshot().map_err(|_| "no snapshot")?;
        // An editor that does not know the record does not open the document.
        assert_eq!(data.schema() == SCHEMA_VERSION, clock == Clock::Physics);
        let text = encode(&data).map_err(|error| error.problem.message())?;
        assert_eq!(text.contains("clock physics"), clock == Clock::Physics);
        let data = decode(&text).map_err(|error| error.problem.message())?;
        let opened = Authoring::restore(&data).map_err(|_| "it did not open")?;
        let content = opened.symbols().content(held.id);
        let kept = content.and_then(|content| content.animation());
        assert_eq!(kept.map(|machine| machine.clock), Some(clock));
    }
    Ok(())
}
