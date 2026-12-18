//! A function through the whole pipeline: source and the map that explains it.

use super::support::{Fixture, Outcome, port};
use compiler::{Input, Origin, compile};
use visual::graph::{Kind, Literal, Pin};

#[test]
fn a_sum_is_checked_and_its_fault_site_leads_back_to_the_node() -> Outcome {
    let mut fixture = Fixture::new(7)?;
    let mut sum = fixture.function(
        "add",
        vec![
            port("a", Literal::Integer(0)),
            port("b", Literal::Integer(0)),
        ],
        vec![port("sum", Literal::Integer(0))],
    )?;
    let ret = fixture.returns(&mut sum)?;
    let add = fixture.place_in(sum.graph, Kind::AddInteger)?;
    let (a, b) = (
        fixture.port_of(sum.id, true, 0)?,
        fixture.port_of(sum.id, true, 1)?,
    );
    let result = fixture.port_of(sum.id, false, 0)?;
    fixture.connect_in(sum.graph, (sum.entry, a), (add, Pin::Left))?;
    fixture.connect_in(sum.graph, (sum.entry, b), (add, Pin::Right))?;
    fixture.connect_in(sum.graph, (add, Pin::Result), (ret, result))?;
    fixture.connect_in(sum.graph, (sum.entry, Pin::Next), (ret, Pin::Enter))?;
    let input = Input::capture(&fixture.authoring, |_| None)?;
    let generated = compile(&input)?;

    let functions = generated
        .files
        .iter()
        .position(|file| file.path == "src/functions.rs");
    let index = functions.ok_or("functions.rs was not generated")?;
    let text = &generated.files.get(index).ok_or("missing file")?.text;
    let call = text.find("support::add(").ok_or("the sum is not checked")?;
    let site = generated
        .map
        .at(u32::try_from(index)?, u32::try_from(call)?);
    let origin = generated
        .map
        .origin(site.ok_or("the call has no site")?.number());
    match origin {
        Some(Origin::Node { node, .. }) if *node == add => Ok(()),
        _ => Err("the call does not lead to the node".into()),
    }
}

#[test]
fn the_behaviour_corpus_compiles_to_every_generated_file() -> Outcome {
    let authoring = super::corpus::document()?;
    let input = Input::capture(&authoring, |_| None)?;
    let generated = compile(&input)?;
    let paths: Vec<&str> = generated
        .files
        .iter()
        .map(|file| file.path.as_str())
        .collect();
    assert!(paths.contains(&"src/facade.rs") && paths.contains(&"Cargo.toml"));
    Ok(())
}

#[test]
fn the_same_documents_always_give_the_same_source_and_the_same_map() -> Outcome {
    // Two separately built documents with the same content, so nothing is
    // shared between the two compilations but the algorithm.
    let first = compile(&Input::capture(&super::corpus::document()?, |_| None)?)?;
    let second = compile(&Input::capture(&super::corpus::document()?, |_| None)?)?;
    let texts = |generated: &compiler::Generated| -> Vec<(String, String)> {
        let each = |file: &compiler::SourceFile| (file.path.clone(), file.text.clone());
        generated.files.iter().map(each).collect()
    };
    assert_eq!(texts(&first), texts(&second));
    assert_eq!(first.map.sites.len(), second.map.sites.len());
    for site in 0..u32::try_from(first.map.sites.len())? {
        assert_eq!(first.map.origin(site), second.map.origin(site));
    }
    Ok(())
}

/// The text of the function of the corpus whose name starts with `prefix`.
fn function_text(prefix: &str) -> Result<String, Box<dyn std::error::Error>> {
    let authoring = super::corpus::document()?;
    let generated = compile(&Input::capture(&authoring, |_| None)?)?;
    let file = generated
        .files
        .iter()
        .find(|file| file.path == "src/functions.rs")
        .ok_or("functions.rs was not generated")?;
    let marker = ["pub fn ", prefix, "_"].concat();
    let from = file.text.find(&marker).ok_or("no such function")?;
    let rest = file.text.get(from..).ok_or("cut short")?;
    let end = rest.find("\n}\n").ok_or("function does not end")?;
    Ok(rest.get(..end).ok_or("cut short")?.to_string())
}

#[test]
fn a_loop_that_asks_a_constant_set_never_builds_it() -> Outcome {
    let text = function_text("sum_to_million")?;
    assert!(!text.contains("OrderedSet"), "the set is built: {text}");
    assert!(text.contains("[1000000_i64].contains(&"), "{text}");
    Ok(())
}

