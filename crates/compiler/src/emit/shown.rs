//! What a debugger is told it can read in a function just written.

use super::stmt::Cx;
use super::stores::Plan;
use super::writer::Writer;
use crate::ir::{LocalId, Ty};
use crate::readable::{Readable, Scalar, Value, assigned};

/// Record the values of the function of `cx`, whose text began at `start`.
pub(super) fn record(w: &mut Writer, cx: &Cx<'_>, plan: &Plan, start: usize) {
    let function = cx.function;
    let mut values = Vec::new();
    let mut locals: Vec<LocalId> = Vec::new();
    for held in &function.shown {
        let param = function.params.contains(&held.local);
        let written = plan.stored.contains(&held.local) || plan.read.contains(&held.local);
        if cx.is_unbuilt(held.local) || !(param || written) {
            continue;
        }
        let scalar = match cx.ty_of(held.local) {
            Some(Ty::Int) => Scalar::Integer,
            Some(Ty::Float) => Scalar::Float,
            Some(Ty::Bool) => Scalar::Boolean,
            _ => continue,
        };
        let local = if param {
            super::body::param_name(cx, plan, held.local)
        } else {
            cx.local(held.local)
        };
        values.push(Value {
            site: held.site,
            label: held.label,
            local,
            scalar,
        });
        locals.push(held.local);
    }
    if values.is_empty() {
        return;
    }
    let stops = assigned(function, &plan.skip)
        .into_iter()
        .map(|(site, held)| {
            let numbered = locals.iter().enumerate();
            let there = numbered.filter(|(_, local)| held.contains(local));
            (
                site,
                there.map(|(at, _)| crate::origin::number(at)).collect(),
            )
        })
        .collect();
    w.readable(Readable {
        file: w.file(),
        start: crate::origin::number(start),
        end: crate::origin::number(w.text.len()),
        values,
        stops,
    });
}
