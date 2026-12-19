//! A function through the whole pipeline: source and the map that explains it.

use super::support::{Fixture, Outcome, port};
use compiler::{Input, Origin, ReceiverRole, compile};
use visual::authoring::Refactor;
use visual::graph::{DataType, Element, Kind, Literal, Pin};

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
    assert!(paths.contains(&"src/waits.rs"));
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

/// The generated crate denies warnings, so a class has to be exported: that is
/// what keeps the methods nothing calls from being dead code.
#[test]
fn a_class_is_exported_by_the_generated_library() -> Outcome {
    let mut fixture = Fixture::new(11)?;
    let class = fixture.class("Walker")?;
    fixture.method(class, "step", vec![], vec![])?;
    let generated = compile(&Input::capture(&fixture.authoring, |_| None)?)?;
    let lib = generated
        .files
        .iter()
        .find(|file| file.path == "src/lib.rs")
        .ok_or("no lib.rs")?;
    assert!(lib.text.contains("pub use classes::*;"), "{}", lib.text);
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

#[test]
fn a_module_with_nothing_to_show_is_not_re_exported() -> Outcome {
    let empty = Fixture::new(9)?;
    let generated = compile(&Input::capture(&empty.authoring, |_| None)?)?;
    let lib = generated
        .files
        .iter()
        .find(|file| file.path == "src/lib.rs")
        .ok_or("no library root")?;
    for module in ["functions", "classes", "types"] {
        let exported = ["pub use ", module, "::*;"].concat();
        assert!(!lib.text.contains(&exported), "{}", lib.text);
    }
    assert!(lib.text.contains("pub use support::"), "{}", lib.text);
    Ok(())
}

#[test]
fn a_pure_result_is_worked_out_again_in_a_later_arrival_and_once_within_one() -> Outcome {
    let text = function_text("reread")?;
    // Before the write and after it; the two pins of the sum share one call.
    assert_eq!(text.matches("read_life_").count(), 2, "{text}");
    Ok(())
}

#[test]
fn a_producer_shared_with_a_side_is_kept_in_a_cell_and_no_other_is() -> Outcome {
    let text = function_text("shared_choice")?;
    // One call on the side, one for when the side did not run.
    assert_eq!(text.matches("traced_").count(), 2, "{text}");
    assert!(text.contains(".is_some()"), "{text}");
    assert!(text.contains("FaultKind::Invariant"), "{text}");
    for name in ["pick", "choose", "poly"] {
        let text = function_text(name)?;
        assert!(!text.contains("Option<"), "{text}");
    }
    Ok(())
}

#[test]
fn the_owners_document_compiles() -> Outcome {
    let authoring = crate::owners::document()?;
    let generated = compile(&Input::capture(&authoring, |_| None)?)?;
    let classes = generated
        .files
        .iter()
        .find(|file| file.path == "src/classes.rs")
        .ok_or("classes.rs was not generated")?;
    assert!(
        classes
            .text
            .contains("if !this.is_instance_valid() { return; }")
    );
    Ok(())
}

/// The `use` lines of the generated file `path`.
fn uses<'g>(generated: &'g compiler::Generated, path: &str) -> Vec<&'g str> {
    let file = generated.files.iter().find(|file| file.path == path);
    let text = file.map_or("", |file| file.text.as_str());
    text.lines()
        .filter(|line| line.starts_with("use "))
        .collect()
}

/// What a text says never decides what a module imports.
#[test]
fn a_module_imports_what_its_code_needs_whatever_its_literals_say() -> Outcome {
    for term in crate::terms::TERMS {
        let authoring = crate::terms::returning(term)?;
        let generated = compile(&Input::capture(&authoring, |_| None)?)?;
        for path in ["src/types.rs", "src/functions.rs", "src/classes.rs"] {
            assert_eq!(uses(&generated, path), Vec::<&str>::new(), "{term} {path}");
        }
        let facade = [
            "use godot::prelude::*;",
            "use crate::support;",
            "use crate::functions;",
        ];
        assert_eq!(uses(&generated, "src/facade.rs"), facade, "{term}");
    }
    let generated = compile(&Input::capture(&crate::terms::every()?, |_| None)?)?;
    let needs = ["use crate::collections;"];
    assert_eq!(uses(&generated, "src/functions.rs"), needs);
    Ok(())
}

