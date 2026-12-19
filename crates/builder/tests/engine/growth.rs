//! How long a build takes as a project grows, after one document changed.

use crate::support::{Fixture, Function, Made, Outcome, port};
use crate::{TURN, repository, store_of};
use builder::Profile;
use compiler::{Input, compile};
use std::fs;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use visual::authoring::{Authoring, Refactor};
use visual::graph::{Kind, Literal, Pin};
use visual::semantic::Settings;

const FUNCTIONS: usize = 4;
const STEPS: usize = 12;
const SAMPLES: i64 = 5;

/// A document with a class and functions that add `value` many times.
fn document(id: u128, value: i64) -> Made<Fixture> {
    let mut fixture = Fixture::new(id)?;
    let settings = Settings {
        library: Some(["Part", &id.to_string()].concat().into()),
        ..Settings::default()
    };
    fixture.commit(&Refactor::Configure(settings))?;
    let class = fixture.class(&["Thing", &id.to_string()].concat())?;
    for index in 0..FUNCTIONS {
        let name = ["work", &index.to_string()].concat();
        let inputs = vec![port("given", Literal::Integer(0))];
        let outputs = vec![port("answer", Literal::Integer(0))];
        let mut function: Function = fixture.method(class, &name, inputs, outputs)?;
        let ret = fixture.returns(&mut function)?;
        let graph = function.graph;
        let mut last = (function.entry, fixture.port_of(function.id, true, 0)?);
        for _ in 0..STEPS {
            let literal = fixture.literal_in(graph, Literal::Integer(value))?;
            let add = fixture.place_in(graph, Kind::AddInteger)?;
            fixture.connect_in(graph, last, (add, Pin::Left))?;
            fixture.connect_in(graph, (literal, Pin::Value), (add, Pin::Right))?;
            last = (add, Pin::Result);
        }
        let out = fixture.port_of(function.id, false, 0)?;
        fixture.connect_in(graph, last, (ret, out))?;
        fixture.connect_in(graph, (function.entry, Pin::Next), (ret, Pin::Enter))?;
    }
    Ok(fixture)
}

#[test]
#[ignore = "measures builds; run by hand"]
fn builds_of_one_ten_and_fifty_documents() -> Outcome {
    let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
    let store = store_of(Profile::Debug)?;
    let mut rows = Vec::from([
        "documents\tsample\tcompile_ms\tprepare_ms\tcargo_ms\tproof_ms\twhole_ms".to_string(),
    ]);
    // A value no earlier run built, or its library would be used again.
    let fresh = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let fresh = i64::try_from(fresh)?;
    for count in [1_u128, 10, 50] {
        let mut parts = (1..=count)
            .map(|id| document(id, 1))
            .collect::<Made<Vec<Fixture>>>()?;
        for sample in 0..=SAMPLES {
            // The first build is not warm: everything is new to it.
            if let Some(first) = parts.first_mut() {
                *first = document(1, fresh + sample)?;
            }
            let started = Instant::now();
            let documents: Vec<&Authoring> = parts.iter().map(|part| &part.authoring).collect();
            let generated = compile(&Input::project(documents)?)?;
            let compiled = started.elapsed().as_millis();
            let built = store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
            let spent = &built.spent;
            let of = |held: Option<Duration>| held.map_or(0, |held| held.as_millis());
            let (cargo, proof) = (of(spent.cargo), of(spent.proof));
            let prepare = spent.prepare.as_millis();
            let whole = started.elapsed().as_millis();
            let sample = u128::try_from(sample)?;
            let row = [count, sample, compiled, prepare, cargo, proof, whole];
            rows.push(row.map(|held| held.to_string()).join("\t"));
        }
    }
    let place = repository().join("artifacts/retest/language");
    fs::create_dir_all(&place)?;
    Ok(fs::write(place.join("growth.tsv"), rows.join("\n"))?)
}
