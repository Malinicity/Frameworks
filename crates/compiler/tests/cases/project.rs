//! All the documents of a project as one program.

use super::support::{Fixture, Made, Outcome, port};
use compiler::{Generated, Input, Origin, Reason, Refusals, compile};
use visual::authoring::{Authoring, Refactor};
use visual::graph::{Builtin, DataType, Kind, Literal, Pin, Service, SymbolId};
use visual::semantic::Settings;

/// A document with one free function and the library `name`.
fn part(document: u128, name: Option<&str>) -> Made<Fixture> {
    let mut fixture = Fixture::new(document)?;
    fixture.function("work", Vec::new(), Vec::new())?;
    configure(&mut fixture, name, false)?;
    Ok(fixture)
}

fn configure(fixture: &mut Fixture, name: Option<&str>, excluded: bool) -> Outcome {
    let settings = Settings {
        library: name.map(Box::from),
        excluded,
        ..Settings::default()
    };
    if fixture.authoring.symbols().settings != settings {
        fixture.commit(&Refactor::Configure(settings))?;
    }
    Ok(())
}

fn built(parts: &[&Fixture]) -> Result<Generated, Refusals> {
    let documents = parts.iter().map(|part| &part.authoring);
    compile(&Input::project(documents)?)
}

/// Import `class` of `from`.
fn import(fixture: &mut Fixture, from: &Authoring, class: SymbolId, name: &str) -> Outcome {
    fixture.declare(&Refactor::Import {
        document: from.id(),
        symbol: class,
        name: name.into(),
    })?;
    Ok(())
}

fn exported(generated: &Generated) -> Vec<String> {
    let facade = generated
        .files
        .iter()
        .find(|file| file.path == "src/facade.rs");
    let lines = facade.into_iter().flat_map(|file| file.text.lines());
    let named = lines.filter(|line| line.starts_with("#[class("));
    named.map(String::from).collect()
}

#[test]
fn every_document_shows_its_functions_whatever_the_order() -> Outcome {
    let (one, two) = (part(1, None)?, part(2, Some("Combat"))?);
    let mut quiet = Fixture::new(3)?;
    quiet.class("Shield")?;
    let first = built(&[&one, &two, &quiet])?;
    let again = built(&[&quiet, &two, &one])?;
    assert_eq!(first.identity(), again.identity());
    assert_eq!(first.documents, [1, 2, 3]);
    assert_eq!(
        exported(&first),
        [
            "#[class(init, base=RefCounted)]",
            "#[class(init, base=RefCounted, rename=Combat)]",
        ],
        "a document with nothing to show has no class for it"
    );
    Ok(())
}

#[test]
fn documents_that_refer_to_each_other_build_together() -> Outcome {
    let mut one = Fixture::new(1)?;
    let hero = one.class("Hero")?;
    let mut two = Fixture::new(2)?;
    let villain = two.class("Villain")?;
    let mut three = Fixture::new(3)?;
    let judge = three.class("Judge")?;
    import(&mut two, &one.authoring, hero, "Hero")?;
    import(&mut three, &two.authoring, villain, "Villain")?;
    import(&mut one, &three.authoring, judge, "Judge")?;
    let built = built(&[&one, &two, &three])?;
    let classes = built
        .files
        .iter()
        .find(|file| file.path == "src/classes.rs");
    let classes = classes.ok_or("no classes")?;
    for name in ["Hero", "Villain", "Judge"] {
        assert!(classes.text.contains(name), "{name}");
    }
    let alone = Input::project([&one.authoring, &two.authoring]);
    assert_eq!(
        alone
            .err()
            .and_then(|told| told.all().first().map(|found| found.reason)),
        Some(Reason::MissingDocument)
    );
    Ok(())
}

#[test]
fn an_excluded_document_is_left_out_unless_another_needs_it() -> Outcome {
    let one = part(1, Some("First"))?;
    let mut two = part(2, Some("Second"))?;
    let class = two.class("Villain")?;
    configure(&mut two, Some("Second"), true)?;
    assert_eq!(built(&[&one, &two])?.documents, [1]);
    let mut needs = part(3, Some("Third"))?;
    import(&mut needs, &two.authoring, class, "Villain")?;
    let told = built(&[&one, &two, &needs]).err().ok_or("admitted")?;
    let refused = told.all().first().ok_or("nothing was said")?.clone();
    assert_eq!(refused.reason, Reason::ExcludedDocument);
    assert_eq!(refused.origin.map(|at| at.document()), Some(3));
    Ok(())
}

