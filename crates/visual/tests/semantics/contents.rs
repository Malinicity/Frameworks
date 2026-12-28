//! Tables and timelines: what they hold is kept, checked and changed whole.

use super::support::{Fixture, Made, Outcome, field, port};
use visual::authoring::{Authoring, Refactor};
use visual::graph::{Float, Kind, Literal, Pin, SymbolId};
use visual::semantic::{
    Clock, Curve, FOUND, Held, Lanes, Row, Table, Timeline, TrackSort, UPDATED,
};

fn real(value: f64) -> Made<Float> {
    Ok(Float::new(value).ok_or("no number")?)
}

fn lanes(values: &[f64]) -> Made<Lanes> {
    let mut held = Lanes::default();
    for (lane, value) in held.iter_mut().zip(values) {
        *lane = real(*value)?;
    }
    Ok(held)
}

/// A table of items with a price and a name, and two rows.
fn table(fixture: &mut Fixture) -> Made<(SymbolId, SymbolId)> {
    let item = fixture.declare(&Refactor::CreateStructure)?;
    let fields = vec![
        field("price", Literal::Integer(5)),
        field("label", Literal::Text("none".into())),
    ];
    fixture.plan_commit(&Refactor::SetFields { id: item, fields })?;
    let table = fixture.declare(&Refactor::CreateTable(item))?;
    let symbols = fixture.authoring.symbols();
    let fields = &symbols.structure(item).ok_or("no structure")?.fields;
    let [price, label] = fields.as_slice() else {
        return Err("two fields".into());
    };
    let row = |name: &str, fields: Vec<(SymbolId, Literal)>| Row {
        name: name.into(),
        value: Literal::Record {
            of: item,
            fields: fields.into(),
        },
    };
    let sword = vec![
        (price.id, Literal::Integer(90)),
        (label.id, Literal::Text("Sword".into())),
    ];
    let rows = vec![row("sword", sword), row("plain", Vec::new())];
    let what = Box::new(Held::Table(Table {
        of: item,
        rows,
        source: Default::default(),
    }));
    fixture.plan_commit(&Refactor::SetContent { id: table, what })?;
    Ok((item, table))
}

fn timeline(fixture: &mut Fixture) -> Made<SymbolId> {
    let class = fixture.declare(&Refactor::CreateClass)?;
    let id = fixture.declare(&Refactor::CreateTimeline(class))?;
    let mut held = Timeline::new(class);
    held.length = real(2.0)?;
    held.repeats = true;
    held.clock = Clock::Physics;
    let fade = held
        .add_track(TrackSort::Float, "fade")
        .map_err(|e| e.message())?;
    let tint = held
        .add_track(TrackSort::Color, "tint")
        .map_err(|e| e.message())?;
    let boom = held
        .add_track(TrackSort::Event, "boom")
        .map_err(|e| e.message())?;
    for (track, time, value) in [
        (fade, 2.0, vec![10.0]),
        (fade, 0.0, vec![0.0]),
        (tint, 1.0, vec![0.5, 0.25, 0.0, 1.0]),
        (boom, 1.0, vec![]),
        (boom, 1.0, vec![]),
    ] {
        let added = held.add_key(track, real(time)?, lanes(&value)?);
        added.map_err(|e| e.message())?;
    }
    for key in held.tracks.iter_mut().flat_map(|held| &mut held.keys) {
        if key.time == Float::ZERO {
            let (arrive, leave) = (lanes(&[1.5])?, lanes(&[-3.0])?);
            key.curve = Curve::Cubic { arrive, leave };
        }
    }
    let what = Box::new(Held::Timeline(held));
    fixture.plan_commit(&Refactor::SetContent { id, what })?;
    Ok(id)
}

#[test]
fn tables_and_timelines_are_written_and_read_the_same() -> Outcome {
    let mut fixture = Fixture::new()?;
    table(&mut fixture)?;
    timeline(&mut fixture)?;
    let again = fixture.reopened()?;
    assert_eq!(again.symbols, *fixture.authoring.symbols());
    Authoring::restore(&again).map_err(|error| error.message())?;
    Ok(())
}

