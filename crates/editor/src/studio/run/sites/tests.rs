mod abilities;

use super::super::values::written;
use super::Sites;
use crate::studio::build::Target;
use crate::studio::draft::{Draft, Made, Outcome};
use compiler::{Input, Label, Scalar, compile};
use std::path::Path;
use visual::authoring::{Extraction, PortDraft, Refactor, TunnelDraft};
use visual::document::GraphId;
use visual::graph::{DataType, Edit, Element, Kind, Literal, NodeId, Operation, Pin};
use visual::semantic::{Carries, Scope};

/// A function that grows a list where it lives, and one that runs the same
/// macro twice.
struct Built {
    sites: Sites,
    document: u128,
    append: (GraphId, NodeId),
    set: (GraphId, NodeId),
    /// The node inside the macro, and the two uses of the macro.
    inside: (GraphId, NodeId),
    uses: [(GraphId, NodeId); 2],
}

/// `grow()`, which appends to a list of its own.
fn grow(draft: &mut Draft) -> Made<(GraphId, NodeId, NodeId)> {
    let (id, graph, entry) = draft.function("grow")?;
    let length = PortDraft {
        id: None,
        name: "length".into(),
        default: Literal::Integer(0),
    };
    draft.commit(&Refactor::SetSignature {
        id,
        inputs: Vec::new(),
        outputs: vec![length],
    })?;
    let held = draft.authoring.symbols().function(id);
    let length = held.and_then(|held| held.outputs.first());
    let length = Pin::Port(length.ok_or("no output")?.id);
    let ty = DataType::List(Element::Integer);
    let scope = Scope::Local(id);
    let outcome = draft.commit(&Refactor::CreateVariable { scope, ty })?;
    let items = outcome.symbol.ok_or("no variable")?;
    let get = draft.place(graph, Kind::Get(items))?;
    let one = draft.place(graph, Kind::Literal(DataType::Integer))?;
    draft.edit(graph, Edit::Literal(one, Literal::Integer(1)))?;
    let append = draft.place(graph, Kind::Collection(Operation::Append, ty))?;
    let set = draft.place(graph, Kind::Set(items))?;
    draft.connect(graph, (get, Pin::Value), (append, Pin::Value))?;
    draft.connect(graph, (one, Pin::Value), (append, Pin::Item))?;
    draft.connect(graph, (append, Pin::Result), (set, Pin::Value))?;
    draft.connect(graph, (entry, Pin::Next), (set, Pin::Enter))?;
    // The list is read afterwards, so growing it is not left out.
    let after = draft.place(graph, Kind::Get(items))?;
    let ty = DataType::List(Element::Integer);
    let count = draft.place(graph, Kind::Collection(Operation::Length, ty))?;
    let ret = draft.place(graph, Kind::Return(id))?;
    draft.connect(graph, (after, Pin::Value), (count, Pin::Value))?;
    draft.connect(graph, (count, Pin::Result), (ret, length))?;
    draft.connect(graph, (set, Pin::Next), (ret, Pin::Enter))?;
    Ok((graph, append, set))
}