#[test]
fn a_function_that_can_start_nothing_has_no_activation_to_count() -> Outcome {
    assert!(!function_text("poly")?.contains("support::enter"));
    assert!(function_text("twice")?.contains("support::enter"));
    assert!(function_text("forever")?.contains("support::enter"));
    Ok(())
}

#[test]
fn a_node_with_two_outputs_is_worked_out_once_per_arrival_however_many_are_read() -> Outcome {
    let text = function_text("lookup")?;
    assert_eq!(text.matches("list_get(").count(), 1, "{text}");
    Ok(())
}

#[test]
fn nothing_a_node_produced_is_unsafe_and_the_two_unsafe_places_are_named() -> Outcome {
    let authoring = super::corpus::document()?;
    let generated = compile(&Input::capture(&authoring, |_| None)?)?;
    for file in &generated.files {
        let has = file.text.contains("unsafe");
        let allowed = matches!(file.path.as_str(), "src/native.rs" | "src/lib.rs");
        assert!(allowed || !has, "unsafe in {}", file.path);
    }
    let lib = generated
        .files
        .iter()
        .find(|file| file.path == "src/lib.rs")
        .ok_or("no lib.rs")?;
    assert!(lib.text.contains("#![deny(unsafe_code)]"));
    Ok(())
}

/// The generated crate is built under its own strict policy, and the only
/// lint it relaxes is `unsafe_code`, on the module that holds the engine
/// boundary (canon 3.1: causes are fixed, lints are not altered).
#[test]
fn the_generated_crate_is_built_with_warnings_denied_and_relaxes_no_lint() -> Outcome {
    let authoring = super::corpus::document()?;
    let generated = compile(&Input::capture(&authoring, |_| None)?)?;
    for file in &generated.files {
        let relaxed: Vec<_> = file
            .text
            .lines()
            .filter(|line| line.contains("allow(") && !line.contains("allow(unsafe_code)"))
            .collect();
        assert!(relaxed.is_empty(), "{} relaxes {relaxed:?}", file.path);
    }
    let manifest = generated
        .files
        .iter()
        .find(|file| file.path == "Cargo.toml")
        .ok_or("no manifest")?;
    assert!(manifest.text.contains("[lints.rust]\nwarnings = \"deny\""));
    Ok(())
}

/// Where a node sits on the canvas is for the author's eyes: what the
/// compiler makes of a document, and the map that explains it, cannot depend
/// on it.
#[test]
fn moving_every_node_changes_nothing_the_compiler_produces() -> Outcome {
    use visual::graph::Position;

    let mut authoring = super::corpus::document()?;
    let before = compile(&Input::capture(&authoring, |_| None)?)?;
    let graphs: Vec<_> = authoring.graphs().map(|(id, _)| id).collect();
    let mut moved = 0;
    for graph in graphs {
        let session = authoring
            .session(graph)
            .ok_or("a graph without a session")?;
        let revision = session.revision();
        let moves: Vec<_> = session
            .graph()
            .nodes()
            .enumerate()
            .map(|(index, node)| {
                let at = i32::try_from(index).map_or(0, |held| held.wrapping_mul(97));
                (node.id(), Position::new(-at, at.wrapping_add(13)))
            })
            .collect();
        moved += moves.len();
        if !moves.is_empty() {
            authoring
                .edit(graph)
                .move_nodes(revision, moves)
                .map_err(|error| error.message())?;
        }
    }
    assert!(moved > 100, "the corpus is large enough to mean something");
    let after = compile(&Input::capture(&authoring, |_| None)?)?;
    assert_eq!(before.files, after.files);
    assert_eq!(before.map, after.map);
    Ok(())
}

#[test]
fn a_list_grown_in_a_loop_is_pushed_where_it_lives_and_not_moved_around_it() -> Outcome {
    let text = function_text("fill")?;
    assert!(text.contains(".push("), "{text}");
    assert!(!text.contains("list_append("), "{text}");
    Ok(())
}

#[test]
fn a_value_that_is_assigned_is_not_wrapped_in_parentheses_rustc_warns_about() -> Outcome {
    for name in ["guarded", "lenient", "strict"] {
        let text = function_text(name)?;
        for line in text.lines() {
            let wrapped = line
                .split_once(" = (")
                .is_some_and(|(_, rest)| rest.ends_with(");") && !rest.contains(','));
            assert!(!wrapped, "{name}: {line}\n{text}");
        }
    }
    Ok(())
}