/// What a debugger may read of each line: the instance only where the frame
/// keeps it, and no stop outside a body.
#[test]
fn the_map_says_what_a_frame_keeps_and_where_execution_can_stop() -> Outcome {
    let mut fixture = Fixture::new(8)?;
    let class = fixture.class("Speaker")?;
    let count = fixture.member(class, "count", DataType::Integer, Literal::Integer(1))?;
    // A function of no instance, a method that reads its instance and one
    // that never does.
    let free = fixture.function("free", vec![port("given", Literal::Integer(0))], Vec::new())?;
    let reads = fixture.method(class, "reads", Vec::new(), Vec::new())?;
    let ignores = fixture.method(class, "ignores", Vec::new(), Vec::new())?;
    for (function, set) in [(&free, false), (&reads, true), (&ignores, false)] {
        let print = fixture.place_in(function.graph, Kind::Print)?;
        fixture.connect_in(
            function.graph,
            (function.entry, Pin::Next),
            (print, Pin::Enter),
        )?;
        if set {
            let write = fixture.place_in(function.graph, Kind::Set(count))?;
            let two = fixture.literal_in(function.graph, Literal::Integer(2))?;
            fixture.connect_in(function.graph, (two, Pin::Value), (write, Pin::Value))?;
            fixture.connect_in(function.graph, (print, Pin::Next), (write, Pin::Enter))?;
        }
    }
    let generated = compile(&Input::capture(&fixture.authoring, |_| None)?)?;

    let mut facade = 0;
    let mut roles = Vec::new();
    for position in generated.positions() {
        if position.file == "src/facade.rs" {
            assert!(!position.stop, "{position:?}");
            facade += 1;
        }
        if position.file != "src/functions.rs" || !position.stop {
            continue;
        }
        let file = generated
            .files
            .iter()
            .find(|held| held.path == position.file);
        let at = usize::try_from(position.line)?;
        let lines = file.ok_or("no file")?.text.lines().take(at);
        let head = lines.filter(|held| held.starts_with("pub fn ")).last();
        let head = head.ok_or("a line outside a function")?;
        let name = ["free", "reads", "ignores"]
            .into_iter()
            .find(|name| head.contains(&["pub fn ", name, "_"].concat()));
        let held = (name.ok_or("another function")?, position.role);
        if !roles.contains(&held) {
            roles.push(held);
        }
    }
    roles.sort_by_key(|held| held.0);
    assert_eq!(
        roles,
        [
            ("free", ReceiverRole::Free),
            ("ignores", ReceiverRole::Receiver),
            ("reads", ReceiverRole::Receiver),
        ]
    );
    assert!(facade > 0, "the facade has no spans for its diagnostics");
    Ok(())
}

/// A record that holds more of itself is one finite set of types.
#[test]
fn a_recursive_record_is_captured_and_compiled() -> Outcome {
    let mut fixture = Fixture::new(9)?;
    let tree = fixture.declare(&Refactor::CreateStructure)?;
    let many = DataType::List(Element::Struct(tree));
    let fields = vec![port("children", Literal::default_of(many))];
    fixture.commit(&Refactor::SetFields { id: tree, fields })?;
    let empty = Literal::default_of(DataType::Struct(tree));
    let mut same = fixture.function(
        "same",
        vec![port("given", empty.clone())],
        vec![port("kept", empty)],
    )?;
    let ret = fixture.returns(&mut same)?;
    let from = fixture.port_of(same.id, true, 0)?;
    let to = fixture.port_of(same.id, false, 0)?;
    fixture.connect_in(same.graph, (same.entry, from), (ret, to))?;
    fixture.connect_in(same.graph, (same.entry, Pin::Next), (ret, Pin::Enter))?;
    compile(&Input::capture(&fixture.authoring, |_| None)?)?;
    Ok(())
}
