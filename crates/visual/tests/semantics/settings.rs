//! What a document states about itself as part of a project.

use crate::support::{Fixture, Made, Outcome};
use visual::authoring::{Code, Refactor};
use visual::document::{DocumentData, Proposal, Side, Subject, decode, encode};
use visual::graph::{Kind, Position, Service};
use visual::semantic::{Mark, Settings};

fn stated(base: &DocumentData, library: Option<&str>, excluded: bool) -> DocumentData {
    let mut data = base.clone();
    data.symbols.settings = Settings {
        library: library.map(Box::from),
        excluded,
        ..Settings::default()
    };
    data
}

#[test]
fn the_settings_are_kept_and_undone_like_any_other_change() -> Outcome {
    let mut fixture = Fixture::new()?;
    let schema = fixture.snapshot()?.schema();
    let settings = Settings {
        library: Some("Combat".into()),
        tool: true,
        excluded: true,
        ..Settings::default()
    };
    fixture.plan_commit(&Refactor::Configure(settings.clone()))?;
    assert!(
        fixture
            .plan(&Refactor::Configure(settings.clone()))
            .is_err()
    );
    let data = fixture.snapshot()?;
    assert!(data.schema() > schema, "an older reader would lose them");
    assert_eq!(fixture.reopened()?, data);
    assert_eq!(fixture.authoring.symbols().settings, settings);
    fixture.undo()?;
    assert!(fixture.authoring.symbols().settings.is_default());
    let wrong = Settings {
        library: Some("no name".into()),
        ..Settings::default()
    };
    assert!(fixture.plan(&Refactor::Configure(wrong)).is_err());
    Ok(())
}

fn text(data: &DocumentData) -> Made<String> {
    Ok(encode(data).map_err(|error| error.problem.message())?)
}

#[test]
fn each_setting_is_read_once_and_before_the_declarations() -> Outcome {
    let base = Fixture::new()?.snapshot()?;
    let text = text(&stated(&base, Some("Combat"), true))?;
    let line = "library \"Combat\"\nexcluded\n";
    let tool = text.replacen(line, "library \"Combat\"\ntool\nexcluded\n", 1);
    let held = decode(&tool).map_err(|error| error.problem.message())?;
    assert!(held.symbols.settings.tool);
    assert_eq!(text.matches(line).count(), 1);
    assert!(decode(&text).is_ok());
    for other in [
        "library \"Combat\"\nlibrary \"Combat\"\n",
        "excluded\nexcluded\n",
        "excluded\nlibrary \"Combat\"\n",
        "excluded\ntool\n",
        "tool\ntool\n",
        "library \"a b\"\n",
        "library Combat\n",
        "excluded yes\n",
    ] {
        assert!(decode(&text.replacen(line, other, 1)).is_err(), "{other}");
    }
    Ok(())
}

#[test]
fn what_works_in_the_editor_belongs_to_a_document_of_tools() -> Outcome {
    let mut fixture = Fixture::new()?;
    let body = fixture.plan_commit(&Refactor::CreateFunction)?;
    let body = body.graph.ok_or("no body")?;
    let rename = Kind::Service(Service::Rename, None);
    fixture.place_in(body, rename, 0)?;
    let told = |fixture: &Fixture| {
        let found = fixture.authoring.diagnostics();
        found.iter().any(|held| held.code == Code::EditorOnly)
    };
    assert!(told(&fixture));
    fixture.plan_commit(&Refactor::Configure(Settings {
        tool: true,
        ..Settings::default()
    }))?;
    assert!(!told(&fixture));
    Ok(())
}

#[test]
fn two_names_for_one_library_need_a_decision() -> Outcome {
    let base = Fixture::new()?.snapshot()?;
    let ours = stated(&base, Some("Combat"), false);
    let theirs = stated(&base, Some("Fighting"), false);
    let merge = |local: &DocumentData, external: &DocumentData| {
        Proposal::new(&base, local, external).map_err(|error| error.message())
    };
    let proposal = merge(&base, &theirs)?;
    let merged = proposal.resolve(&[]).map_err(|error| error.message())?;
    assert_eq!(merged.symbols.settings, theirs.symbols.settings);
    let proposal = merge(&ours, &theirs)?;
    let subjects: Vec<Subject> = proposal
        .conflicts()
        .iter()
        .map(|held| held.subject)
        .collect();
    assert_eq!(subjects, [Subject::Settings]);
    let merged = proposal.resolve(&[Side::Local]);
    let merged = merged.map_err(|error| error.message())?;
    assert_eq!(merged.symbols.settings, ours.symbols.settings);
    Ok(())
}

#[test]
fn bookmarks_come_back_and_follow_their_node_through_a_merge() -> Outcome {
    let mut fixture = Fixture::new()?;
    let base = fixture.snapshot()?;
    let graph = base.graphs.first().ok_or("no graph")?.id;
    fixture.place(Kind::Print)?;
    let ours = fixture.snapshot()?;
    let mut fixture = Fixture::new()?;
    fixture.place(Kind::Delay)?;
    let mark = |node, name: &str| Mark {
        name: name.into(),
        graph,
        node,
        at: Position::new(-40, 12),
    };
    let marks = Vec::from([mark(Some(0), "Where it waits"), mark(None, "Here")]);
    fixture.plan_commit(&Refactor::Configure(Settings {
        marks: marks.clone(),
        ..Settings::default()
    }))?;
    let theirs = fixture.snapshot()?;
    assert_eq!(theirs.symbols.settings.marks, marks);
    assert_eq!(fixture.reopened()?, theirs);
    let proposal = Proposal::new(&base, &ours, &theirs).map_err(|error| error.message())?;
    let merged = proposal.resolve(&[]).map_err(|error| error.message())?;
    let nodes = merged.graphs.iter().flat_map(|graph| &graph.data.nodes);
    let delay = nodes
        .filter(|node| node.kind == Kind::Delay)
        .map(|node| node.id);
    let delay: Vec<usize> = delay.collect();
    let held = merged.symbols.settings.marks.first().ok_or("no mark")?;
    assert_eq!(delay, held.node.into_iter().collect::<Vec<_>>());
    assert_ne!(held.node, Some(0));
    Ok(())
}
