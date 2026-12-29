//! What a debugger is told it can read in a function, and what a Debug build
//! writes for it where the frame cannot give it: a number or a boolean is the
//! word of its local, anything else is written as text by the game. A Release
//! build compiles none of what is written here.

use super::names::Names;
use super::stmt::Cx;
use super::stores::Plan;
use super::writer::Writer;
use crate::ir::{Enumeration, LocalId, Program, Qual, Structure, Ty};
use crate::readable::{Readable, Scalar, Value, assigned};

/// What every statement written here begins with.
const DEBUG: &str = "#[cfg(debug_assertions)] ";

/// The values of one function, each with the local that holds it.
#[derive(Default)]
pub(super) struct Planned {
    values: Vec<Value>,
    locals: Vec<LocalId>,
}

/// What the function of `cx` offers.
pub(super) fn plan(cx: &Cx<'_>, plan: &Plan) -> Planned {
    let function = cx.function;
    let mut planned = Planned::default();
    for held in &function.shown {
        let param = function.params.contains(&held.local);
        let written = plan.stored.contains(&held.local)
            || plan.read.contains(&held.local)
            || plan.lent.contains(held.local);
        if cx.is_unbuilt(held.local) || !(param || written) {
            continue;
        }
        let Some(ty) = cx.ty_of(held.local) else {
            continue;
        };
        let scalar = match ty {
            Ty::Int => Some(Scalar::Integer),
            Ty::Float => Some(Scalar::Float),
            Ty::Bool => Some(Scalar::Boolean),
            // A cell of the compiler's own is no value of the graph.
            Ty::Maybe(_) => continue,
            _ => None,
        };
        let local = if param && cx.borrowed.contains(&held.local) {
            // What a shared value refers to is what is written.
            ["**", &super::body::param_name(cx, plan, held.local)].concat()
        } else if param {
            super::body::param_name(cx, plan, held.local)
        } else {
            cx.local(held.local)
        };
        planned.values.push(Value {
            site: held.site,
            label: held.label,
            local,
            scalar,
            ty: type_name(cx.program, ty),
        });
        planned.locals.push(held.local);
    }
    planned
}

impl Planned {
    /// The statement that writes each value of `local` that only the game can
    /// give.
    fn writes(&self, local: LocalId, sign: &'static str) -> impl Iterator<Item = String> + '_ {
        let numbered = self.values.iter().zip(&self.locals).enumerate();
        numbered
            .filter(move |(_, (value, held))| **held == local && value.scalar.is_none())
            .map(move |(at, (value, _))| {
                [
                    DEBUG,
                    "crate::shows::value(&_shown_frame, ",
                    &at.to_string(),
                    ", ",
                    sign,
                    &value.local,
                    ");",
                ]
                .concat()
            })
    }

    /// The same of a value that is lent, whose name is already a borrow.
    pub(super) fn lent(&self, local: LocalId) -> impl Iterator<Item = String> + '_ {
        self.writes(local, "")
    }

    /// Write, after what gave `local` its value, what the debugger is told.
    pub(super) fn stored(&self, w: &mut Writer, local: LocalId) {
        for line in self.writes(local, "&") {
            w.line(&line);
        }
    }

    /// Where the body begins: the instance it runs for, the number of this
    /// activation and what it was given.
    pub(super) fn begin(&self, w: &mut Writer, cx: &Cx<'_>) {
        let function = cx.function;
        if let Some(owner) = function.owner
            && let Some(class) = class_number(cx.program, owner)
        {
            let told = [
                DEBUG,
                "crate::shows::instance(own.instance_id_unchecked().to_i64(), ",
                &class.to_string(),
                ");",
            ];
            w.line(&told.concat());
        }
        if self.values.iter().all(|value| value.scalar.is_some()) {
            return;
        }
        w.line(&[DEBUG, "let _shown_frame = crate::shows::frame();"].concat());
        for local in &function.params {
            self.stored(w, *local);
        }
    }
}

/// How a Debug build writes a value of a structure of the program.
pub(super) fn structure(w: &mut Writer, names: &Names<'_>, item: &Structure) {
    let fields: Vec<String> = item
        .fields
        .iter()
        .map(|field| {
            let held = names.field(item.id, field.id);
            ["(", &super::ty::quoted(&field.name), ", &self.", &held, ")"].concat()
        })
        .collect();
    let told = [
        "out.record(",
        &super::ty::quoted(&item.name),
        ", &[",
        &fields.join(", "),
        "]);",
    ];
    implemented(w, &names.structure(item.id), &told.concat());
}

/// The same of an enumeration.
pub(super) fn enumeration(w: &mut Writer, names: &Names<'_>, item: &Enumeration) {
    let cases: Vec<String> = item
        .cases
        .iter()
        .map(|case| {
            let held = names.case(item.id, case.id);
            ["Self::", &held, " => ", &super::ty::quoted(&case.name)].concat()
        })
        .collect();
    let told = [
        "out.case(",
        &super::ty::quoted(&item.name),
        ", match *self { ",
        &cases.join(", "),
        " });",
    ];
    implemented(w, &names.enumeration(item.id), &told.concat());
}

fn implemented(w: &mut Writer, name: &str, told: &str) {
    w.line("#[cfg(debug_assertions)]");
    w.open(&["impl crate::shows::Shows for ", name, " {"].concat());
    w.open("fn show(&self, out: &mut crate::shows::Out) {");
    w.line(told);
    w.close("}");
    w.close("}");
    w.line("");
}

/// The number the debugger is told of the class, its place among those of the
/// program.
fn class_number(program: &Program, class: Qual) -> Option<usize> {
    program.classes.iter().position(|held| held.id == class)
}

fn class_name(program: &Program, id: Qual) -> &str {
    let own = program.class(id).map(|held| held.name.as_str());
    let found = own.or_else(|| program.native(id).map(|held| held.name.as_str()));
    found.map_or("Object", |held| held)
}

/// The type as the graph names it.
fn type_name(program: &Program, ty: &Ty) -> String {
    let held = |ty: &Ty| type_name(program, ty);
    match ty {
        Ty::Int => String::from("int"),
        Ty::Float => String::from("float"),
        Ty::Bool => String::from("bool"),
        Ty::Text => String::from("String"),
        Ty::Struct(of) => {
            let found = program.structure(*of).map(|item| item.name.as_str());
            String::from(found.map_or("structure", |name| name))
        }
        Ty::Enum(of) => {
            let found = program.enumeration(*of).map(|item| item.name.as_str());
            String::from(found.map_or("enumeration", |name| name))
        }
        Ty::Object(of, _) => String::from(class_name(program, *of)),
        Ty::Weak(of) => ["weak ", class_name(program, *of)].concat(),
        Ty::Stored(of) => ["resource ", class_name(program, *of)].concat(),
        Ty::Builtin(of) => String::from(of.label()),
        Ty::List(of) => ["Array[", &held(of), "]"].concat(),
        Ty::Set(of) => ["Set[", &held(of), "]"].concat(),
        Ty::Map(by, of) => ["Dictionary[", &held(by), ", ", &held(of), "]"].concat(),
        Ty::Maybe(of) => held(of),
    }
}

/// Record the values of the function of `cx`, whose text began at `start`.
pub(super) fn record(w: &mut Writer, cx: &Cx<'_>, plan: &Plan, planned: Planned, start: usize) {
    let Planned { values, locals } = planned;
    if values.is_empty() {
        return;
    }
    let stops = assigned(cx.function, &plan.skip)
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
