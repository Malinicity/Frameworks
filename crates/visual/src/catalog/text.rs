//! The stored form of a catalog: one record per line, fields between tabs.
//!
//! It is a cache of what an engine said, so it is read back whole or not at
//! all, and its first line names the engine and this reader.

mod read;

pub use read::read;

use super::{Availability, Catalog, Entry, Form, Parameter, Slot, Type};
use crate::document::literal_text;
use crate::graph::DataType;
use crate::semantic::{Holding, NativeSort, Receiver};

/// What ends the name of a required function that only looks.
const CONSTANT: &str = "=";

/// Changes when what is extracted or stored changes.
pub const READER: &str = "3";

const MAGIC: &str = "frameworks-catalog";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CatalogError {
    /// Stored by another version of this reader.
    Version,
    /// The text ends early or a record is not as it was written.
    Damaged,
}

fn field(text: &str, out: &mut String) {
    out.push('\t');
    for character in text.chars() {
        match character {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            other => out.push(other),
        }
    }
}

fn type_text(ty: &Type, out: &mut String) {
    match ty {
        Type::Plain(DataType::Builtin(of)) => out.push_str(of.word()),
        Type::Plain(ty) => out.push_str(ty.label()),
        Type::Object(name) => {
            out.push('@');
            out.push_str(name);
        }
        Type::Enumeration(name) => {
            out.push('#');
            out.push_str(name);
        }
        Type::List(of) => {
            out.push_str("list ");
            type_text(of, out);
        }
        Type::Map(by, of) => {
            out.push_str("map ");
            type_text(by, out);
            out.push(' ');
            type_text(of, out);
        }
        Type::Any => out.push('?'),
    }
}

fn slot(held: &Slot, out: &mut String) {
    let mut text = String::new();
    type_text(&held.ty, &mut text);
    field(&text, out);
    field(held.passing.word(), out);
}

const fn availability(held: Availability) -> &'static str {
    match held {
        Availability::Available => "yes",
        Availability::Editor => "editor",
        Availability::Unavailable(reason) => reason.word(),
    }
}

fn parameters(ports: &[Parameter], out: &mut String) {
    for port in ports {
        out.push_str("\npin");
        field(&port.name, out);
        slot(&port.slot, out);
        if let Some(default) = &port.default {
            field(&default.text, out);
            if let Some(value) = &default.value {
                field(&literal_text(value), out);
            }
        }
    }
}

fn entry(held: &Entry, out: &mut String) {
    out.push_str(match &held.form {
        Form::Method { .. } => "\nmethod",
        Form::Property { .. } => "\nproperty",
        Form::Signal { .. } => "\nsignal",
        Form::Constant(_) => "\nconstant",
    });
    field(&held.name, out);
    field(&held.revision.to_string(), out);
    field(availability(held.availability), out);
    field(&held.help, out);
    match &held.form {
        Form::Method {
            receiver,
            overridable,
            dynamic,
            reads,
            inputs,
            output,
        } => {
            let said = [
                (*receiver == Receiver::Static, 's'),
                (*overridable, 'v'),
                (*dynamic, 'd'),
                (*reads, 'r'),
            ];
            let marks = said.iter().filter(|(holds, _)| *holds);
            field(&marks.map(|(_, mark)| mark).collect::<String>(), out);
            if let Some(output) = output {
                slot(output, out);
            }
            parameters(inputs, out);
        }
        Form::Property {
            getter,
            setter,
            index,
            slot: held,
        } => {
            field(getter, out);
            field(setter, out);
            slot(held, out);
            if let Some(index) = index {
                field(&index.value.to_string(), out);
                field(index.passing.word(), out);
            }
        }
        Form::Signal { parameters: ports } => parameters(ports, out),
        Form::Constant(value) => field(&literal_text(value), out),
    }
}

/// The stored form of `catalog`.
pub fn write(catalog: &Catalog) -> String {
    let mut out = String::from(MAGIC);
    field(READER, &mut out);
    field(catalog.engine(), &mut out);
    for domain in catalog.domains() {
        out.push_str("\ndomain");
        field(&domain.name, &mut out);
        for (name, value) in &domain.cases {
            field(name, &mut out);
            field(&value.to_string(), &mut out);
        }
    }
    for owner in catalog.owners() {
        out.push_str(match owner.sort {
            NativeSort::Class => "\nclass",
            NativeSort::Singleton => "\nsingleton",
            NativeSort::Builtin => "\nbuiltin",
            NativeSort::Utility => "\nutility",
            NativeSort::Script { .. } => "\nscript",
        });
        field(&owner.name, &mut out);
        field(
            match owner.holding {
                Holding::Identity => "identity",
                Holding::Counted => "counted",
            },
            &mut out,
        );
        let required = owner.required.iter().flat_map(|held| {
            let end = if held.constant { CONSTANT } else { "" };
            [&*held.name, end, " "]
        });
        field(&required.collect::<String>(), &mut out);
        field(if owner.creatable { "new" } else { "" }, &mut out);
        field(availability(owner.availability), &mut out);
        field(&owner.help, &mut out);
        if let NativeSort::Script { uid, path, engine } = &owner.sort {
            field(uid, &mut out);
            field(path, &mut out);
            field(engine, &mut out);
        }
        for name in &owner.lineage {
            field(name, &mut out);
        }
        for held in &owner.members {
            entry(held, &mut out);
        }
    }
    out.push_str("\nend\n");
    out
}
