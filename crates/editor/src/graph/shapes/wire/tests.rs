use super::*;

fn shape(from: (f32, f32), to: (f32, f32)) -> WireShape {
    WireShape {
        from: Point::new(from.0, from.1),
        to: Point::new(to.0, to.1),
        color: Color::WHITE,
    }
}

fn near(a: Point, b: Point) -> bool {
    distance(a, b) < 0.01
}

/// The largest bend between two consecutive runs, in the cosine of the turn
/// (1 is straight on, 0 a right angle, below 0 a turn back).
fn sharpest_turn(line: &Line) -> f32 {
    let mut worst = 1.0_f32;
    for window in line.points().windows(3) {
        let (a, b) = (window[1] - window[0], window[2] - window[1]);
        let (la, lb) = (
            (a.x * a.x + a.y * a.y).sqrt(),
            (b.x * b.x + b.y * b.y).sqrt(),
        );
        if la > 0.01 && lb > 0.01 {
            worst = worst.min((a.x * b.x + a.y * b.y) / (la * lb));
        }
    }
    worst
}

#[test]
fn a_wire_meets_both_pins_whichever_way_it_runs() {
    for wire in [
        shape((10.0, 10.0), (300.0, 120.0)),
        shape((300.0, 120.0), (10.0, 10.0)),
        shape((10.0, 80.0), (300.0, 80.0)),
        shape((200.0, 50.0), (190.0, 50.0)),
    ] {
        assert!(near(wire.at(0.0), wire.from));
        assert!(near(wire.at(1.0), wire.to));
    }
}

#[test]
fn a_wire_leaves_and_enters_horizontally() {
    let wire = shape((10.0, 10.0), (300.0, 120.0));
    let line = Route::new(wire.from, wire.to).rounded();
    let points = line.points();
    assert!(points.len() > 4, "the corners are curves, not points");
    assert_eq!(points[1].y, wire.from.y);
    assert_eq!(points[points.len() - 2].y, wire.to.y);
}

#[test]
fn corners_are_round_not_sharp() {
    for wire in [
        shape((10.0, 10.0), (300.0, 120.0)),
        shape((300.0, 120.0), (10.0, 10.0)),
        shape((200.0, 50.0), (190.0, 50.0)),
    ] {
        let line = Route::new(wire.from, wire.to).rounded();
        // A right angle is walked in six steps: none of them turns more than
        // forty degrees.
        assert!(sharpest_turn(&line) > 0.76, "{:?}", sharpest_turn(&line));
    }
}

#[test]
fn a_wire_that_turns_back_goes_over_both_ends() {
    let wire = shape((200.0, 50.0), (190.0, 50.0));
    let bounds = wire.bounds();
    assert!(bounds.y < 50.0 - LOOP_CLEARANCE + WIRE_PADDING);
    let highest = (0..=20)
        .map(|step| wire.at(step as f32 / 20.0).y)
        .fold(f32::INFINITY, f32::min);
    assert!(highest <= 50.0 - LOOP_CLEARANCE + 0.01);
}

#[test]
fn outputs_at_different_heights_run_in_different_lanes() {
    let lane = |y: f32| {
        let route = Route::new(Point::new(0.0, y), Point::new(400.0, y + 100.0));
        route.corners()[1].x
    };
    assert_ne!(lane(10.0), lane(16.0));
    assert_eq!(lane(10.0), lane(10.0));
}

#[test]
fn a_wire_is_hit_near_its_run_and_not_far_from_it() {
    let wire = shape((10.0, 10.0), (300.0, 120.0));
    let on_it = wire.at(0.5);
    assert!(wire.hit_distance(on_it, 4.0).is_some());
    assert!(
        wire.hit_distance(Point::new(on_it.x + 40.0, on_it.y), 4.0)
            .is_none()
    );
    assert!(wire.hit_distance(Point::new(900.0, 900.0), 4.0).is_none());
}
