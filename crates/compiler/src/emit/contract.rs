//! What the built library registers with the engine: the classes, methods and
//! signals the engine can see, spelled as it sees them. The load probe checks
//! the library against this list, so it follows the decisions the class and
//! facade emitters make.

use super::classes::{handlers, resumes, signal_of};
use super::facade::{crossing, exposed};
use super::names::{Names, ident};
use crate::ir::{Class, Function, Program, Ty, Variant};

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
}

/// The class that holds the functions of the main document.
pub(super) const FUNCTIONS: &str = "Functions";

/// A method a class defines besides those its author wrote. The names check
/// reserves them, the class emitter writes them and the contract lists the
/// ones the engine sees, all from this one list.
#[derive(Clone, Copy)]
pub(super) enum Auxiliary<'p> {
    /// The method the engine calls for the handler connected at this place.
    Handler(usize, &'p Function),
    /// The method that wakes the waits of the continuation at this place.
    Wake(usize, &'p Function),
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
            Self::Resume => String::from("resume_due"),
            Self::Cancel => String::from("cancel_waits"),
        }
    }
}

/// Every auxiliary method of `class`, in the order they are written. A wake
/// keeps the place of its continuation among all of them, timed ones included.
pub(super) fn auxiliaries<'p>(program: &'p Program, class: &Class) -> Vec<Auxiliary<'p>> {
    let events = handlers(program, class).into_iter().enumerate();
    let mut out: Vec<Auxiliary<'p>> = events
        .map(|(at, function)| Auxiliary::Handler(at, function))
        .collect();
    let waiting = resumes(program, class);
    let woken = waiting.iter().enumerate();
    out.extend(
        woken
            .filter(|(_, part)| signal_of(part).is_some())
            .map(|(at, part)| Auxiliary::Wake(at, part)),
    );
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
        .filter(|held| held.owner == Some(class.id) && held.variant == Variant::Plain)
        .filter(|held| {
            let params = held
                .params
                .iter()
                .skip(1)
                .all(|id| held.local(*id).is_some_and(|local| crossing(&local.ty)));
            params && held.results.iter().all(crossing)
        })
        .collect()
}

fn boundary(ty: &Ty) -> BoundaryType {
    match ty {
        Ty::Object(_) => BoundaryType::Object,
        Ty::Int | Ty::Enum(_) => BoundaryType::Int,
        Ty::Float => BoundaryType::Float,
        Ty::Bool => BoundaryType::Bool,
        _ => BoundaryType::Text,
    }
}

fn method(class: &str, name: String, function: &Function, skip: usize) -> Export {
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
        is_static: skip == 0 && class == FUNCTIONS,
    }
}

fn silent(class: &str, name: String) -> Export {
    Export::Method {
        class: String::from(class),
        name,
        args: Vec::new(),
        result: BoundaryType::Unit,
        is_static: false,
    }
}

fn observer(name: &str, result: BoundaryType) -> Export {
    Export::Method {
        class: String::from(FUNCTIONS),
        name: String::from(name),
        args: Vec::new(),
        result,
        is_static: true,
    }
}

fn of_class(out: &mut Vec<Export>, program: &Program, names: &Names<'_>, class: &Class) {
    let name = ident(&class.name);
    out.push(Export::Class {
        name: name.clone(),
        parent: String::from("Node"),
    });
    for signal in &class.signals {
        out.push(Export::Signal {
            class: name.clone(),
            name: names.signal(class.id, signal.id),
            args: signal.params.iter().map(|(_, ty)| boundary(ty)).collect(),
        });
    }
    for function in callable(program, class) {
        out.push(method(&name, ident(&function.name), function, 1));
    }
    for auxiliary in auxiliaries(program, class) {
        match auxiliary {
            Auxiliary::Handler(_, function) => {
                out.push(method(&name, auxiliary.name(), function, 1));
            }
            Auxiliary::Wake(..) | Auxiliary::Resume => out.push(silent(&name, auxiliary.name())),
            // Only Rust calls it.
            Auxiliary::Cancel => {}
        }
    }
}

pub(super) fn exports(program: &Program, names: &Names<'_>) -> Vec<Export> {
    let mut out = vec![
        Export::Class {
            name: String::from(FUNCTIONS),
            parent: String::from("RefCounted"),
        },
        observer("fault_kind", BoundaryType::Text),
        observer("fault_site", BoundaryType::Int),
    ];
    for function in program
        .functions
        .iter()
        .filter(|held| exposed(held, program))
    {
        out.push(method(FUNCTIONS, ident(&function.name), function, 0));
    }
    for class in &program.classes {
        of_class(&mut out, program, names, class);
    }
    out
}
