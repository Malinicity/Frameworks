//! How the compiler's time and output grow with the size of a document.

use super::support::{Fixture, Made, Outcome, port};
use compiler::{Input, compile};
use std::time::Instant;
use visual::authoring::Authoring;
use visual::graph::{Kind, Literal, Pin};

const LINKS: usize = 300;

/// A document of `functions` functions, each a chain of `LINKS` additions.
fn document(functions: usize) -> Made<Fixture> {
    let int = |name: &str| port(name, Literal::Integer(0));
    let mut fixture = Fixture::new(9)?;
    for at in 0..functions {
        let name = ["chain", &at.to_string()].concat();
        let mut f = fixture.function(&name, vec![int("a")], vec![int("r")])?;
        let ret = fixture.returns(&mut f)?;
        let input = fixture.port_of(f.id, true, 0)?;
        let out = fixture.port_of(f.id, false, 0)?;
        let mut previous = (f.entry, input);
        for _ in 0..LINKS {
            let node = fixture.place_in(f.graph, Kind::AddInteger)?;
            fixture.connect_in(f.graph, previous, (node, Pin::Left))?;
            fixture.connect_in(f.graph, (f.entry, input), (node, Pin::Right))?;
            previous = (node, Pin::Result);
        }
        fixture.connect_in(f.graph, previous, (ret, out))?;
        fixture.connect_in(f.graph, (f.entry, Pin::Next), (ret, Pin::Enter))?;
        // The history of a document holds 16,384 steps and a function of this
        // size takes about 900: saving and reopening the document starts a new
        // one, as an author does, so that a document of ten thousand nodes can
        // be made.
        if at % 8 == 7 {
            let saved = fixture
                .authoring
                .snapshot()
                .map_err(|_| "the document did not save")?;
            fixture.authoring =
                Authoring::restore(&saved).map_err(|_| "the document did not reopen")?;
        }
    }
    Ok(fixture)
}

#[test]
fn compiling_grows_in_step_with_the_document_and_the_sizes_are_recorded() -> Outcome {
    let mut record = String::new();
    let mut previous = None;
    for functions in [1, 3, 10, 33] {
        let fixture = document(functions)?;
        let nodes = functions * (LINKS + 2);
        let started = Instant::now();
        let generated = compile(&Input::capture(&fixture.authoring, |_| None)?)?;
        let elapsed = started.elapsed();
        let bytes: usize = generated.files.iter().map(|file| file.text.len()).sum();
        record.push_str(
            &[
                "nodes ",
                &nodes.to_string(),
                ": compile ",
                &elapsed.as_millis().to_string(),
                " ms, generated ",
                &bytes.to_string(),
                " bytes\n",
            ]
            .concat(),
        );
        // Ten times the nodes may not cost a hundred times the time.
        if let Some((before_nodes, before)) = previous {
            let grown: f64 = elapsed.as_secs_f64() / f64::max(before, 1e-6);
            let size = nodes as f64 / f64::from(before_nodes);
            assert!(grown < size * size, "{record}");
        }
        previous = Some((u32::try_from(nodes)?, elapsed.as_secs_f64()));
    }
    std::fs::write(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/compile-scale.log"),
        record,
    )?;
    Ok(())
}
