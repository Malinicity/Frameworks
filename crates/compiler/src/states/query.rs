//! Queries written as the Rust of the query runtime: one arm per test, in the
//! order that runs the cheap ones first.

use super::code::{arms, method};
use super::parts::{self, part};
use super::{Mark, Marked};
use crate::emit::quoted;
use crate::fnv::Fnv;
use crate::origin::{Part, PartKind};
use visual::graph::{Float, SymbolId};
use visual::semantic::{Measure, Query, QueryCurve, QueryGenerator, QueryPick, QueryTest};

fn real(value: f64) -> String {
    let mut out = value.to_string();
    out.push_str("_f64");
    out
}

const fn curve(curve: QueryCurve) -> &'static str {
    match curve {
        QueryCurve::Linear => "Curve::Linear",
        QueryCurve::Inverse => "Curve::Inverse",
        QueryCurve::Square => "Curve::Square",
        QueryCurve::Constant => "Curve::Constant",
    }
}

/// The body of the arm of one test.
fn test(held: &QueryTest, volume: bool) -> String {
    let from = if held.from_target {
        "context.asked.target"
    } else {
        "context.asked.origin"
    };
    let (low, high, weight) = (
        real(held.low.get()),
        real(held.high.get()),
        real(held.weight.get()),
    );
    let range = [&low, ", ", &high, ", ", curve(held.curve), ", ", &weight].concat();
    let rated = |value: &str| ["Context::rated(", value, ", ", &range, ")"].concat();
    match held.what {
        Measure::Distance => rated(&["distance(", from, ", at.at)"].concat()),
        Measure::Height => rated(&["rise(", from, ", at.at)"].concat()),
        Measure::Path => ["context.walked(", from, ", at.at, ", &range, ")"].concat(),
        // The two heights are of the point and of who looks, as in Unreal.
        Measure::Visible if volume => [
            "context.seen(raised(",
            from,
            ", ",
            &high,
            "), raised(at.at, ",
            &low,
            "))",
        ]
        .concat(),
        Measure::Visible => ["context.seen(", from, ", at.at)"].concat(),
        Measure::Free => ["context.free(at.at, ", &low, ")"].concat(),
        Measure::Project => String::from("context.projected(at)"),
    }
}

/// The group a query looks at, when something of it reads a target. A query
/// that reads none is asked without one, as an empty context in Unreal affects
/// only the test that needs it.
fn about(held: &Query) -> &str {
    let around = matches!(held.generator, QueryGenerator::Around { .. });
    let read = held.tests.iter().any(|test| {
        let elsewhere = matches!(test.what, Measure::Free | Measure::Project);
        test.from_target && !elsewhere
    });
    if around || read { &held.targets } else { "" }
}

fn generator(held: QueryGenerator) -> String {
    let number = |value: Float| real(value.get());
    let (kind, parts): (&str, Vec<(&str, String)>) = match held {
        QueryGenerator::Ring { radius, count } => (
            "Ring",
            vec![("radius", number(radius)), ("count", count.to_string())],
        ),
        QueryGenerator::Annulus {
            inner,
            outer,
            rings,
            per_ring,
        } => (
            "Annulus",
            vec![
                ("inner", number(inner)),
                ("outer", number(outer)),
                ("rings", rings.to_string()),
                ("per_ring", per_ring.to_string()),
            ],
        ),
        QueryGenerator::Grid { spacing, half } => (
            "Grid",
            vec![("spacing", number(spacing)), ("half", half.to_string())],
        ),
        QueryGenerator::Cone {
            radius,
            degrees,
            rings,
            per_ring,
        } => (
            "Cone",
            vec![
                ("radius", number(radius)),
                ("half_angle", [&number(degrees), ".to_radians()"].concat()),
                ("rings", rings.to_string()),
                ("per_ring", per_ring.to_string()),
            ],
        ),
        QueryGenerator::Around { radius, per_target } => (
            "Around",
            vec![
                ("radius", number(radius)),
                ("per_target", per_target.to_string()),
            ],
        ),
    };
    let parts: Vec<String> = parts
        .iter()
        .map(|(name, value)| [*name, ": ", value].concat())
        .collect();
    ["Generator::", kind, " { ", &parts.join(", "), " }"].concat()
}

fn pick(held: QueryPick) -> String {
    match held {
        QueryPick::Best => String::from("Pick::Best"),
        QueryPick::Top(count) => ["Pick::TopK(", &count.to_string(), ")"].concat(),
        QueryPick::Random(percent) => ["Pick::RandomTop(", &percent.to_string(), ")"].concat(),
    }
}

