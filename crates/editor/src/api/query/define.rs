//! Everything one node says: its values, its pins and what they are
//! connected to.

use super::super::contract::Refusal;
use super::lists::{pin_members, summary};
use super::words::{end, value};
use super::{Found, missing};
use builder::Json;
use visual::authoring::Authoring;
use visual::graph::Session;

pub(super) fn node(held: &Authoring, session: &Session, number: usize) -> Result<Found, Refusal> {
    let content = session.graph();
    let mut nodes = content.nodes();
    let node = nodes.find(|node| node.id().number() == number);
    let node = node.ok_or_else(|| missing("node"))?;
    let symbols = held.symbols();
    let links: Vec<_> = content
        .edges()
        .filter(|link| link.from.node == node.id() || link.to.node == node.id())
        .collect();
    let inputs = node.inputs().iter().map(|spec| {
        let mut members = pin_members(node, spec, "input", symbols);
        let far = links
            .iter()
            .filter(|link| link.to.node == node.id() && link.to.pin == spec.pin)
            .map(|link| end(link.from, symbols));
        let default = symbols.input_default(node.kind(), spec.pin);
        members.push((String::from("value"), value(node.given(spec.pin))));
        members.push((String::from("default"), value(default)));
        members.push((String::from("connected"), Json::List(far.collect())));
        Json::Object(members)
    });
    let outputs = node.outputs().iter().map(|spec| {
        let mut members = pin_members(node, spec, "output", symbols);
        let far = links
            .iter()
            .filter(|link| link.from.node == node.id() && link.from.pin == spec.pin)
            .map(|link| end(link.to, symbols));
        members.push((String::from("connected"), Json::List(far.collect())));
        Json::Object(members)
    });
    let mut members = summary(node, symbols);
    members.push((String::from("literal"), value(node.literal())));
    members.push((String::from("inputs"), Json::List(inputs.collect())));
    members.push((String::from("outputs"), Json::List(outputs.collect())));
    Ok(Found::One(Json::Object(members)))
}
