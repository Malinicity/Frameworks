use super::{Area, Areas, Grip, ONLY_GROWS, PLACED, ROOT, WidgetGesture};
use crate::semantic::content::PartId;
use crate::semantic::{Widget, WidgetClass, WidgetEdit};

const CANVAS: Area = Area {
    x: 0.0,
    y: 0.0,
    width: 800.0,
    height: 600.0,
};
const ROOT_ID: PartId = PartId(1);

fn area(x: f64, y: f64, width: f64, height: f64) -> Area {
    Area {
        x,
        y,
        width,
        height,
    }
}

fn add(widget: &mut Widget, parent: PartId, class: WidgetClass) -> Option<PartId> {
    let edit = WidgetEdit::Add {
        parent,
        at: None,
        class,
    };
    widget.apply(&edit).ok().flatten()
}

/// A free button, and a row of two labels below it.
fn made() -> Option<(Widget, Areas, [PartId; 4])> {
    let mut widget = Widget::default();
    let button = add(&mut widget, ROOT_ID, WidgetClass::Button)?;
    let row = add(&mut widget, ROOT_ID, WidgetClass::HBox)?;
    let first = add(&mut widget, row, WidgetClass::Label)?;
    let second = add(&mut widget, row, WidgetClass::Label)?;
    let areas = Areas::from([
        (ROOT_ID, CANVAS),
        (button, area(0.0, 0.0, 40.0, 30.0)),
        (row, area(100.0, 100.0, 100.0, 20.0)),
        (first, area(100.0, 100.0, 50.0, 20.0)),
        (second, area(150.0, 100.0, 50.0, 20.0)),
    ]);
    Some((widget, areas, [button, row, first, second]))
}

fn done(
    widget: &mut Widget,
    areas: &Areas,
    gesture: WidgetGesture,
    grid: Option<f64>,
) -> Result<bool, &'static str> {
    let Some(edit) = widget.arrange(areas, CANVAS, gesture, grid)? else {
        return Ok(false);
    };
    widget.apply(&edit).map_err(|_| "not applied")?;
    Ok(true)
}

fn offsets(widget: &Widget, node: PartId) -> Option<[f64; 4]> {
    let held = widget.node(node)?.offsets;
    Some([held.left, held.top, held.right, held.bottom].map(|side| side.get()))
}

#[test]
fn a_free_control_moves_by_its_offsets_and_snaps_to_the_grid() -> Result<(), &'static str> {
    let (mut widget, areas, [button, ..]) = made().ok_or("not made")?;
    let gesture = WidgetGesture::Move {
        node: button,
        by: [27.0, 44.0],
        pointer: [30.0, 60.0],
    };
    assert!(done(&mut widget, &areas, gesture, Some(20.0))?);
    assert_eq!(offsets(&widget, button), Some([20.0, 40.0, 20.0, 40.0]));
    let root = WidgetGesture::Move {
        node: ROOT_ID,
        by: [5.0, 5.0],
        pointer: [5.0, 5.0],
    };
    assert_eq!(done(&mut widget, &areas, root, None), Err(ROOT));
    Ok(())
}

#[test]
fn a_resize_keeps_the_far_side_and_stops_at_the_minimum() -> Result<(), &'static str> {
    let (mut widget, areas, [button, ..]) = made().ok_or("not made")?;
    let grip = Grip {
        right: true,
        ..Grip::default()
    };
    let gesture = WidgetGesture::Resize {
        node: button,
        grip,
        by: [10.0, 9.0],
    };
    assert!(done(&mut widget, &areas, gesture, None)?);
    assert_eq!(offsets(&widget, button), Some([0.0, 0.0, 50.0, 0.0]));
    let left = WidgetGesture::Resize {
        node: button,
        grip: Grip {
            left: true,
            ..Grip::default()
        },
        by: [500.0, 0.0],
    };
    assert!(done(&mut widget, &areas, left, None)?);
    assert_eq!(offsets(&widget, button), Some([40.0, 0.0, 40.0, 0.0]));
    Ok(())
}

#[test]
fn a_contained_control_reorders_leaves_or_is_refused() -> Result<(), &'static str> {
    let (mut widget, areas, [button, row, first, second]) = made().ok_or("not made")?;
    let order = |widget: &Widget| widget.children(row).map(|node| node.id).collect::<Vec<_>>();
    let still = WidgetGesture::Move {
        node: first,
        by: [10.0, 0.0],
        pointer: [130.0, 110.0],
    };
    assert_eq!(done(&mut widget, &areas, still, None), Err(PLACED));
    let past = WidgetGesture::Move {
        node: first,
        by: [80.0, 0.0],
        pointer: [190.0, 110.0],
    };
    assert!(done(&mut widget, &areas, past, None)?);
    assert_eq!(order(&widget), [second, first]);
    let grip = Grip {
        left: true,
        ..Grip::default()
    };
    let wider = WidgetGesture::Resize {
        node: first,
        grip,
        by: [-5.0, 0.0],
    };
    assert_eq!(done(&mut widget, &areas, wider, None), Err(ONLY_GROWS));
    let out = WidgetGesture::Move {
        node: second,
        by: [150.0, 200.0],
        pointer: [300.0, 310.0],
    };
    assert!(done(&mut widget, &areas, out, None)?);
    assert_eq!(
        widget.node(second).and_then(|held| held.parent),
        Some(ROOT_ID)
    );
    assert_eq!(offsets(&widget, second), Some([300.0, 300.0, 350.0, 320.0]));
    let into = WidgetGesture::Move {
        node: button,
        by: [100.0, 100.0],
        pointer: [105.0, 110.0],
    };
    assert!(done(&mut widget, &areas, into, None)?);
    assert_eq!(order(&widget), [button, first]);
    Ok(())
}

