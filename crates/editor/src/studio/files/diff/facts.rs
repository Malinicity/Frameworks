//! What one side says about a change, as named values.

use super::{Fact, Side};
use visual::document::{GraphId, Subject};
use visual::graph::{Hits, Node, Pin, SymbolId, Trigger, ValueType};
use visual::semantic::{Port, Symbols};

type Said = Vec<(String, String)>;

fn say(said: &mut Said, name: impl Into<String>, value: impl Into<String>) {
    said.push((name.into(), value.into()));
}

const fn yes(held: bool) -> &'static str {
    if held { "Yes" } else { "No" }
}

fn breakpoint_facts(trigger: &Trigger, said: &mut Said) {
    say(said, "Breakpoint enabled", yes(!trigger.off));
    if let Some(held) = trigger.condition {
        let written = held.against.written();
        let value = [held.compare.sign(), " ", &written].concat();
        say(said, "Breakpoint condition", value);
    }
    if let Some(held) = trigger.hits {
        let rule = match held {
            Hits::Exactly(_) => "only hit ",
            Hits::From(_) => "from hit ",
            Hits::Every(_) => "every ",
        };
        let value = [rule, &held.number().to_string()].concat();
        say(said, "Breakpoint hits", value);
    }
    if let Some(log) = &trigger.log {
        say(said, "Breakpoint message", &*log.text);
    }
}

fn place(x: i32, y: i32) -> String {
    [&x.to_string(), ", ", &y.to_string()].concat()
}

/// The named values of both sides, in the order of the newer one and then
/// what only the older one has.
pub(super) fn paired(before: Said, after: Said) -> Vec<Fact> {
    let mut facts: Vec<Fact> = after
        .into_iter()
        .map(|(name, value)| Fact {
            name,
            before: None,
            after: Some(value),
        })
        .collect();
    for (name, value) in before {
        let same = |fact: &&mut Fact| fact.name == name && fact.before.is_none();
        match facts.iter_mut().find(same) {
            Some(fact) => fact.before = Some(value),
            None => facts.push(Fact {
                name,
                before: Some(value),
                after: None,
            }),
        }
    }
    facts
}

pub(super) fn of(side: &Side, subject: Subject) -> Said {
    let mut said = Said::new();
    match subject {
        Subject::Settings => {}
        Subject::Declaration(id) => declaration(side, id, &mut said),
        Subject::Graph(graph) => whole(side, graph, &mut said),
        Subject::Frame(graph, id) => {
            let held = side.authoring.session(graph);
            let mut frames = held.into_iter().flat_map(|held| held.graph().frames());
            if let Some(frame) = frames.find(|frame| frame.id().number() == id) {
                let rect = frame.rect();
                say(&mut said, "Comment", frame.title());
                let at = rect.position();
                say(&mut said, "Position", place(at.x(), at.y()));
                let size = [rect.width().to_string(), rect.height().to_string()].join(", ");
                say(&mut said, "Size", size);
            }
        }
        Subject::Node(graph, node)
        | Subject::Layout(graph, node)
        | Subject::Input(graph, node, _)
        | Subject::Output(graph, node, _) => {
            let session = side.authoring.session(graph);
            let mut nodes = session.into_iter().flat_map(|held| held.graph().nodes());
            if let Some(held) = nodes.find(|held| held.id().number() == node) {
                node_facts(side, graph, held, &mut said);
            }
        }
    }
    said
}

/// The node and pin at the other end of each connection of `pin`.
fn ends(side: &Side, graph: GraphId, node: usize, pin: Pin, into: bool) -> String {
    let Some(data) = side.data.graphs.iter().find(|held| held.id == graph) else {
        return String::new();
    };
    let session = side.authoring.session(graph);
    let mut ends = Vec::new();
    for edge in &data.data.edges {
        let (near, far) = if into {
            (edge.to, edge.from)
        } else {
            (edge.from, edge.to)
        };
        if near != (node, pin) {
            continue;
        }
        let mut nodes = session.into_iter().flat_map(|held| held.graph().nodes());
        let Some(other) = nodes.find(|held| held.id().number() == far.0) else {
            continue;
        };
        let pins = if into {
            other.outputs()
        } else {
            other.inputs()
        };
        let mut end = String::from(other.title());
        if let Some(spec) = pins.iter().find(|spec| spec.pin == far.1) {
            end.push_str(" · ");
            end.push_str(spec.label());
        }
        ends.push(end);
    }
    ends.join(", ")
}

