//! Values of the engine as Rust: constants, parts and operators.

use super::imports::{Imports, Need};
use super::stmt::Cx;
use crate::ir::{Atom, Rvalue};
use crate::live::Set;
use visual::graph::{Builtin, Form, Operator, Parts};

/// A single-precision number, by its bits: the nearest one to `value`.
fn single(value: f64) -> String {
    let bits = (value as f32).to_bits();
    ["f32::from_bits(", &bits.to_string(), ")"].concat()
}

/// The value of `of` whose numbers, in their stored order, are `items`.
fn composed(of: Builtin, items: &[String]) -> String {
    let path = super::cross::builtin(of);
    let vector = |size: usize, items: &[String]| -> Vec<String> {
        let name = ["godot::builtin::Vector", &size.to_string(), "::new("].concat();
        let each = |part: &[String]| [&name, part.join(", ").as_str(), ")"].concat();
        items.chunks(size).map(each).collect()
    };
    let call =
        |verb: &str, items: &[String]| [&path, "::", verb, "(", &items.join(", "), ")"].concat();
    match of {
        Builtin::Color => call("from_rgba", items),
        Builtin::Rect2 | Builtin::Rect2i => call("from_components", items),
        Builtin::Transform2D => call("from_cols", &vector(2, items)),
        Builtin::Transform3D | Builtin::Basis => call("from_cols", &vector(3, items)),
        Builtin::Projection => call("from_cols", &vector(4, items)),
        Builtin::Aabb => call("new", &vector(3, items)),
        Builtin::Plane => {
            let mut args = vector(3, items);
            args.truncate(1);
            args.extend(items.last().cloned());
            call("new", &args)
        }
        _ => call("new", items),
    }
}

/// A constant of a type of the engine.
pub(super) fn constant(of: Builtin, parts: &Parts) -> String {
    let items: Vec<String> = match parts {
        Parts::Nothing => {
            let name = if of == Builtin::Rid {
                "::Invalid"
            } else {
                "::invalid()"
            };
            return [&super::cross::builtin(of), name].concat();
        }
        Parts::Text(text) => {
            let verb = if of == Builtin::NodePath {
                "path"
            } else {
                "name"
            };
            return ["crate::support::", verb, "(", &super::ty::quoted(text), ")"].concat();
        }
        Parts::Reals(held) => held.iter().map(|part| single(part.get())).collect(),
        Parts::Wholes(held) => held.iter().map(|part| part.to_string()).collect(),
    };
    composed(of, &items)
}

/// Where the binding keeps the component `at` of a value of `of`.
fn place(of: Builtin, at: u8) -> Option<&'static str> {
    const AXES: [&str; 4] = [".x", ".y", ".z", ".w"];
    const RECT: [&str; 4] = [".position.x", ".position.y", ".size.x", ".size.y"];
    const FLAT: [&str; 6] = [".a.x", ".a.y", ".b.x", ".b.y", ".origin.x", ".origin.y"];
    const BASIS: [&str; 9] = [
        ".col_a().x",
        ".col_a().y",
        ".col_a().z",
        ".col_b().x",
        ".col_b().y",
        ".col_b().z",
        ".col_c().x",
        ".col_c().y",
        ".col_c().z",
    ];
    const SPACE: [&str; 12] = [
        ".basis.col_a().x",
        ".basis.col_a().y",
        ".basis.col_a().z",
        ".basis.col_b().x",
        ".basis.col_b().y",
        ".basis.col_b().z",
        ".basis.col_c().x",
        ".basis.col_c().y",
        ".basis.col_c().z",
        ".origin.x",
        ".origin.y",
        ".origin.z",
    ];
    const BOX: [&str; 6] = [
        ".position.x",
        ".position.y",
        ".position.z",
        ".size.x",
        ".size.y",
        ".size.z",
    ];
    const PLANE: [&str; 4] = [".normal.x", ".normal.y", ".normal.z", ".d"];
    const COLOR: [&str; 4] = [".r", ".g", ".b", ".a"];
    const COLUMNS: [&str; 16] = [
        ".cols[0].x",
        ".cols[0].y",
        ".cols[0].z",
        ".cols[0].w",
        ".cols[1].x",
        ".cols[1].y",
        ".cols[1].z",
        ".cols[1].w",
        ".cols[2].x",
        ".cols[2].y",
        ".cols[2].z",
        ".cols[2].w",
        ".cols[3].x",
        ".cols[3].y",
        ".cols[3].z",
        ".cols[3].w",
    ];
    let places: &[&str] = match of {
        Builtin::Rect2 | Builtin::Rect2i => &RECT,
        Builtin::Transform2D => &FLAT,
        Builtin::Basis => &BASIS,
        Builtin::Transform3D => &SPACE,
        Builtin::Aabb => &BOX,
        Builtin::Plane => &PLANE,
        Builtin::Color => &COLOR,
        Builtin::Projection => &COLUMNS,
        _ => &AXES,
    };
    places.get(usize::from(at)).copied()
}

