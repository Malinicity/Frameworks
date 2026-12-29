//! How an ability starts on its own and where it runs over a network: the
//! `Triggers`, `Activation` and `NetExecution` of its row. A table without
//! those columns declares abilities that start on request and run here.

use super::WRONG;
use crate::emit::quoted;
use crate::rows::{has, text, whole};
use visual::semantic::{Row, Structure};

const WORLD: &str = "gas_core::world::";

/// The number of an optional column, zero where the table lacks it.
fn choice(structure: &Structure, row: &Row, name: &str) -> Result<i64, &'static str> {
    match has(structure, name) {
        true => whole(structure, &row.value, name, WRONG),
        false => Ok(0),
    }
}

/// The lines that declare them on `made`: none for a row that leaves them out.
/// `graph` says the row runs a graph and `aimed` that it needs a target.
pub(super) fn starts(
    structure: &Structure,
    row: &Row,
    graph: bool,
    aimed: bool,
) -> Result<String, &'static str> {
    let listed = match has(structure, "Triggers") {
        true => text(structure, &row.value, "Triggers", WRONG)?,
        false => "",
    };
    let mut events = Vec::new();
    for tag in listed
        .split(',')
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
    {
        events.push(["table.find(", &quoted(tag), ")?"].concat());
    }
    let activation = match choice(structure, row, "Activation")? {
        0 => None,
        1 => Some("OnGranted"),
        2 => Some("Passive"),
        _ => {
            return Err(
                "Activation of an ability is 0 (on request), 1 (when granted) or 2 (passive).",
            );
        }
    };
    let mut out = String::new();
    if let Some(policy) = activation {
        if !events.is_empty() {
            return Err("An ability with Triggers starts by its events: its Activation is 0.");
        }
        if aimed {
            return Err(
                "An ability that starts by itself has no event to name a target: its Target is 0.",
            );
        }
        // An effect applied again at every change of its owner is no passive.
        if policy == "Passive" && !graph {
            return Err("A passive ability has a Graph, which waits while it holds.");
        }
        out = [
            "        made.activation_policy = ",
            WORLD,
            "ActivationPolicy::",
            policy,
            ";\n",
        ]
        .concat();
    }
    if !events.is_empty() {
        out = [
            "        made.activation_policy = ",
            WORLD,
            "ActivationPolicy::OnGameplayEvent;\n        made.triggers = vec![",
            WORLD,
            "EventTrigger {\n            source: ",
            WORLD,
            "TriggerSource::GameplayEvent,\n            query: gas_core::tags::TagQuery::new(gas_core::tags::TagQueryExpression {\n                operator: gas_core::tags::Operator::AnyOf,\n                tags: vec![",
            &events.join(", "),
            "],\n                expressions: Vec::new(),\n            }),\n        }];\n",
        ]
        .concat();
    }
    let network = match choice(structure, row, "NetExecution")? {
        0 => None,
        1 => Some("LocalPredicted"),
        2 => Some("ServerInitiated"),
        3 => Some("ServerOnly"),
        _ => {
            return Err(
                "NetExecution of an ability is 0 (local only), 1 (local predicted), 2 (server initiated) or 3 (server only).",
            );
        }
    };
    if let Some(policy) = network {
        out = [
            &out,
            "        made.net_execution_policy = ",
            WORLD,
            "NetExecutionPolicy::",
            policy,
            ";\n",
        ]
        .concat();
    }
    Ok(out)
}