fn node_facts(side: &Side, graph: GraphId, node: &Node, said: &mut Said) {
    let symbols = side.authoring.symbols();
    say(said, "Node", node.title());
    say(said, "What it does", node.kind().title());
    let properties = node.properties();
    say(said, "Enabled", yes(properties.enabled));
    say(said, "Breakpoint", yes(properties.breakpoint));
    if properties.breakpoint {
        breakpoint_facts(node.trigger(), said);
    }
    say(said, "Development only", yes(properties.development));
    let at = node.position();
    say(said, "Position", place(at.x(), at.y()));
    if let Some(literal) = node.literal() {
        say(said, "Value", symbols.value_text(literal));
    }
    let id = node.id().number();
    for spec in node.inputs() {
        let name = ["Input ", spec.label()].concat();
        let from = ends(side, graph, id, spec.pin, true);
        let value = if !from.is_empty() {
            ["from ", &from].concat()
        } else if let Some(resting) = symbols.resting(node, spec.pin) {
            // What the node itself shows beside the name of the input.
            symbols.value_text(&resting)
        } else {
            String::from("not connected")
        };
        say(said, name, value);
    }
    for spec in node.outputs() {
        if spec.ty != ValueType::Execution {
            continue;
        }
        let name = ["Output ", spec.label()].concat();
        let to = ends(side, graph, id, spec.pin, false);
        let value = if to.is_empty() {
            String::from("not connected")
        } else {
            ["to ", &to].concat()
        };
        say(said, name, value);
    }
}

fn whole(side: &Side, graph: GraphId, said: &mut Said) {
    let Some(data) = side.data.graphs.iter().find(|held| held.id == graph) else {
        return;
    };
    say(said, "Graph", &*data.name);
    say(said, "Nodes", data.data.nodes.len().to_string());
    say(said, "Connections", data.data.edges.len().to_string());
}

fn ports(symbols: &Symbols, what: &str, ports: &[Port], said: &mut Said) {
    for port in ports {
        let mut value = symbols.type_name(port.ty());
        let default = symbols.value_text(&port.default);
        if !default.is_empty() {
            value.push_str(" = ");
            value.push_str(&default);
        }
        say(said, [what, " ", &port.name].concat(), value);
    }
}

fn declaration(side: &Side, id: SymbolId, said: &mut Said) {
    let symbols = side.authoring.symbols();
    if let Some(item) = symbols.variable(id) {
        say(said, "Name", &*item.name);
        say(said, "Type", symbols.type_name(item.default.data_type()));
        say(said, "Default", symbols.value_text(&item.default));
        say(said, "Access", item.access.label());
        say(said, "Visibility", item.visibility.label());
    } else if let Some(item) = symbols.function(id) {
        let name = side.authoring.name(item.graph);
        say(said, "Name", name.map_or("", |name| name));
        ports(symbols, "Input", &item.inputs, said);
        ports(symbols, "Result", &item.outputs, said);
        say(said, "Visibility", item.visibility.label());
    } else if let Some(item) = symbols.structure(id) {
        say(said, "Name", &*item.name);
        ports(symbols, "Field", &item.fields, said);
    } else if let Some(item) = symbols.signal(id) {
        say(said, "Name", &*item.name);
        ports(symbols, "Parameter", &item.parameters, said);
        say(said, "Visibility", item.visibility.label());
    } else if let Some(item) = symbols.enumeration(id) {
        say(said, "Name", &*item.name);
        for case in &item.cases {
            let name = ["Case ", &case.name].concat();
            say(said, name, case.discriminant.to_string());
        }
    } else if let Some(item) = symbols.class(id) {
        say(said, "Name", &*item.name);
        let base = item.base.and_then(|base| symbols.class(base));
        say(said, "Parent class", base.map_or("", |base| &base.name));
    }
}
