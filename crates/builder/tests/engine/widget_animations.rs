//! A timeline that keys controls, played by the engine.

use crate::desk::Desk;
use crate::expect;
use crate::support::{Made, Outcome};
use visual::authoring::Refactor;
use visual::graph::Float;
use visual::semantic::{
    Clock, Curve, Held, Lanes, PartId, Timeline, TrackSort, WidgetClass, WidgetEdit,
    WidgetProperty, WidgetSignal,
};

/// A key: its time, the value of all the parts of its track and its curve.
type At = (f64, [f64; 4], Curve);

fn real(value: f64) -> Made<Float> {
    Ok(Float::new(value).ok_or("not a number")?)
}

fn keys(held: &mut Timeline, sort: TrackSort, name: &str, keys: [At; 2]) -> Outcome {
    let track = held.add_track(sort, name).map_err(|e| e.message())?;
    for (time, value, curve) in keys {
        let mut lanes = Lanes::default();
        for (lane, part) in lanes.iter_mut().zip(value) {
            *lane = real(part)?;
        }
        let added = held.add_key(track, real(time)?, lanes);
        let added = added.map_err(|e| e.message())?;
        let mut all = held.tracks.iter_mut().flat_map(|track| &mut track.keys);
        all.find(|key| key.id == added).ok_or("no key")?.curve = curve;
    }
    Ok(())
}

#[test]
fn a_keyed_timeline_moves_the_controls_of_its_widget_with_its_curves() -> Outcome {
    let mut desk = Desk::new(0x7a1)?;
    let class = desk.class("Hud", "Control")?;
    let widget = desk.fixture.declare(&Refactor::CreateWidget)?;
    let edit = WidgetEdit::Add {
        parent: PartId(1),
        at: None,
        class: WidgetClass::Button,
    };
    let made = desk
        .fixture
        .commit(&Refactor::EditWidget { id: widget, edit })?;
    let node = made.part.ok_or("no button")?;
    let play = desk.fixture.method(class, "on_play", vec![], vec![])?;
    let handled = WidgetProperty::Handler(WidgetSignal::Pressed, Some(play.id));
    for edit in [
        WidgetEdit::Rename {
            node,
            name: "Title".into(),
        },
        WidgetEdit::Set {
            node,
            property: handled,
        },
    ] {
        desk.fixture
            .commit(&Refactor::EditWidget { id: widget, edit })?;
    }
    let id = desk.fixture.declare(&Refactor::CreateTimeline(class))?;
    let name = "Appear".into();
    desk.fixture.commit(&Refactor::Rename { id, name })?;
    let mut held = Timeline::new(class);
    held.length = Float::ONE;
    // Each of these is a call of the engine that has to build.
    (held.repeats, held.starts, held.clock) = (true, true, Clock::Physics);
    let flat = real(0.0)?;
    let smooth = Curve::Cubic {
        arrive: [flat; 4],
        leave: [flat; 4],
    };
    let line = Curve::Linear;
    keys(
        &mut held,
        TrackSort::Plane,
        "Title__position",
        [(0.0, [0.0; 4], line), (1.0, [100.0, 50.0, 0.0, 0.0], line)],
    )?;
    keys(
        &mut held,
        TrackSort::Plane,
        "Title__scale",
        [
            (0.0, [1.0, 1.0, 0.0, 0.0], smooth),
            (1.0, [3.0, 3.0, 0.0, 0.0], smooth),
        ],
    )?;
    keys(
        &mut held,
        TrackSort::Color,
        "Title__modulate",
        [
            (0.0, [1.0, 0.0, 0.0, 1.0], Curve::Constant),
            (0.5, [0.0, 1.0, 0.0, 1.0], line),
        ],
    )?;
    keys(
        &mut held,
        TrackSort::Float,
        "Title__visible",
        [(0.0, [1.0, 0.0, 0.0, 0.0], line), (0.5, [0.0; 4], line)],
    )?;
    let what = Box::new(Held::Timeline(held));
    desk.fixture.commit(&Refactor::SetContent { id, what })?;
    let printed = desk.play("game-project-keyed", "keyed", &[])?;
    expect(
        &printed,
        &[
            "AT 25.00 12.50 1.31 1.00 0.00 true",
            "AT 75.00 37.50 2.69 0.00 1.00 false",
        ],
    );
    Ok(())
}