#[test]
fn a_change_of_the_fields_says_every_value_the_rows_lose() -> Outcome {
    let mut fixture = Fixture::new()?;
    let (item, table) = table(&mut fixture)?;
    let ids: Vec<_> = {
        let held = fixture.authoring.symbols().structure(item);
        let fields = &held.ok_or("no structure")?.fields;
        fields.iter().map(|held| held.id).collect()
    };
    let [price, label] = ids.as_slice() else {
        return Err("two fields".into());
    };
    let fields = vec![
        port(Some(*price), "price", Literal::Text("free".into())),
        port(Some(*label), "label", Literal::Text("none".into())),
        field("weight", Literal::Integer(3)),
    ];
    let plan = fixture.plan(&Refactor::SetFields { id: item, fields })?;
    let cells: Vec<_> = plan.cells().iter().map(|c| (&*c.row, &*c.field)).collect();
    assert_eq!(cells, [("sword", "price")]);
    assert_eq!(plan.impact().values, 1);
    fixture.commit(plan)?;
    let symbols = fixture.authoring.symbols();
    let held = symbols.content(table).and_then(|held| held.table());
    let row = held.and_then(|held| held.row("sword")).ok_or("no row")?;
    let kept = Literal::Record {
        of: item,
        fields: [(*label, Literal::Text("Sword".into()))].into(),
    };
    assert_eq!(row.value, kept);
    assert_eq!(symbols.structure(item).ok_or("no structure")?.version, 3);
    fixture.undo()?;
    let held = fixture.authoring.symbols().structure(item);
    assert_eq!(held.ok_or("no structure")?.version, 2);
    Ok(())
}

#[test]
fn what_is_not_a_table_or_a_timeline_is_refused_and_changes_nothing() -> Outcome {
    let mut fixture = Fixture::new()?;
    let (_, table) = table(&mut fixture)?;
    let timeline = timeline(&mut fixture)?;
    let before = fixture.authoring.symbols().clone();
    let held = |id| before.content(id).map(|held| held.what.clone());
    let Some(Held::Table(rows)) = held(table) else {
        return Err("no table".into());
    };
    let Some(Held::Timeline(keys)) = held(timeline) else {
        return Err("no timeline".into());
    };
    let mut wrong = Vec::new();
    let mut twice = rows.clone();
    twice.rows.extend(rows.rows.first().cloned());
    wrong.push((table, Held::Table(twice)));
    let mut unnamed = rows;
    unnamed.rows.iter_mut().for_each(|row| row.name = "".into());
    wrong.push((table, Held::Table(unnamed)));
    let mut endless = keys.clone();
    endless.length = Float::ZERO;
    wrong.push((timeline, Held::Timeline(endless)));
    let mut outside = keys.clone();
    outside.length = Float::ONE;
    wrong.push((timeline, Held::Timeline(outside)));
    let mut together = keys.clone();
    for track in &mut together.tracks {
        track.keys.iter_mut().for_each(|key| key.time = Float::ONE);
    }
    wrong.push((timeline, Held::Timeline(together)));
    wrong.push((table, Held::Timeline(keys)));
    for (id, what) in wrong {
        let what = Box::new(what);
        assert!(fixture.plan(&Refactor::SetContent { id, what }).is_err());
    }
    assert_eq!(*fixture.authoring.symbols(), before);
    Ok(())
}

#[test]
fn a_track_gives_the_nearest_key_outside_and_its_curve_inside() -> Outcome {
    let mut held = Timeline::new(SymbolId::new(1));
    let track = held
        .add_track(TrackSort::Float, "v")
        .map_err(|e| e.message())?;
    for (time, value) in [(1.0, 2.0), (3.0, 6.0)] {
        let added = held.add_key(track, real(time)?, lanes(&[value])?);
        added.map_err(|e| e.message())?;
    }
    let mut track = held.track(track).ok_or("no track")?.clone();
    let at = |track: &visual::semantic::Track, time| track.at(time).first().copied();
    for (time, value) in [(0.0, 2.0), (1.0, 2.0), (2.0, 4.0), (3.0, 6.0), (9.0, 6.0)] {
        assert_eq!(at(&track, time), Some(value), "{time}");
    }
    for key in &mut track.keys {
        key.curve = Curve::Constant;
    }
    assert_eq!(at(&track, 2.9), Some(2.0));
    for key in &mut track.keys {
        key.curve = Curve::Cubic {
            arrive: Lanes::default(),
            leave: Lanes::default(),
        };
    }
    // Flat at both ends: slow, half way in the middle, slow.
    assert_eq!(at(&track, 2.0), Some(4.0));
    assert_eq!(at(&track, 1.5), Some(2.625));
    Ok(())
}

