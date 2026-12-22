//! A document with a connection that cannot be is refused whole, and says which connection of
//! which graph, between what, and on what line.

use visual::document::{FormatError, decode};

type Outcome = Result<(), &'static str>;

const BODY: &str = "frameworks-document 1
catalog core 1
document 000000000000000000000000000000aa
graph 0 \"Loop\"
counters nodes=2 edges=2 frames=0
node 0 add character
node 1 multiply character
EDGES
layout
place 0 0 0
place 1 300 0
end graph
end document
";
/// The line of the first of [`EDGES`].
const FIRST: usize = 8;

fn refused(edges: &str) -> Result<FormatError, &'static str> {
    decode(&BODY.replace("EDGES", edges))
        .err()
        .ok_or("an invalid document was admitted")
}

#[test]
fn a_connection_that_cannot_be_is_told_with_its_line() -> Outcome {
    for (edges, line) in [
        ("edge 1 0.result -> 5.left", FIRST),
        (
            "edge 1 0.result -> 1.left\nedge 2 1.result -> 0.enter",
            FIRST + 1,
        ),
        (
            "edge 1 0.result -> 1.left\nedge 2 0.result -> 1.left",
            FIRST + 1,
        ),
    ] {
        assert_eq!(refused(edges)?.line, line, "{edges}");
    }
    Ok(())
}

#[test]
fn a_missing_node_an_unfit_pin_and_a_taken_pin_name_the_connection_and_its_ends() -> Outcome {
    for (edges, parts) in [
        (
            "edge 1 0.result -> 5.left",
            [
                "Graph 0, connection 1 ",
                "from node 0 pin result to node 5 pin left",
                "not stored",
            ],
        ),
        (
            "edge 2 1.result -> 0.enter",
            [
                "connection 2 ",
                "to node 0 pin enter",
                "valid output and input",
            ],
        ),
        (
            "edge 1 0.result -> 1.left\nedge 2 0.result -> 1.left",
            [
                "connection 2 ",
                "same input",
                "Connection 1 already holds that pin",
            ],
        ),
    ] {
        let told = refused(edges)?.told().ok_or("nothing is told")?;
        for part in parts {
            assert!(told.contains(part), "{part} is not in: {told}");
        }
    }
    Ok(())
}

#[test]
fn a_cycle_names_every_connection_of_it_and_blames_no_line() -> Outcome {
    let error = refused("edge 1 0.result -> 1.left\nedge 2 1.result -> 0.left")?;
    assert_eq!(error.line, 0);
    let told = error.told().ok_or("nothing is told")?;
    assert!(told.contains("Graph 0") && told.contains("cycle"), "{told}");
    let both = told.contains("connections 1, 2") || told.contains("connections 2, 1");
    assert!(both, "{told}");
    Ok(())
}
