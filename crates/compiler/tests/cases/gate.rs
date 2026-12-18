//! A class whose handler waits for one of its own signals.

use super::Wire;
use crate::support::{Fixture, Outcome};
use visual::graph::{Kind, Literal, Pin};

pub fn add_to(fixture: &mut Fixture) -> Outcome {
    let class = fixture.class("Gate")?;
    let ping = fixture.signal(class, "ping", vec![])?;
    let open = fixture.signal(class, "open", vec![])?;
    for (name, signal) in [("knock", ping), ("release", open)] {
        let mut method = fixture.method(class, name, vec![], vec![])?;
        let ret = fixture.returns(&mut method)?;
        let mut w = Wire {
            graph: method.graph,
            fixture,
        };
        let emit = w.node(Kind::Emit(signal))?;
        w.then(method.entry, emit)?;
        w.then(emit, ret)?;
    }
    // Knocks and opens in one step: the wait is registered before the signal
    // that completes it is emitted, so it is not missed.
    let mut both = fixture.method(class, "knock_open", vec![], vec![])?;
    let ret = fixture.returns(&mut both)?;
    let mut w = Wire {
        graph: both.graph,
        fixture,
    };
    let (knock, release) = (w.node(Kind::Emit(ping))?, w.node(Kind::Emit(open))?);
    w.then(both.entry, knock)?;
    w.then(knock, release)?;
    w.then(release, ret)?;
    let mut cancel = fixture.method(class, "drop_all", vec![], vec![])?;
    let ret = fixture.returns(&mut cancel)?;
    let mut w = Wire {
        graph: cancel.graph,
        fixture,
    };
    let drop = w.node(Kind::CancelWaits)?;
    w.then(cancel.entry, drop)?;
    w.then(drop, ret)?;
    // A knock prints, waits for the gate to open and prints again.
    let listen = fixture.method(class, "watch_gate", vec![], vec![])?;
    let first = fixture.literal_in(listen.graph, Literal::Text("knocked".into()))?;
    let second = fixture.literal_in(listen.graph, Literal::Text("opened".into()))?;
    let mut w = Wire {
        graph: listen.graph,
        fixture,
    };
    let handler = w.node(Kind::Handler(ping))?;
    let (before, after) = (w.node(Kind::Print)?, w.node(Kind::Print)?);
    let wait = w.node(Kind::Await(open))?;
    w.link((first, Pin::Value), (before, Pin::Message))?;
    w.link((second, Pin::Value), (after, Pin::Message))?;
    w.then(handler, before)?;
    w.then(before, wait)?;
    w.link((wait, Pin::Completed), (after, Pin::Enter))?;
    Ok(())
}