/// What a saved tree that runs the query depends on.
pub(super) fn hash(query: &Query) -> u64 {
    let mut hash = Fnv::new();
    hash.field(&[u8::from(query.volume)]);
    hash.field(query.targets.as_bytes());
    hash.number(u128::from(query.mask));
    hash.field(generator(query.generator).as_bytes());
    for (held, _) in query.effective() {
        hash.field(test(held, query.volume).as_bytes());
    }
    hash.field(pick(query.pick).as_bytes());
    hash.finish()
}

fn line(value: &str) -> String {
    ["        ", value, "\n"].concat()
}

/// The module of one query and the lines of it written for each test.
pub(super) fn query(module: &str, id: SymbolId, name: &str, held: &Query) -> (String, Vec<Mark>) {
    let tests: Vec<&QueryTest> = held.effective().map(|(test, _)| test).collect();
    // A stage runs where it is cheapest; its lines are of the test as written.
    let authored = |wanted: &QueryTest| {
        let mut tests = held.tests.iter();
        tests.position(|test| std::ptr::eq(test, wanted))
    };
    let marked = |wanted: &QueryTest, written: String| match authored(wanted) {
        Some(at) => part(PartKind::Test, 0, at, &written),
        None => written,
    };
    let costs: Vec<(String, String)> = tests
        .iter()
        .enumerate()
        .filter_map(|(at, held)| {
            let cost = match (held.what, held.what.class()) {
                (Measure::Project, _) => "costs.project",
                (_, 1) => "costs.overlap",
                (_, 2) => "costs.ray",
                (_, 3) => "costs.path",
                _ => return None,
            };
            Some((at.to_string(), marked(held, String::from(cost))))
        })
        .collect();
    let costed = if costs.is_empty() {
        String::from("        let _ = stage;\n        costs.point\n")
    } else {
        arms("stage", costs, "costs.point")
    };
    let steps: Vec<(String, String)> = tests
        .iter()
        .enumerate()
        .map(|(at, stage)| (at.to_string(), marked(stage, test(stage, held.volume))))
        .collect();
    let step = if steps.is_empty() {
        String::from("        let _ = (stage, at, context);\n        Verdict::Keep\n")
    } else {
        arms("stage", steps, "Verdict::Keep")
    };
    let labels: Vec<(String, String)> = tests
        .iter()
        .enumerate()
        .map(|(at, held)| (at.to_string(), marked(held, quoted(held.what.word()))))
        .collect();
    let labelled = if labels.is_empty() {
        String::from("        let _ = stage;\n        \"\"\n")
    } else {
        arms("stage", labels, "\"\"")
    };
    let space = if held.volume {
        "Space::Volume"
    } else {
        "Space::Plane"
    };
    let body = [
        method("name(&self) -> &'static str", &line(&quoted(name))),
        method("hash(&self) -> u64", &line(&hash(held).to_string())),
        method("space(&self) -> Space", &line(space)),
        method(
            "generator(&self) -> Generator",
            &line(&generator(held.generator)),
        ),
        method("pick(&self) -> Pick", &line(&pick(held.pick))),
        method("mask(&self) -> u32", &line(&held.mask.to_string())),
        method("about(&self) -> &'static str", &line(&quoted(about(held)))),
        method("stages(&self) -> u8", &line(&tests.len().to_string())),
        method("label(&self, stage: u8) -> &'static str", &labelled),
        method("cost(&self, stage: u8, costs: &Costs) -> u32", &costed),
        method(
            "step(&self, stage: u8, at: &mut Point, context: &mut Context<'_>) -> Verdict",
            &step,
        ),
    ]
    .concat();
    let mut uses = vec![
        "Context",
        "Costs",
        "Generator",
        "Pick",
        "Point",
        "QueryCode",
        "Space",
        "Verdict",
    ];
    let named = [
        ("Curve", "Curve::"),
        ("distance", "distance("),
        ("raised", "raised("),
        ("rise", "rise("),
    ];
    uses.extend(
        named
            .iter()
            .filter(|(_, seen)| body.contains(seen))
            .map(|(word, _)| *word),
    );
    uses.sort_unstable();
    let written = [
        "pub mod ",
        module,
        " {\n    use states_core::query::{",
        &uses.join(", "),
        "};\n\npub struct Query;\n\nimpl QueryCode for Query {\n",
        body.trim_end(),
        "\n}\n}\n\n",
    ]
    .concat();
    let (written, lines) = parts::cut(&written);
    let marks = lines.into_iter().filter_map(|line| {
        Some(Mark {
            at: line.at,
            tree: id,
            what: Marked::Part(Part {
                kind: line.kind,
                id: held.tests.get(line.place)?.id,
                state: 0,
                at: u16::try_from(line.place).ok()?,
            }),
        })
    });
    (written, marks.collect())
}