const fn is_whole(of: Builtin) -> bool {
    matches!(of.form(), Form::Wholes(_))
}

/// The Rust that computes `value`, when it works on a value of the engine.
pub(super) fn value(
    cx: &Cx<'_>,
    uses: &mut Imports,
    (value, atoms): (&Rvalue, &[Atom]),
    live: &Set,
    site: u32,
) -> Option<String> {
    let site = site.to_string();
    let read = |at: usize| cx.read(atoms, at, live);
    let narrow = |of: Builtin, value: &str| {
        let verb = if is_whole(of) {
            "support::give::<i32>("
        } else {
            "support::narrow("
        };
        [verb, value, ", ", &site, ")?"].concat()
    };
    Some(match value {
        Rvalue::Compose(of, parts) => {
            uses.require(Need::Support);
            let items = (0..parts.len()).map(|at| narrow(*of, &read(at)));
            composed(*of, &items.collect::<Vec<_>>())
        }
        Rvalue::Component(of, at, whole) => {
            let wide = if is_whole(*of) { "i64" } else { "f64" };
            let part = place(*of, *at)?;
            [wide, "::from(", &cx.seen(*whole), part, ")"].concat()
        }
        Rvalue::Operate(operator, of, _) if is_whole(*of) => {
            uses.require(Need::Support);
            let path = super::cross::builtin(*of);
            let left = match operator {
                Operator::Negate => [&path, "::ZERO"].concat(),
                _ => read(0),
            };
            let right = match operator {
                Operator::Negate => read(0),
                Operator::Scale | Operator::Reduce => {
                    [&path, "::splat(", &narrow(*of, &read(1)), ")"].concat()
                }
                _ => read(1),
            };
            let verb = match operator {
                Operator::Add => "add",
                Operator::Subtract | Operator::Negate => "subtract",
                Operator::Divide | Operator::Reduce => "divide",
                Operator::Multiply | Operator::Scale | Operator::Apply => "multiply",
            };
            let name = ["support::", verb, "_parts("].concat();
            [&name, &left, ", ", &right, ", ", &site, ")?"].concat()
        }
        Rvalue::Operate(operator, of, _) => {
            uses.require(Need::Support);
            let computed = match operator {
                Operator::Negate => ["-", &read(0)].concat(),
                Operator::Scale => [&read(0), " * ", &narrow(*of, &read(1))].concat(),
                Operator::Reduce => [&read(0), " / ", &narrow(*of, &read(1))].concat(),
                Operator::Add => [&read(0), " + ", &read(1)].concat(),
                Operator::Subtract => [&read(0), " - ", &read(1)].concat(),
                Operator::Divide => [&read(0), " / ", &read(1)].concat(),
                Operator::Multiply | Operator::Apply => [&read(0), " * ", &read(1)].concat(),
            };
            ["support::measured(", &computed, ", ", &site, ")?"].concat()
        }
        Rvalue::Same(left, right) => [&cx.compared(*left), " == ", &cx.compared(*right)].concat(),
        _ => return None,
    })
}
