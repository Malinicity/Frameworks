//! The way across the navigation meshes of a scene, as the game would find it. Nothing is
//! proposed.

use super::super::answer::list_within;
use super::super::quote;
use super::{ComposeError, Composition, run};
use crate::json::Json;
use crate::paths;
use crate::project::setting;
use crate::store::StoreError;
use std::sync::atomic::AtomicBool;

/// The most points a way is read with.
const POINTS: usize = 16_384;

/// The most of `project.godot` that is read for its settings.
const SETTINGS: u64 = 16 << 20;

/// The settings that shape a map, in the order the tool takes them.
const SHAPING: [(&str, &str); 7] = [
    ("navigation", "3d/default_cell_size"),
    ("navigation", "3d/default_cell_height"),
    ("navigation", "3d/default_edge_connection_margin"),
    ("navigation", "3d/use_edge_connections"),
    ("navigation", "2d/default_cell_size"),
    ("navigation", "2d/default_edge_connection_margin"),
    ("navigation", "2d/use_edge_connections"),
];

/// One end of a way.
#[derive(Clone, Debug, PartialEq)]
pub enum Waypoint {
    /// Where the node at this path of the scene stands.
    Node(String),
    /// Two numbers in 2D, three in 3D.
    Point(Vec<f64>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    /// Whether the way ends at the closest walkable point of the end asked for.
    pub reaches: bool,
    pub length: f64,
    /// How far the start asked for is from where a mesh can be walked.
    pub from_off: f64,
    pub to_off: f64,
    pub points: Vec<Vec<f64>>,
}

fn malformed() -> StoreError {
    StoreError::Refused("the answer is not well formed")
}

fn number(held: &Json) -> Result<f64, StoreError> {
    let read = match held {
        Json::Number(held) => held.parse().ok(),
        _ => None,
    };
    read.ok_or_else(malformed)
}

fn written(place: &Waypoint) -> String {
    match place {
        Waypoint::Node(node) => quote(node),
        Waypoint::Point(point) => {
            let numbers: Vec<String> = point.iter().map(f64::to_string).collect();
            ["[", &numbers.join(","), "]"].concat()
        }
    }
}

/// The settings of the project, as the list the tool takes.
fn settings(request: &Composition<'_>) -> Result<String, StoreError> {
    let held = paths::read(&request.project.join("project.godot"), SETTINGS)?;
    let text = held.as_deref().map(String::from_utf8_lossy);
    let said = SHAPING.map(|(section, key)| {
        // Numbers and flags, which the file writes bare.
        let said = text.as_deref().and_then(|text| setting(text, section, key));
        match said {
            Some(flag @ ("true" | "false")) => flag.to_owned(),
            Some(said) => said
                .parse::<f64>()
                .ok()
                .filter(|held| held.is_finite())
                .map_or_else(|| String::from("null"), |held| held.to_string()),
            None => String::from("null"),
        }
    });
    Ok(["[", &said.join(","), "]"].concat())
}

fn found(held: &Json) -> Result<Route, StoreError> {
    let route = held.get("route").ok_or_else(malformed)?;
    let points = list_within(route, "points", POINTS)?
        .iter()
        .map(|point| point.list().iter().map(number).collect())
        .collect::<Result<_, _>>()?;
    let measured = |key: &str| number(route.get(key).ok_or_else(malformed)?);
    Ok(Route {
        reaches: route
            .get("reaches")
            .and_then(Json::boolean)
            .ok_or_else(malformed)?,
        length: measured("length")?,
        from_off: measured("from_off")?,
        to_off: measured("to_off")?,
        points,
    })
}

/// Ask the engine for the way from `from` to `to` once `request.edits` are made on a copy.
pub fn route(
    request: &Composition<'_>,
    from: &Waypoint,
    to: &Waypoint,
    cancel: &AtomicBool,
) -> Result<Route, ComposeError> {
    let asked = [
        "[\"route\",",
        &written(from),
        ",",
        &written(to),
        ",",
        &settings(request)?,
        "]",
    ]
    .concat();
    let done = run(request, Some(&asked), cancel)?;
    let answer = found(&done.held)?;
    // What was looked at is still what the project holds.
    done.inputs
        .unchanged(request.project, cancel)
        .map_err(ComposeError::Failed)?;
    Ok(answer)
}