#[test]
fn two_of_one_name_or_one_identity_are_refused_with_both_places() -> Outcome {
    let refused = built(&[&part(1, None)?, &part(2, None)?]);
    let told = refused.err().ok_or("admitted")?;
    let refused = told.all().first().ok_or("nothing was said")?.clone();
    let places = [refused.origin, refused.others.first().cloned()];
    let places = places.map(|held| held.as_ref().map(Origin::document));
    assert_eq!(places, [Some(2), Some(1)]);
    let refused = built(&[&part(7, Some("First"))?, &part(7, Some("Second"))?]);
    assert_eq!(
        refused
            .err()
            .and_then(|told| told.all().first().map(|found| found.reason)),
        Some(Reason::RepeatedDocument)
    );
    Ok(())
}

#[test]
fn a_function_that_cannot_be_a_tool_is_left_out_with_the_reason() -> Outcome {
    let mut fixture = Fixture::new(0x71)?;
    let settings = Settings {
        library: Some("Tidy".into()),
        tool: true,
        ..Settings::default()
    };
    fixture.commit(&Refactor::Configure(settings))?;
    let runs = fixture.function(
        "sweep",
        vec![port("all", Literal::Boolean(true))],
        Vec::new(),
    )?;
    let at = Literal::default_of(DataType::Builtin(Builtin::Vector2));
    let asks = fixture.function("nudge", vec![port("by", at)], Vec::new())?;
    let total = port("total", Literal::Integer(0));
    let mut gives = fixture.function("count", Vec::new(), vec![total])?;
    let ret = fixture.returns(&mut gives)?;
    fixture.connect_in(gives.graph, (gives.entry, Pin::Next), (ret, Pin::Enter))?;
    let result = fixture.port_of(gives.id, false, 0)?;
    let one = fixture.literal_in(gives.graph, Literal::Integer(1))?;
    fixture.connect_in(gives.graph, (one, Pin::Value), (ret, result))?;
    assert_ne!(runs.graph, asks.graph);
    let input = Input::tools([&fixture.authoring]).ok_or("no tools")??;
    let generated = compile(&input)?;
    let offered: Vec<_> = generated
        .offered
        .iter()
        .map(|held| &held.function)
        .collect();
    assert_eq!(offered, ["sweep"]);
    let left: Vec<_> = generated
        .left_out
        .iter()
        .map(|held| (held.class.as_str(), held.function.as_str(), &*held.why))
        .collect();
    let [(_, "nudge", nudge), (class, "count", count)] = left.as_slice() else {
        return Err("not both left out".into());
    };
    assert_eq!(*class, "Tidy");
    assert!(nudge.starts_with("its parameter `by` is a "), "{nudge}");
    assert_eq!(*count, "it gives a result, and a tool gives none");
    Ok(())
}

#[test]
fn an_unnamed_library_of_tools_does_not_take_the_name_of_the_games() -> Outcome {
    let mut fixture = Fixture::new(0x72)?;
    let settings = Settings {
        tool: true,
        ..Settings::default()
    };
    fixture.commit(&Refactor::Configure(settings))?;
    fixture.function("sweep", Vec::new(), Vec::new())?;
    let input = Input::tools([&fixture.authoring]).ok_or("no tools")??;
    let generated = compile(&input)?;
    let offered: Vec<_> = generated.offered.iter().collect();
    let [only] = offered.as_slice() else {
        return Err("not one tool".into());
    };
    assert_eq!(only.class, "ToolFunctions");
    Ok(())
}

#[test]
fn a_tool_that_only_moves_a_file_imports_nothing_it_does_not_name() -> Outcome {
    let mut fixture = Fixture::new(0x70)?;
    let settings = Settings {
        library: Some("Tidy".into()),
        tool: true,
        ..Settings::default()
    };
    fixture.commit(&Refactor::Configure(settings))?;
    let function = fixture.function("rename", Vec::new(), Vec::new())?;
    let graph = function.graph;
    let rename = fixture.place_in(graph, Kind::Service(Service::Rename, None))?;
    let held = fixture.authoring.session(graph).ok_or("missing graph")?;
    let node = held.graph().node(rename).ok_or("missing node")?;
    let paths: Vec<Pin> = node.inputs().iter().skip(1).map(|spec| spec.pin).collect();
    for (pin, path) in paths.into_iter().zip(["res://one.tres", "res://two.tres"]) {
        let text = fixture.literal_in(graph, Literal::Text(path.into()))?;
        fixture.connect_in(graph, (text, Pin::Value), (rename, pin))?;
    }
    fixture.connect_in(graph, (function.entry, Pin::Next), (rename, Pin::Enter))?;
    let input = Input::tools([&fixture.authoring]).ok_or("no tools")??;
    let generated = compile(&input)?;
    let mut files = generated.files.iter();
    let file = files.find(|file| file.path == "src/functions.rs");
    let text = &file.ok_or("functions.rs was not generated")?.text;
    assert!(text.contains("crate::plan::plan_rename"), "{text}");
    assert!(!text.contains("use crate::support;"), "{text}");
    Ok(())
}
