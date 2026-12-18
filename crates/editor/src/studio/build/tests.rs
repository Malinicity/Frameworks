use super::{Msg, Progress, Target};
use crate::studio::{DockTab, Message, Studio};
use visual::graph::GraphError;

#[test]
fn a_document_the_compiler_refuses_says_where_and_leads_to_the_node() -> Result<(), GraphError> {
    let mut studio = Studio::new()?;
    assert_eq!(
        studio.build.label(studio.workspace.revision()),
        "Not compiled"
    );
    drop(studio.update(Message::Build(Msg::Compile)));
    // The sample document keeps its nodes outside any function; the compiler
    // refuses them by name instead of compiling them to nothing.
    assert_eq!(studio.build.progress, Progress::Refused);
    assert_eq!(studio.dock, DockTab::Output);
    assert_eq!(studio.build.lines.len(), 1);
    for line in &studio.build.lines {
        assert!(line.text.contains("FC0014"), "{}", line.text);
        assert!(matches!(line.target, Some(Target::Node(..))));
    }
    assert!(studio.build.generated.is_none());
    Ok(())
}

#[test]
fn the_profile_is_chosen_and_a_build_that_is_not_running_cannot_be_canceled()
-> Result<(), GraphError> {
    let mut studio = Studio::new()?;
    assert_eq!(studio.build.profile_label(), "Debug  ▾");
    drop(studio.update(Message::Build(Msg::Profile)));
    assert_eq!(studio.build.profile_label(), "Release  ▾");
    drop(studio.update(Message::Build(Msg::Cancel)));
    assert!(!studio.build.building());
    Ok(())
}
