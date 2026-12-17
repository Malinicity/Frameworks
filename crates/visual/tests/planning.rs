//! Allocation behavior of the editor's painter-order planner, measured with
//! the allocation counter that this crate already uses.
#[path = "../../editor/src/graph/paint/layers.rs"]
mod layers;

use layers::{Cover, Extent, Planner, Surface};
use visual::graph::{Edit, GraphError, Kind, Node, NodeId, Position, Session};

fn surface(index: usize) -> Surface {
    let (x, y) = ((index % 100) as f32 * 37.0, (index / 100) as f32 * 41.0);
    let body = Extent {
        left: x,
        top: y,
        right: x + 180.0,
        bottom: y + 98.0,
    };
    Surface {
        paint: Extent {
            left: x - 7.0,
            top: y - 1.0,
            right: x + 187.0,
            bottom: y + 103.0,
        },
        text: Extent {
            left: x + 10.0,
            top: y + 4.0,
            right: x + 170.0,
            bottom: y + 94.0,
        },
        cover: Some(Cover { body, radius: 7.0 }),
        outlined: false,
    }
}

#[test]
fn warmed_planning_and_camera_queries_do_not_allocate() -> Result<(), GraphError> {
    const COUNT: usize = 10_000;
    let mut session = Session::new(COUNT, COUNT)?;
    for _ in 0..COUNT {
        session.apply(
            session.revision(),
            Edit::Add(Kind::Health, Position::new(0, 0)),
        )?;
    }
    let ids: Vec<NodeId> = session.graph().nodes().map(Node::id).collect();
    let surfaces: Vec<_> = (0..COUNT).map(surface).collect();
    let input = || ids.iter().copied().zip(surfaces.iter().copied());
    let mut planner = Planner::default();
    planner.rebuild(COUNT, input())?;

    let mut outcome = Ok(());
    let replanned = allocation_counter::measure(|| outcome = planner.rebuild(COUNT, input()));
    outcome?;
    assert_eq!(replanned.count_total, 0);

    let mut drawn = 0;
    let navigated = allocation_counter::measure(|| {
        for step in 0..200 {
            let offset = step as f32 * 19.0;
            let window = Extent {
                left: offset,
                top: offset,
                right: offset + 1600.0,
                bottom: offset + 900.0,
            };
            drawn += planner
                .placed()
                .chunk_by(|a, b| a.level == b.level)
                .flatten()
                .filter(|item| item.paint.intersects(window))
                .count();
        }
    });
    assert!(drawn > 0);
    assert_eq!(navigated.count_total, 0);
    Ok(())
}