fn built() -> Made<Built> {
    let mut draft = Draft::new(5)?;
    let (grown, append, set) = grow(&mut draft)?;

    // `twice()` prints through a macro, and then through it again.
    let (_, graph, entry) = draft.function("twice")?;
    let print = draft.place(graph, Kind::Print)?;
    draft.connect(graph, (entry, Pin::Next), (print, Pin::Enter))?;
    draft.commit(&Refactor::Extract {
        graph,
        nodes: vec![print],
        into: Extraction::Macro,
    })?;
    let held = draft.authoring.symbols().macros.first();
    let held = held.ok_or("no macro was made")?;
    let (id, body) = (held.id, held.graph);
    let inputs: Vec<TunnelDraft> = held
        .inputs
        .iter()
        .map(|held| TunnelDraft {
            id: Some(held.id),
            name: held.name.to_string(),
            carries: held.carries.clone(),
        })
        .collect();
    let into = inputs.first().and_then(|held| held.id);
    let into = into.ok_or("the macro has no way in")?;
    let then = TunnelDraft {
        id: None,
        name: "then".into(),
        carries: Carries::Execution,
    };
    draft.commit(&Refactor::SetTunnels {
        id,
        inputs,
        outputs: vec![then],
    })?;
    let held = draft.authoring.symbols().macros.first();
    let out = held.and_then(|held| held.outputs.first());
    let out = out.ok_or("the macro has no way out")?.id;
    let first = draft.node(graph, |kind| kind == Kind::Expand(id))?;
    let inside = draft.node(body, |kind| kind == Kind::Print)?;
    let exit = draft.node(body, |kind| kind == Kind::Outputs(id))?;
    draft.connect(body, (inside, Pin::Next), (exit, Pin::Port(out)))?;
    let second = draft.place(graph, Kind::Expand(id))?;
    draft.connect(graph, (first, Pin::Port(out)), (second, Pin::Port(into)))?;

    let input = Input::capture(&draft.authoring, |_| None)?;
    let generated = compile(&input)?;
    Ok(Built {
        sites: Sites::new(&generated, Path::new(r"C:\Work\crate")),
        document: 5,
        append: (grown, append),
        set: (grown, set),
        inside: (body, inside),
        uses: [(graph, first), (graph, second)],
    })
}

impl Built {
    fn target(&self, held: (GraphId, NodeId)) -> Target {
        Target::Node {
            document: self.document,
            graph: held.0,
            node: held.1,
        }
    }

    fn groups(&self, held: (GraphId, NodeId)) -> Vec<super::Group> {
        let wanted = self.target(held);
        let found = self.sites.groups(|target| target == wanted);
        found.into_iter().map(|(_, group)| group).collect()
    }
}

#[test]
fn a_line_written_for_two_nodes_stops_for_either_and_shows_both() -> Outcome {
    let built = built()?;
    let append = built.groups(built.append);
    let set = built.groups(built.set);
    assert_eq!(append, set, "both nodes stop at the one push");
    let point = append
        .first()
        .and_then(|writings| writings.first())
        .and_then(|lines| lines.first())
        .ok_or("the append has no line")?;
    let shown = built.sites.targets(&point.file, point.line);
    assert!(shown.contains(&built.target(built.append)), "{shown:?}");
    assert!(shown.contains(&built.target(built.set)), "{shown:?}");
    Ok(())
}

#[test]
fn a_node_of_a_macro_stops_in_every_expansion_and_a_use_in_its_own() -> Outcome {
    let built = built()?;
    let inside = built.groups(built.inside);
    let writings = inside.first().ok_or("the node in the macro has no line")?;
    assert_eq!(writings.len(), 2, "{writings:?}");
    let mut lines = Vec::new();
    for held in built.uses {
        let group = built.groups(held);
        let writings = group.first().ok_or("a use has no line")?;
        assert_eq!(writings.len(), 1, "{writings:?}");
        let point = writings.first().and_then(|lines| lines.first());
        lines.push(point.map(|held| held.line).ok_or("no line")?);
    }
    assert_ne!(lines.first(), lines.get(1), "two uses are not one");
    Ok(())
}

#[test]
fn a_stop_at_a_use_shows_the_use_and_none_of_what_is_inside() -> Outcome {
    let built = built()?;
    let used = built.groups(built.uses[0]);
    let point = used.iter().flatten().flatten().next();
    let point = point.ok_or("the use has no line")?;
    // The use is stopped at, and the node inside it at the same line.
    assert_eq!(point.use_depth, Some(0));
    let inside = built.groups(built.inside);
    let mut inner = inside.iter().flatten().flatten();
    assert!(inner.all(|held| held.use_depth.is_none()));

    let operations = built.sites.operations();
    let lines = operations.values().next().ok_or("no file")?;
    let held = lines.get(&point.line).ok_or("no operation")?;
    assert_eq!(held.through.len(), 1);

    let at = Some((point.file.as_str(), point.line));
    let shown = || built.sites.targets(&point.file, point.line);
    let around = || built.sites.uses_around(&point.file, point.line);
    let (used, node) = (built.target(built.uses[0]), built.target(built.inside));
    built.sites.viewing(at, None);
    assert!(
        shown().contains(&node) && around() == [used],
        "{:?}",
        shown()
    );
    built.sites.viewing(at, Some(0));
    assert_eq!((shown(), around()), (vec![used], Vec::new()));
    built.sites.viewing(None, None);
    assert_eq!(around(), [used]);
    Ok(())
}