#[test]
fn the_nodes_of_both_follow_the_document() -> Outcome {
    let mut fixture = Fixture::new()?;
    let (_, table) = table(&mut fixture)?;
    let timeline = timeline(&mut fixture)?;
    let row = fixture.place(Kind::Row(table))?;
    fixture.place(Kind::Rows(table))?;
    // A timeline belongs to the objects of its class.
    let main = fixture.main;
    let symbols = fixture.authoring.symbols();
    assert!(symbols.visible(Kind::Timeline(timeline), main).is_err());
    let graph = fixture.authoring.session(main).ok_or("no graph")?.graph();
    let node = graph.node(row).ok_or("no node")?;
    assert!(node.output_type(FOUND).is_some() && node.output_type(Pin::Result).is_some());
    let contract = symbols.contract(Kind::Timeline(timeline), |_| None);
    let contract = contract.ok_or("no contract")?;
    let outs: Vec<_> = contract.outputs().iter().map(|pin| pin.label()).collect();
    assert_eq!(outs, ["Update", "Finished", "fade", "tint", "boom", "Time"]);
    assert!(contract.output(UPDATED).is_some());
    let copy = fixture.declare(&Refactor::Duplicate(timeline))?;
    let copies = fixture.authoring.symbols();
    let copied = copies.content(copy).and_then(|held| held.timeline());
    assert_eq!(copied.ok_or("no copy")?.next_key, 5);
    fixture.plan_commit(&Refactor::Delete(table))?;
    let graph = fixture.authoring.session(main).ok_or("no graph")?.graph();
    assert!(graph.node(row).is_none());
    Ok(())
}

#[test]
fn rows_are_read_from_a_spreadsheet_or_refused_cell_by_cell() -> Outcome {
    let mut fixture = Fixture::new()?;
    let (item, table) = table(&mut fixture)?;
    let symbols = fixture.authoring.symbols();
    let held = symbols.content(table).and_then(|held| held.table());
    let held = held.ok_or("no table")?;
    let read = |text: &str| symbols.read_rows(held, text);
    let shown = |rows: &[Row]| -> Vec<(String, String)> {
        let rows = rows.iter();
        rows.map(|row| (String::from(&*row.name), symbols.value_text(&row.value)))
            .collect()
    };
    let text = "\u{feff}Name;label;price\r\naxe;\"a; \"\"b\"\"\nc\";7\r\nbare;;\r\n;;\r\n";
    let rows = read(text).map_err(|_| "refused")?;
    assert_eq!(
        shown(&rows),
        [
            (
                String::from("axe"),
                String::from("{ price: 7, label: \"a; \\\"b\\\"\nc\" }")
            ),
            (String::from("bare"), String::from("{}")),
        ]
    );
    let faults = |text: &str| -> Vec<(usize, String, &'static str)> {
        let faults = read(text).err().into_iter().flatten();
        faults
            .map(|held| (held.row, String::from(&*held.column), held.fault.message()))
            .collect()
    };
    let wrong = "name,price,color,price\naxe,seven,red,1\naxe,1\n\u{1},2\nlong,1,,,x\n";
    let told: Vec<_> = faults(wrong)
        .into_iter()
        .map(|(row, column, _)| (row, column))
        .collect();
    let expected = [
        (1, "color"),
        (1, "price"),
        (2, "price"),
        (3, "name"),
        (4, "name"),
        (5, "x"),
    ];
    assert_eq!(told, expected.map(|(row, name)| (row, String::from(name))));
    assert_eq!(faults("name,price\naxe,\"1").len(), 1);
    assert_eq!(faults("").len(), 1);

    // What was read is applied whole, and one step back undoes it.
    let what = Box::new(Held::Table(Table {
        of: item,
        rows,
        source: Default::default(),
    }));
    fixture.plan_commit(&Refactor::SetContent { id: table, what })?;
    let count = |fixture: &Fixture| {
        let held = fixture.authoring.symbols().content(table);
        held.and_then(|held| held.table())
            .map(|held| held.rows.len())
    };
    assert_eq!(count(&fixture), Some(2));
    Ok(())
}