#[test]
fn a_new_control_lands_where_it_is_dropped_and_an_arrow_shifts_it() -> Result<(), &'static str> {
    let (mut widget, areas, [_, row, ..]) = made().ok_or("not made")?;
    let gesture = WidgetGesture::Add {
        class: WidgetClass::Panel,
        pointer: [401.0, 199.0],
    };
    assert!(done(&mut widget, &areas, gesture, Some(20.0))?);
    let made = widget
        .nodes
        .last()
        .map(|node| node.id)
        .ok_or("no control")?;
    assert_eq!(offsets(&widget, made), Some([400.0, 200.0, 440.0, 240.0]));
    let nudge = WidgetGesture::Nudge {
        node: made,
        by: [-4.0, 0.0],
    };
    assert!(done(&mut widget, &areas, nudge, None)?);
    assert_eq!(offsets(&widget, made), Some([396.0, 200.0, 436.0, 240.0]));
    let into = WidgetGesture::Add {
        class: WidgetClass::Button,
        pointer: [101.0, 101.0],
    };
    assert!(done(&mut widget, &areas, into, None)?);
    // Before the first label, whose middle the pointer is left of.
    let first = widget.children(row).next().map(|node| node.class);
    assert_eq!(first, Some(WidgetClass::Button));
    Ok(())
}

#[test]
fn an_outline_follows_the_offsets_changed_since_the_picture() -> Result<(), &'static str> {
    let (mut widget, areas, [button, ..]) = made().ok_or("not made")?;
    let built = widget.clone();
    let gesture = WidgetGesture::Move {
        node: button,
        by: [7.0, 3.0],
        pointer: [10.0, 10.0],
    };
    assert!(done(&mut widget, &areas, gesture, None)?);
    let placed = widget.placed(&built, &areas, CANVAS);
    assert_eq!(placed.get(&button), Some(&area(7.0, 3.0, 40.0, 30.0)));
    Ok(())
}

#[test]
fn a_grid_orders_by_cells_and_a_scroll_holds_one_control() -> Result<(), &'static str> {
    let mut widget = Widget::default();
    let grid = add(&mut widget, ROOT_ID, WidgetClass::Grid).ok_or("no grid")?;
    let columns = WidgetEdit::Set {
        node: grid,
        property: crate::semantic::WidgetProperty::Columns(2),
    };
    widget.apply(&columns).map_err(|_| "no columns")?;
    let mut cells = Vec::new();
    for _ in 0..3 {
        cells.push(add(&mut widget, grid, WidgetClass::Label).ok_or("no cell")?);
    }
    let [first, second, third] = cells[..] else {
        return Err("three cells");
    };
    let scroll = add(&mut widget, ROOT_ID, WidgetClass::Scroll).ok_or("no scroll")?;
    add(&mut widget, scroll, WidgetClass::Label).ok_or("no page")?;
    let areas = Areas::from([
        (ROOT_ID, CANVAS),
        (grid, area(0.0, 0.0, 100.0, 40.0)),
        (first, area(0.0, 0.0, 50.0, 20.0)),
        (second, area(50.0, 0.0, 50.0, 20.0)),
        (third, area(0.0, 20.0, 50.0, 20.0)),
        (scroll, area(200.0, 0.0, 100.0, 100.0)),
    ]);
    // Down a row is as many places on as there are columns.
    let down = WidgetGesture::Nudge {
        node: first,
        by: [0.0, 1.0],
    };
    let edit = widget.arrange(&areas, CANVAS, down, None)?;
    assert_eq!(edit, Some(WidgetEdit::Reorder { node: first, to: 2 }));
    let dragged = WidgetGesture::Move {
        node: third,
        by: [50.0, -20.0],
        pointer: [40.0, 10.0],
    };
    let edit = widget.arrange(&areas, CANVAS, dragged, None)?;
    assert_eq!(edit, Some(WidgetEdit::Reorder { node: third, to: 1 }));
    let dropped = WidgetGesture::Add {
        class: WidgetClass::Button,
        pointer: [250.0, 50.0],
    };
    assert!(widget.arrange(&areas, CANVAS, dropped, None).is_err());
    Ok(())
}
