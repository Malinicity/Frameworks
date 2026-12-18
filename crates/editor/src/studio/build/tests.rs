use super::{Finished, Msg, Product, Progress, Target};
use crate::studio::{DockTab, Message, Studio};
use builder::{Generation, Profile};
use visual::graph::GraphError;

#[test]
fn a_document_the_compiler_refuses_says_where_and_leads_to_the_node() -> Result<(), GraphError> {
    let mut studio = Studio::new()?;
    assert_eq!(
        studio.build.label(studio.workspace.build_stamp()),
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
        assert!(matches!(line.target, Some(Target::Node { .. })));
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

fn finished_with_a_library() -> Finished {
    Finished {
        product: Some(Product {
            generation: Generation {
                number: 1,
                library: std::path::PathBuf::from("no-such-folder/frameworks_game_1.dll"),
            },
            crate_dir: std::path::PathBuf::new(),
            generated: std::sync::Arc::new(compiler::Generated {
                files: Vec::new(),
                map: compiler::Map::default(),
                warnings: Vec::new(),
            }),
            profile: Profile::Debug,
        }),
        lines: Vec::new(),
        canceled: false,
    }
}

/// A studio that is waiting for the build with token 1 that Run asked for.
fn waiting() -> Result<Studio, GraphError> {
    let mut studio = Studio::new()?;
    studio.build.token = 1;
    studio.build.progress = Progress::Building;
    studio.build.stamp = studio.workspace.build_stamp();
    studio.run.start_waiting();
    Ok(studio)
}

#[test]
fn a_build_of_a_document_that_changed_is_not_kept_or_run() -> Result<(), GraphError> {
    let mut studio = waiting()?;
    studio.build.stamp = studio.build.stamp.wrapping_add(1);
    drop(studio.update(Message::Build(Msg::Done(
        1,
        Box::new(finished_with_a_library()),
    ))));
    assert_eq!(studio.build.progress, Progress::Superseded);
    assert!(studio.build.product.is_none(), "the old result was kept");
    assert!(!studio.run.waiting(), "Run went on with an old build");
    assert!(studio.status.contains("changed while it was building"));
    Ok(())
}

#[test]
fn a_document_edited_and_restored_is_not_the_one_a_build_was_asked_for() -> Result<(), GraphError> {
    let mut studio = waiting()?;
    let asked = studio.build.stamp;
    let revision = studio.session().revision();
    let node = studio
        .session()
        .graph()
        .nodes()
        .next()
        .map(|node| node.id())
        .ok_or(GraphError::MissingNode)?;
    let editing = studio.workspace.edit()?;
    editing.apply(revision, visual::graph::Edit::Delete(node))?;
    let edited = studio.session().revision();
    studio.workspace.undo(edited)?;
    // The content is the one the build was asked for and the stamp is not: a
    // result is accepted for the request that is current, never for one whose
    // content happens to match.
    assert_ne!(studio.workspace.build_stamp(), asked);
    drop(studio.update(Message::Build(Msg::Done(
        1,
        Box::new(finished_with_a_library()),
    ))));
    assert_eq!(studio.build.progress, Progress::Superseded);
    assert!(studio.build.product.is_none(), "the old result was kept");
    Ok(())
}

#[test]
fn a_document_closed_and_opened_again_is_not_the_one_a_build_was_asked_for()
-> Result<(), GraphError> {
    let mut studio = waiting()?;
    studio.workspace.create()?;
    let asked = studio.workspace.build_stamp();
    studio.build.stamp = asked;
    let first = studio.workspace.active.document();
    studio.workspace.remove(first)?;
    studio.workspace.create()?;
    // Two empty documents: the same content, and not the same document.
    assert_ne!(studio.workspace.build_stamp(), asked);
    drop(studio.update(Message::Build(Msg::Done(
        1,
        Box::new(finished_with_a_library()),
    ))));
    assert_eq!(studio.build.progress, Progress::Superseded);
    assert!(studio.build.product.is_none(), "the old result was kept");
    Ok(())
}

#[test]
fn a_library_that_cannot_be_verified_is_never_activated() -> Result<(), GraphError> {
    let mut studio = waiting()?;
    drop(studio.update(Message::Build(Msg::Done(
        1,
        Box::new(finished_with_a_library()),
    ))));
    assert_eq!(studio.build.progress, Progress::Failed);
    assert!(studio.build.product.is_none());
    assert!(!studio.run.waiting());
    assert!(
        !studio.build.lines.is_empty(),
        "the failure was not reported"
    );
    Ok(())
}

#[test]
fn compile_is_not_taken_while_a_build_is_running() -> Result<(), GraphError> {
    let mut studio = waiting()?;
    drop(studio.update(Message::Build(Msg::Compile)));
    assert_eq!(studio.build.progress, Progress::Building);
    assert!(studio.status.contains("build is running"));
    Ok(())
}

#[test]
fn a_build_without_the_engine_that_was_chosen_says_so_and_starts_nothing() -> Result<(), GraphError>
{
    let mut studio = Studio::new()?;
    studio.workspace.create()?;
    studio.prefs.engine = Some(std::path::PathBuf::from(
        r"C:\frameworks-no-such-folder\godot.exe",
    ));
    drop(studio.build_front());
    assert_eq!(studio.build.progress, Progress::Failed);
    assert!(!studio.build.building());
    let first = studio.build.lines.first().map(|line| line.text.as_str());
    assert!(
        first.is_some_and(|text| text.contains("chosen in Settings")),
        "{first:?}"
    );
    Ok(())
}
