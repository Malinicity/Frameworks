//! Tables and timelines as constant data.

use super::names::Names;
use super::serve::uses;
use super::ty;
use super::writer::Writer;
use crate::aid::Aid;
use crate::ir::{Program, Table, Timeline};
use std::collections::BTreeSet;
use visual::semantic::{Curve, Key, Lanes, TrackSort};

/// How many rows one function makes: a function that made thousands would
/// need room on the stack for all of them.
const TOGETHER: usize = 32;

pub(super) fn write(w: &mut Writer, program: &Program, names: &Names<'_>) {
    for table in &program.tables {
        if uses(program, table.id, Aid::Row) {
            rows(w, names, table);
        }
        if uses(program, table.id, Aid::Rows) {
            names_of(w, names, table);
        }
    }
    let mut seen = BTreeSet::new();
    for timeline in program.built().flat_map(|class| &class.timelines) {
        if seen.insert(timeline.id) {
            shape(w, names, timeline);
        }
    }
    w.head("Tables and timelines of the documents.");
}

fn rows(w: &mut Writer, names: &Names<'_>, table: &Table) {
    let (name, of) = (names.table(table.id), names.structure_path(table.of));
    let mut sorted: Vec<_> = table.rows.iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    let groups = sorted.chunks(TOGETHER);
    w.open(&["pub fn ", &name, "(name: &str) -> (bool, ", &of, ") {"].concat());
    let start = ty::constant(names, &table.start);
    if sorted.is_empty() {
        w.line("let _ = name;");
        w.line(&["(false, ", &start, ")"].concat());
        w.close("}");
        w.line("");
        return;
    }
    w.open(&["const NAMES: [&str; ", &sorted.len().to_string(), "] = ["].concat());
    for (name, _) in &sorted {
        w.line(&[&ty::quoted(name), ","].concat());
    }
    w.close("];");
    w.open("let found = NAMES.binary_search(&name).ok().and_then(|at| match at / 32 {");
    for at in 0..groups.len() {
        let at = at.to_string();
        w.line(&[&at, " => ", &name, "_", &at, "(at),"].concat());
    }
    w.line("_ => None,");
    w.close("});");
    w.open("match found {");
    w.line("Some(held) => (true, held),");
    w.line(&["None => (false, ", &start, "),"].concat());
    w.close("}");
    w.close("}");
    w.line("");
    for (group, held) in sorted.chunks(TOGETHER).enumerate() {
        let part = [name.as_str(), "_", &group.to_string()].concat();
        w.open(&["fn ", &part, "(at: usize) -> Option<", &of, "> {"].concat());
        w.open("Some(match at {");
        for (index, (_, value)) in held.iter().enumerate() {
            let at = (group * TOGETHER + index).to_string();
            w.line(&[&at, " => ", &ty::constant(names, value), ","].concat());
        }
        w.line("_ => return None,");
        w.close("})");
        w.close("}");
        w.line("");
    }
}

fn names_of(w: &mut Writer, names: &Names<'_>, table: &Table) {
    let name = names.table(table.id);
    w.open(&["pub fn ", &name, "_names() -> Vec<String> {"].concat());
    w.open("[");
    for (name, _) in &table.rows {
        w.line(&[&ty::quoted(name), ","].concat());
    }
    w.close("]");
    w.line(".map(String::from)");
    w.line(".into()");
    w.close("}");
    w.line("");
}

fn lanes(held: &Lanes) -> String {
    let each = held.iter().map(|lane| ty::float(lane.get()));
    let each: Vec<String> = each.collect();
    ["[", &each.join(", "), "]"].concat()
}

fn key(held: &Key) -> String {
    let curve = match &held.curve {
        Curve::Constant => String::from("Constant"),
        Curve::Linear => String::from("Linear"),
        Curve::Cubic { arrive, leave } => {
            ["Cubic(", &lanes(arrive), ", ", &lanes(leave), ")"].concat()
        }
    };
    let (time, value) = (ty::float(held.time.get()), lanes(&held.value));
    let start = ["crate::timelines::Key { time: ", &time, ", value: ", &value];
    let rest = [", curve: crate::timelines::Curve::", &curve, " },"];
    [start.concat(), rest.concat()].concat()
}

/// Every event with when it is, in the order a way passes them. Those of one
/// moment keep the order they are stored in.
fn events(timeline: &Timeline, backward: bool) -> String {
    let tracks = timeline.held.tracks.iter();
    let tracks = tracks.filter(|track| track.sort == TrackSort::Event);
    let mut all: Vec<_> = tracks
        .flat_map(|track| track.keys.iter().map(|key| (key.time, track.id)))
        .collect();
    all.sort_by(|(a, _), (b, _)| {
        let (a, b) = if backward { (b, a) } else { (a, b) };
        a.get().total_cmp(&b.get())
    });
    let each = all
        .into_iter()
        .map(|(time, track)| ["(", &ty::float(time.get()), ", ", &track.to_string(), ")"].concat());
    let each: Vec<String> = each.collect();
    ["&[", &each.join(", "), "]"].concat()
}

fn shape(w: &mut Writer, names: &Names<'_>, timeline: &Timeline) {
    let held = &timeline.held;
    w.open_at(
        timeline.site,
        &[
            "pub static ",
            &names.timeline(timeline.id),
            ": crate::timelines::Shape = crate::timelines::Shape {",
        ]
        .concat(),
    );
    w.line(&["length: ", &ty::float(held.length.get()), ","].concat());
    w.line(&["repeats: ", &held.repeats.to_string(), ","].concat());
    w.line(&["forward: ", &events(timeline, false), ","].concat());
    w.line(&["backward: ", &events(timeline, true), ","].concat());
    w.open("tracks: &[");
    for track in &held.tracks {
        w.open("&[");
        if track.sort != TrackSort::Event {
            for held in &track.keys {
                w.line(&key(held));
            }
        }
        w.close("],");
    }
    w.close("],");
    w.close("};");
    w.line("");
}
