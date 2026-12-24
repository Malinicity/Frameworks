//! What the built library registers with the engine: the classes, methods and
//! signals the engine can see, spelled as it sees them. The load probe checks
//! the library against this list, so it follows the decisions the class and
//! facade emitters make.

use super::classes::{base_of, handlers, resumes};
use super::exported::{default, seen, shown, told};
use super::facade::{self, exposed};
use super::lifecycle::{is_woken, signal_of};
use super::names::{Names, ident, plain};
use crate::ir::{Class, Function, Member, Program, SignalId, Ty, Variant};
use visual::graph::Builtin;

/// The engine's view of one value that crosses its boundary.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BoundaryType {
    Unit,
    Bool,
    Int,
    Float,
    Text,
    Object,
    Array,
    Dictionary,
    Value(Builtin),
}

/// One thing the engine can see in the library.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Export {
    Class {
        name: String,
        parent: String,
    },
    Method {
        class: String,
        name: String,
        args: Vec<BoundaryType>,
        result: BoundaryType,
        is_static: bool,
    },
    Signal {
        class: String,
        name: String,
        args: Vec<BoundaryType>,
    },
    Property {
        class: String,
        name: String,
        ty: BoundaryType,
        /// The number and the text of its hint, where the program states one.
        hint: Option<(u8, String)>,
        /// What the engine answers for its default, as its own text, or
        /// nothing where the program does not say.
        default: String,
    },
}

