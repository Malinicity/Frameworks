//! What a debugger reads where a state is entered: the flags and numbers of
//! the tree, each copied into a local before the line it stops at, as the
//! state finds them. What the game reads from elsewhere is not asked for it.

use super::text;
use crate::readable::Scalar;
use crate::states::Read;
use crate::states::expand::Expanded;
use visual::semantic::{StateTree, TreeValue};

/// How a variable that starts as `start` is held, as which `Value`, and what
/// it is while nothing wrote it.
fn held(start: &TreeValue) -> Option<(Scalar, &'static str, String)> {
    match start {
        TreeValue::Flag(value) => Some((Scalar::Boolean, "Flag", value.to_string())),
        TreeValue::Whole(value) => {
            let declared = text(&[&value.to_string(), "_i64"]);
            Some((Scalar::Integer, "Whole", declared))
        }
        TreeValue::Number(value) => {
            let declared = text(&[&value.get().to_string(), "_f64"]);
            Some((Scalar::Float, "Number", declared))
        }
        TreeValue::Place
        | TreeValue::Actor
        | TreeValue::Attribute(_)
        | TreeValue::Ratio(..)
        | TreeValue::Items(_)
        | TreeValue::Ready(_)
        | TreeValue::Distance(_) => None,
    }
}

/// Whether `reached` is given the board to read.
pub(super) fn any(tree: &StateTree) -> bool {
    tree.variables.iter().any(|one| held(&one.start).is_some())
}

/// The locals of `reached`.
pub(super) fn locals(expanded: &Expanded) -> String {
    let mut out = String::new();
    for (at, variable) in (0u16..).zip(&expanded.tree.variables) {
        let Some((_, kind, declared)) = held(&variable.start) else {
            continue;
        };
        // A variable of a call starts over as the call's root is entered,
        // after this line.
        let mut roots = expanded.fresh.iter();
        let root = roots.find(|(_, places)| places.contains(&at));
        let unless = root.map_or_else(String::new, |(root, _)| {
            text(&[" if state.0 != ", &root.to_string()])
        });
        let at = at.to_string();
        out.push_str(&text(&[
            "    let _held_",
            &at,
            " = match board.value(",
            &at,
            // Written in full: only a Debug build names the type.
            ") {\n        Some(states_core::Value::",
            kind,
            "(held))",
            &unless,
            " => held,\n        _ => ",
            &declared,
            ",\n    };\n",
        ]));
    }
    out
}

/// What a state of a tree with these variables, each by identity and place in
/// the written tree, offers to read. One never numbered has no name to offer.
pub(super) fn offered(expanded: &Expanded, own: &[(u32, u16)]) -> Vec<Read> {
    let numbered = own.iter().filter(|(identity, _)| *identity != 0);
    let found = numbered.filter_map(|(identity, board)| {
        let variable = expanded.tree.variables.get(usize::from(*board))?;
        let (scalar, ..) = held(&variable.start)?;
        Some(Read {
            identity: *identity,
            board: *board,
            scalar,
        })
    });
    found.collect()
}