#[test]
fn only_the_file_that_was_built_is_read_as_the_nodes() -> Outcome {
    let built = built()?;
    let group = built.groups(built.set);
    let point = group
        .first()
        .and_then(|writings| writings.first())
        .and_then(|lines| lines.first())
        .ok_or("the set has no line")?;
    let found = |file: &str| !built.sites.targets(file, point.line).is_empty();
    assert!(found(r"C:\Work\crate\src\functions.rs"));
    assert!(found(r"\\?\c:\work\CRATE\src\Functions.rs"));
    // The symbols may keep only the end of a path.
    assert!(found("src/functions.rs"));
    assert!(found("functions.rs"));
    assert!(!found(r"C:\Other\crate\src\functions.rs"));
    assert!(!found("ions.rs"));
    assert!(!found(r"C:\Work\crate\src\support.rs"));
    Ok(())
}

#[test]
fn a_line_offers_the_values_held_when_execution_reaches_it() -> Outcome {
    let mut draft = Draft::new(6)?;
    let (id, graph, entry) = draft.function("said")?;
    let number = PortDraft {
        id: None,
        name: "number".into(),
        default: Literal::Integer(0),
    };
    draft.commit(&Refactor::SetSignature {
        id,
        inputs: vec![number],
        outputs: Vec::new(),
    })?;
    let held = draft.authoring.symbols().function(id);
    let number = held.and_then(|held| held.inputs.first());
    let number = Pin::Port(number.ok_or("no input")?.id);
    let ty = DataType::Integer;
    let scope = Scope::Local(id);
    let outcome = draft.commit(&Refactor::CreateVariable { scope, ty })?;
    let kept = outcome.symbol.ok_or("no variable")?;
    let set = draft.place(graph, Kind::Set(kept))?;
    let print = draft.place(graph, Kind::Print)?;
    let text = draft.place(graph, Kind::Literal(DataType::Text))?;
    draft.edit(graph, Edit::Literal(text, Literal::Text("here".into())))?;
    draft.connect(graph, (entry, number), (set, Pin::Value))?;
    draft.connect(graph, (text, Pin::Value), (print, Pin::Message))?;
    draft.connect(graph, (entry, Pin::Next), (set, Pin::Enter))?;
    draft.connect(graph, (set, Pin::Next), (print, Pin::Enter))?;
    let generated = compile(&Input::capture(&draft.authoring, |_| None)?)?;
    let sites = Sites::new(&generated, Path::new(r"C:\Work\crate"));
    let target = Target::Node {
        document: 6,
        graph,
        node: print,
    };
    let group = sites.groups(|held| held == target);
    let mut points = group.iter().flat_map(|(_, held)| held).flatten();
    let point = points.next().ok_or("no line")?;
    let asked = sites.asked(&point.file, point.line);
    let entry = Target::Node {
        document: 6,
        graph,
        node: entry,
    };
    let parameter = asked.iter().find(|asked| {
        sites.target(asked.site) == Some(entry) && asked.label == Label::Output(number)
    });
    let parameter = parameter.ok_or("the parameter is not offered")?;
    // Nothing reads it, so it is named as one that is not.
    assert_eq!(
        (parameter.local, parameter.scalar, parameter.ty),
        ("_p0", Some(Scalar::Integer), "int")
    );
    assert_eq!(
        written(Scalar::Integer, debugger::Local::Known(u64::MAX)).as_deref(),
        Some("-1")
    );
    assert_eq!(written(Scalar::Boolean, debugger::Local::Unavailable), None);
    Ok(())
}