/// A method a class defines besides those its author wrote. The names check
/// reserves them, the class emitter writes them and the contract lists the
/// ones the engine sees, all from this one list.
#[derive(Clone, Copy)]
pub(super) enum Auxiliary<'p> {
    /// The method the engine calls for the handler connected at this place.
    Handler(usize, &'p Function),
    /// The method that wakes the waits of the continuation at this place.
    Wake(usize, &'p Function),
    /// The methods that read and write the property at this place.
    Read(usize, &'p Member),
    Write(usize, &'p Member),
    /// The method signals of the controls of a widget call, at this place
    /// among those it connects.
    Widget(usize, &'p Function),
    /// The `Construction` that makes the widget, where the author wrote none.
    Construction,
    /// The method that runs the continuations that are due.
    Resume,
    /// The Rust method that drops every pending continuation.
    Cancel,
}

impl Auxiliary<'_> {
    pub(super) fn name(self) -> String {
        match self {
            Self::Handler(at, _) => ["handler_", &at.to_string()].concat(),
            Self::Wake(at, _) => ["wake_", &at.to_string()].concat(),
            Self::Read(at, _) => ["read_", &at.to_string()].concat(),
            Self::Write(at, _) => ["write_", &at.to_string()].concat(),
            Self::Widget(at, _) => ["widget_", &at.to_string()].concat(),
            Self::Construction => String::from(visual::semantic::CONSTRUCTION),
            Self::Resume => String::from("resume_due"),
            Self::Cancel => String::from("cancel_waits"),
        }
    }
}

/// Every auxiliary method of `class`, in the order they are written. A wake
/// keeps the place of its continuation among all of them, timed ones included.
pub(super) fn auxiliaries<'p>(program: &'p Program, class: &'p Class) -> Vec<Auxiliary<'p>> {
    let events = handlers(program, class).into_iter().enumerate();
    let mut out: Vec<Auxiliary<'p>> = events
        .map(|(at, function)| Auxiliary::Handler(at, function))
        .collect();
    let waiting = resumes(program, class);
    let woken = waiting.iter().enumerate();
    out.extend(
        woken
            .filter(|(_, part)| is_woken(part))
            .map(|(at, part)| Auxiliary::Wake(at, part)),
    );
    for (at, member, _) in shown(class) {
        out.extend([Auxiliary::Read(at, member), Auxiliary::Write(at, member)]);
    }
    let heard = super::widgets::connected(program, class).into_iter();
    out.extend(
        heard
            .enumerate()
            .map(|(at, held)| Auxiliary::Widget(at, held)),
    );
    if class.widget.is_some() && crate::construct::of(program, class.id).is_none() {
        out.push(Auxiliary::Construction);
    }
    if !waiting.is_empty() {
        out.push(Auxiliary::Resume);
    }
    out.push(Auxiliary::Cancel);
    out
}

/// The methods of `class` written by the author that the engine can call.
pub(super) fn callable<'p>(program: &'p Program, class: &Class) -> Vec<&'p Function> {
    program
        .functions
        .iter()
        .filter(|held| held.owner == Some(class.id) || held.is_static_of(class.id))
        .filter(|held| held.variant == Variant::Plain)
        .filter(|held| !held.replaced && held.hook.is_none() && facade::callable(held))
        .collect()
}

pub(super) const fn boundary(ty: &Ty) -> BoundaryType {
    match ty {
        Ty::Object(..) | Ty::Weak(_) => BoundaryType::Object,
        Ty::Int | Ty::Enum(_) => BoundaryType::Int,
        Ty::Float => BoundaryType::Float,
        Ty::Bool => BoundaryType::Bool,
        Ty::Builtin(of) => BoundaryType::Value(*of),
        Ty::List(_) | Ty::Set(_) => BoundaryType::Array,
        Ty::Map(..) => BoundaryType::Dictionary,
        Ty::Text | Ty::Struct(_) | Ty::Stored(_) | Ty::Maybe(_) => BoundaryType::Text,
    }
}

fn method(class: &str, name: String, function: &Function) -> Export {
    let skip = usize::from(function.owner.is_some());
    let args = function
        .params
        .iter()
        .skip(skip)
        .filter_map(|id| function.local(*id))
        .map(|local| boundary(&local.ty))
        .collect();
    let result = match function.results.as_slice() {
        [] => BoundaryType::Unit,
        [only] => boundary(only),
        _ => BoundaryType::Array,
    };
    Export::Method {
        class: String::from(class),
        name,
        args,
        result,
        is_static: skip == 0,
    }
}

fn silent(class: &str, name: String, args: Vec<BoundaryType>) -> Export {
    Export::Method {
        class: String::from(class),
        name,
        args,
        result: BoundaryType::Unit,
        is_static: false,
    }
}

fn observer(class: &str, name: &str, result: BoundaryType) -> Export {
    Export::Method {
        class: String::from(class),
        name: String::from(name),
        args: Vec::new(),
        result,
        is_static: true,
    }
}

/// The engine class `class` extends, as the engine calls it.
fn engine_base(class: &Class) -> String {
    let base = class.engine.first();
    base.map_or_else(|| base_of(class), String::clone)
}

fn of_class(out: &mut Vec<Export>, program: &Program, names: &Names<'_>, class: &Class) {
    let name = ident(&class.name);
    out.push(Export::Class {
        name: name.clone(),
        parent: engine_base(class),
    });
    for signal in &class.signals {
        out.push(Export::Signal {
            class: name.clone(),
            name: names.signal(SignalId {
                owner: class.id,
                id: signal.id,
            }),
            args: signal.params.iter().map(|(_, ty)| boundary(ty)).collect(),
        });
    }
    for (_, member, held) in shown(class) {
        let told = told(program, member, held);
        out.push(Export::Property {
            class: name.clone(),
            name: plain(&held.name),
            ty: seen(member),
            hint: told.map(|told| (told.number, told.text)),
            default: default(program, member),
        });
    }
    for function in callable(program, class) {
        out.push(method(&name, ident(&function.name), function));
    }
    for auxiliary in auxiliaries(program, class) {
        match auxiliary {
            Auxiliary::Handler(_, function) | Auxiliary::Widget(_, function) => {
                out.push(method(&name, auxiliary.name(), function));
            }
            Auxiliary::Construction => {
                out.push(silent(&name, auxiliary.name(), Vec::new()));
            }
            Auxiliary::Read(_, member) => out.push(Export::Method {
                class: name.clone(),
                name: auxiliary.name(),
                args: Vec::new(),
                result: seen(member),
                is_static: false,
            }),
            Auxiliary::Write(_, member) => out.push(Export::Method {
                class: name.clone(),
                name: auxiliary.name(),
                args: Vec::from([seen(member)]),
                result: BoundaryType::Unit,
                is_static: false,
            }),
            Auxiliary::Wake(_, part) => {
                let carried = signal_of(part).and_then(|id| program.signal(id));
                let carried = carried.map_or(&[][..], |held| &held.params);
                let mut args = Vec::from([BoundaryType::Int]);
                args.extend(carried.iter().map(|(_, ty)| boundary(ty)));
                out.push(silent(&name, auxiliary.name(), args));
            }
            Auxiliary::Resume => out.push(silent(&name, auxiliary.name(), Vec::new())),
            // Only Rust calls it.
            Auxiliary::Cancel => {}
        }
    }
}

pub(super) fn exports(program: &Program, names: &Names<'_>) -> Vec<Export> {
    let mut out = Vec::new();
    for library in &program.libraries {
        let class = library.name.as_str();
        out.push(Export::Class {
            name: String::from(class),
            parent: String::from("RefCounted"),
        });
        out.push(observer(class, "fault_kind", BoundaryType::Text));
        out.push(observer(class, "fault_site", BoundaryType::Int));
        if program.tools {
            out.push(observer(class, "take_plan", BoundaryType::Array));
            out.push(Export::Method {
                class: String::from(class),
                name: String::from("frameworks_bind_selection"),
                args: Vec::from([BoundaryType::Array]),
                result: BoundaryType::Unit,
                is_static: true,
            });
        }
        for function in exposed(program, library) {
            out.push(method(class, ident(&function.name), function));
        }
    }
    for class in program.built() {
        of_class(&mut out, program, names, class);
    }
    out
}
