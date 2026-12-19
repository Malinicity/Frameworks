//! Sandbox only: writes documents the editor can open on a real game.

use super::{Made, Size, fixtures};
use crate::support::{Fixture as Builder, port};
use visual::authoring::Authoring;
use visual::document::encode;
use visual::graph::{Float, Kind, Literal, Pin};

/// How many times harder every blow lands.
const FACTOR: f32 = 3.0;
const HEARD: &str = "FRAMEWORKS_BLOW";

#[test]
#[ignore = "writes a document on request"]
fn the_small_fixture_is_written_as_a_document() -> Made<()> {
    write(fixtures::build(Size::Small)?.data)
}

/// The small fixture and `blow(base)`, which the game asks what a hit is worth.
#[test]
#[ignore = "writes a document on request"]
fn the_combat_graph_is_written_as_a_document() -> Made<()> {
    let mut builder = Builder::new(0xB10)?;
    let small = fixtures::build(Size::Small)?.data;
    builder.authoring = Authoring::restore(&small).map_err(|_| "the fixture did not open")?;
    let base = vec![port("base", Literal::Float(Float::new(0.0).ok_or("not a float")?))];
    let worth = vec![port("damage", Literal::Float(Float::new(0.0).ok_or("not a float")?))];
    let mut blow = builder.function("blow", base, worth)?;
    let ret = builder.returns(&mut blow)?;
    let given = builder.port_of(blow.id, true, 0)?;
    let answer = builder.port_of(blow.id, false, 0)?;
    let print = builder.place_in(blow.graph, Kind::Print)?;
    let heard = builder.literal_in(blow.graph, Literal::Text(HEARD.into()))?;
    let factor = builder.literal_in(blow.graph, Literal::Float(Float::new(FACTOR).ok_or("not a float")?))?;
    let times = builder.place_in(blow.graph, Kind::Multiply)?;
    builder.connect_in(blow.graph, (blow.entry, Pin::Next), (print, Pin::Enter))?;
    builder.connect_in(blow.graph, (heard, Pin::Value), (print, Pin::Message))?;
    builder.connect_in(blow.graph, (print, Pin::Next), (ret, Pin::Enter))?;
    builder.connect_in(blow.graph, (blow.entry, given), (times, Pin::Left))?;
    builder.connect_in(blow.graph, (factor, Pin::Value), (times, Pin::Right))?;
    builder.connect_in(blow.graph, (times, Pin::Result), (ret, answer))?;
    write(builder.authoring.snapshot().map_err(|_| "not saved")?)
}

fn write(data: visual::document::DocumentData) -> Made<()> {
    let to = std::env::var_os("SANDBOX_DOCUMENT").ok_or("SANDBOX_DOCUMENT is not set")?;
    let text = encode(&data).map_err(|_| "not encoded")?;
    std::fs::write(to, text)?;
    Ok(())
}
