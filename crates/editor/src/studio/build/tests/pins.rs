//! A finding about one pin of a node names that pin, whether it refuses the
//! compilation or only warns about it.

use super::*;
use crate::studio::draft::{Draft, Made};
use visual::authoring::{PortDraft, Refactor};
use visual::graph::{Flow, Literal, NodeId, Pin};

/// Open what `draft` holds, compile it and give the line about `code`.
fn said(draft: &Draft, code: &str) -> Made<String> {
    let mut studio = studio()?;
    let data = draft.authoring.snapshot();
    let data = data.map_err(|_| "it did not save")?;
    studio
        .workspace
        .adopt(&data, String::from("Game"), None)
        .map_err(|_| "it was not opened")?;
    compiled(&mut studio)?;
    let mut lines = studio.build.lines.iter();
    let found = lines.find(|line| line.text.starts_with(code));
    Ok(found.ok_or("nothing was said of it")?.text.clone())
}

fn output(draft: &Draft, graph: visual::document::GraphId, id: NodeId, pin: Pin) -> Made<String> {
    let session = draft.authoring.session(graph).ok_or("no graph")?;
    let node = session.graph().node(id).ok_or("no node")?;
    let spec = node.outputs().iter().find(|spec| spec.pin == pin);
    let spec = spec.ok_or("no such output")?;
    let label = Some(spec.label()).filter(|held| !held.is_empty());
    let label = label.map_or(pin.label(), |held| held);
    let number = id.number().to_string();
    Ok([node.title(), " (node ", &number, ") · output ", label].concat())
}

#[test]
fn a_warning_about_a_pin_names_it() -> Made<()> {
    let mut draft = Draft::new(21)?;
    let (_, graph, entry) = draft.function("pick")?;
    let choose = draft.place(graph, Kind::Flow(Flow::Match(DataType::Integer, 2)))?;
    draft.connect(graph, (entry, Pin::Next), (choose, Pin::Enter))?;
    let line = said(&draft, "FW0038")?;
    let place = output(&draft, graph, choose, Pin::Fallback)?;
    assert!(line.ends_with(&place), "{line} · {place}");
    Ok(())
}

#[test]
fn a_refusal_about_a_pin_names_it() -> Made<()> {
    let mut draft = Draft::new(22)?;
    let (id, graph, entry) = draft.function("half")?;
    let part = PortDraft {
        id: None,
        name: "part".into(),
        default: Literal::Integer(0),
    };
    draft.commit(&Refactor::SetSignature {
        id,
        inputs: Vec::new(),
        outputs: vec![part],
    })?;
    let branch = draft.place(graph, Kind::Branch)?;
    let ret = draft.place(graph, Kind::Return(id))?;
    draft.connect(graph, (entry, Pin::Next), (branch, Pin::Enter))?;
    draft.connect(graph, (branch, Pin::True), (ret, Pin::Enter))?;
    let line = said(&draft, "FW0011")?;
    let place = output(&draft, graph, branch, Pin::False)?;
    assert!(line.ends_with(&place), "{line} · {place}");
    Ok(())
}
