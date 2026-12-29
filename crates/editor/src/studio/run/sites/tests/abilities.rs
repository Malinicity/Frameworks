//! The nodes of an ability graph are places where the debugger stops, as those
//! of any other function: the frame there is that of the ability.

use super::super::Sites;
use crate::studio::draft::{Draft, Made, Outcome};
use compiler::{Input, compile};
use std::path::Path;
use visual::authoring::Refactor;
use visual::graph::{AbilityEvent, AbilityNode, Kind, Literal, NodeId, Pin, Service, SymbolId};
use visual::semantic::Held;

fn ability(node: AbilityNode) -> Kind {
    Kind::Service(Service::Ability(node), None)
}

/// Give the table of `structure` a row called `name`, with these texts.
fn row(draft: &mut Draft, structure: &str, name: &str, texts: &[(&str, &str)]) -> Outcome {
    let symbols = draft.authoring.symbols();
    let found = symbols.contents.iter().find_map(|content| {
        let of = content.table()?.of;
        let held = symbols.structure(of)?;
        (*held.name == *structure).then_some((content.id, content.what.clone(), held))
    });
    let (id, mut what, held) = found.ok_or("no such table")?;
    let fields: Vec<(SymbolId, Literal)> = texts
        .iter()
        .filter_map(|(field, text)| {
            let port = held.fields.iter().find(|port| *port.name == **field)?;
            Some((port.id, Literal::Text((*text).into())))
        })
        .collect();
    if fields.len() != texts.len() {
        return Err("a column is missing".into());
    }
    let of = held.id;
    if let Held::Table(table) = &mut what {
        table.rows.push(visual::semantic::Row {
            name: name.into(),
            value: Literal::Record {
                of,
                fields: fields.into(),
            },
        });
    }
    let what = Box::new(what);
    draft.commit(&Refactor::SetContent { id, what })?;
    Ok(())
}

#[test]
fn a_breakpoint_can_be_set_on_the_nodes_of_an_ability() -> Made<()> {
    let mut draft = Draft::new(9)?;
    draft.commit(&Refactor::CreateRules)?;
    draft.commit(&Refactor::CreateHost)?;
    let made = draft.commit(&Refactor::CreateClass)?;
    let class = made.symbol.ok_or("no class")?;
    draft.commit(&Refactor::Rename {
        id: class,
        name: "Dash".into(),
    })?;
    draft.commit(&Refactor::SetAbility {
        class,
        ability: true,
    })?;
    let made = draft.commit(&Refactor::CreateMethod(class))?;
    let graph = made.graph.ok_or("no graph")?;
    let on = draft.place(graph, ability(AbilityNode::On(AbilityEvent::Activated)))?;
    let commit = draft.place(graph, ability(AbilityNode::Commit))?;
    let print = draft.place(graph, Kind::Print)?;
    let end = draft.place(graph, ability(AbilityNode::End))?;
    draft.connect(graph, (on, Pin::Next), (commit, Pin::Enter))?;
    draft.connect(graph, (commit, Pin::Next), (print, Pin::Enter))?;
    draft.connect(graph, (print, Pin::Next), (end, Pin::Enter))?;
    row(&mut draft, "Tag", "Event.Strike", &[])?;
    row(&mut draft, "Ability", "Dash", &[("Graph", "Dash")])?;
    let input = Input::capture(&draft.authoring, |_| None)?;
    let generated = compile(&input).map_err(|refused| refused.to_string())?;
    let sites = Sites::new(&generated, Path::new("/work/crate"));
    let mapped = sites.mapped();
    let wanted: [NodeId; 3] = [commit, print, end];
    for node in wanted {
        assert!(mapped.contains(&(9, graph, node)), "{node:?} is not mapped");
        let mut lines = sites.lines.values().filter(|line| {
            let mut held = line.destinations.iter();
            held.any(|at| at.graph == graph && at.node == node)
        });
        // The frame there holds the instance, whose variables can be read.
        assert!(lines.any(|line| line.role == debugger::ReceiverRole::Receiver));
    }
    Ok(())
}
