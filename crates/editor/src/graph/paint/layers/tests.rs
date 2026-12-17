use super::*;
use visual::graph::{Edit, Kind, Node, Position, Session};

fn surface(x: f32, y: f32, opaque: bool, outlined: bool) -> Surface {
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
        cover: opaque.then_some(Cover { body, radius: 7.0 }),
        outlined,
    }
}

fn ids(count: usize) -> Result<Vec<NodeId>, GraphError> {
    let mut session = Session::new(count, count)?;
    for _ in 0..count {
        session.apply(
            session.revision(),
            Edit::Add(Kind::Health, Position::new(0, 0)),
        )?;
    }
    Ok(session.graph().nodes().map(Node::id).collect())
}

/// Plans the surfaces and checks every pair against the painter contract.
fn plan(surfaces: &[Surface]) -> Result<Vec<Placed>, GraphError> {
    let ids = ids(surfaces.len())?;
    let mut planner = Planner::default();
    planner.rebuild(
        surfaces.len(),
        ids.iter().copied().zip(surfaces.iter().copied()),
    )?;
    let mut placed = planner.placed().to_vec();
    assert!(placed.is_sorted_by_key(|item| (item.level, item.order)));
    placed.sort_unstable_by_key(|item| item.order);
    assert!(placed.iter().map(|item| item.id).eq(ids.iter().copied()));
    for (index, (lower, below)) in placed.iter().zip(surfaces).enumerate() {
        if lower.text == Text::Covered {
            assert!(
                surfaces
                    .iter()
                    .skip(index + 1)
                    .filter_map(|other| other.cover)
                    .any(|cover| cover.hides(below.text))
            );
        }
        for (upper, above) in placed.iter().zip(surfaces).skip(index + 1) {
            if above.paint.intersects(below.paint) {
                assert!(upper.level >= lower.level);
            }
            if blocker(below, lower.text).is_some_and(|area| area.intersects(above.paint)) {
                assert!(upper.level > lower.level);
            }
        }
    }
    Ok(placed)
}

fn levels(placed: &[Placed]) -> u32 {
    placed
        .iter()
        .fold(0, |count, item| count.max(item.level + 1))
}

#[test]
fn disjoint_nodes_share_a_level() -> Result<(), GraphError> {
    assert_eq!(levels(&plan(&[])?), 0);
    let row: Vec<_> = (0..40)
        .map(|step| surface(step as f32 * 260.0, 0.0, true, false))
        .collect();
    assert_eq!(levels(&plan(&row)?), 1);
    Ok(())
}

#[test]
fn distinct_overlaps_beyond_sixty_four_keep_painter_order() -> Result<(), GraphError> {
    let chain: Vec<_> = (0..90)
        .map(|step| surface(step as f32 * 60.0, 0.0, true, false))
        .collect();
    let placed = plan(&chain)?;
    assert_eq!(levels(&placed), 90);
    assert!(placed.iter().all(|item| item.text == Text::Shown));
    Ok(())
}

#[test]
fn independent_pairs_do_not_add_up() -> Result<(), GraphError> {
    let pairs: Vec<_> = (0..140)
        .map(|step| {
            let x = (step / 2) as f32 * 700.0;
            surface(x + (step % 2) as f32 * 90.0, 0.0, true, false)
        })
        .collect();
    assert_eq!(levels(&plan(&pairs)?), 2);
    Ok(())
}

#[test]
fn fully_covered_text_adds_no_level() -> Result<(), GraphError> {
    let stack = vec![surface(40.0, 40.0, true, false); 90];
    let placed = plan(&stack)?;
    assert_eq!(levels(&placed), 1);
    let shown: Vec<_> = placed
        .iter()
        .filter(|item| item.text == Text::Shown)
        .map(|item| item.order)
        .collect();
    assert_eq!(shown, [89]);
    Ok(())
}

#[test]
fn translucent_bodies_hide_nothing() -> Result<(), GraphError> {
    let stack = vec![surface(40.0, 40.0, false, false); 80];
    let placed = plan(&stack)?;
    assert_eq!(levels(&placed), 80);
    assert!(placed.iter().all(|item| item.text == Text::Shown));
    Ok(())
}

#[test]
fn rounded_corners_do_not_hide_text() {
    let body = Extent {
        left: 0.0,
        top: 0.0,
        right: 100.0,
        bottom: 100.0,
    };
    let cover = Cover { body, radius: 7.0 };
    let text = |left, top, right, bottom| Extent {
        left,
        top,
        right,
        bottom,
    };
    assert!(cover.hides(text(7.0, 0.0, 93.0, 100.0)));
    assert!(cover.hides(text(0.0, 7.0, 100.0, 93.0)));
    assert!(!cover.hides(text(3.0, 3.0, 50.0, 50.0)));
    assert!(!cover.hides(text(50.0, 50.0, 97.0, 97.0)));
    assert!(!cover.hides(text(-1.0, 20.0, 50.0, 50.0)));
}

#[test]
fn pins_and_shadows_order_without_adding_levels() -> Result<(), GraphError> {
    // Paint bounds overlap while neither node reaches the other's text.
    let row: Vec<_> = (0..30)
        .map(|step| surface(step as f32 * 190.0, 0.0, true, false))
        .collect();
    assert_eq!(levels(&plan(&row)?), 1);
    Ok(())
}

#[test]
fn a_selection_outline_stays_below_the_node_that_covers_it() -> Result<(), GraphError> {
    let row = [
        surface(0.0, 0.0, true, true),
        surface(190.0, 0.0, true, false),
    ];
    let placed = plan(&row)?;
    assert!(
        placed
            .iter()
            .map(|item| item.level)
            .eq([0, 1].iter().copied())
    );
    Ok(())
}

#[test]
fn mixed_projections_satisfy_the_painter_contract() -> Result<(), GraphError> {
    let mut state = 0x9e37_79b9_u32;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state
    };
    let surfaces: Vec<_> = (0..900)
        .map(|_| {
            let x = (next() % 1400) as f32 - 500.0;
            let y = (next() % 900) as f32 - 300.0;
            let traits = next();
            surface(x, y, traits & 3 != 0, traits & 28 == 0)
        })
        .collect();
    plan(&surfaces)?;
    Ok(())
}

#[test]
fn exhausted_budgets_stay_conservative() -> Result<(), GraphError> {
    // More blockers in one cell than a single scan may inspect.
    let mut crowded: Vec<_> = (0..SCAN_BUDGET + 40)
        .map(|step| surface((step % 7) as f32, (step % 5) as f32, false, false))
        .collect();
    crowded.push(surface(3.0, 3.0, true, false));
    plan(&crowded)?;
    Ok(())
}

#[test]
fn replanning_reuses_reserved_storage() -> Result<(), GraphError> {
    let surfaces: Vec<_> = (0..600)
        .map(|step| {
            surface(
                (step % 30) as f32 * 40.0,
                (step / 30) as f32 * 30.0,
                true,
                false,
            )
        })
        .collect();
    let ids = ids(surfaces.len())?;
    let mut planner = Planner::default();
    let input = || ids.iter().copied().zip(surfaces.iter().copied());
    planner.rebuild(surfaces.len(), input())?;
    let reserved = planner.capacities();
    for _ in 0..5 {
        planner.rebuild(surfaces.len(), input())?;
        assert_eq!(planner.capacities(), reserved);
    }
    Ok(())
}
