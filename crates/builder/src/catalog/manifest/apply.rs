//! What manifests say, put where the help of a class or member is shown. Signatures, effects and
//! revisions stay as the engine gave them: a manifest adds words and can only refuse.

use super::{Manifest, MemberNote, Told};
use crate::store::StoreError;
use std::collections::BTreeSet;
use visual::catalog::{Availability, Catalog, Entry, Form, Owner, Parameter, Slot, Type};
use visual::semantic::NativeSort;

/// A type as a manifest writes it.
fn spelled(ty: &Type) -> String {
    match ty {
        Type::Plain(ty) => ty.label().to_owned(),
        Type::Object(name) | Type::Enumeration(name) => String::from(&**name),
        Type::List(of) => ["list[", &spelled(of), "]"].concat(),
        Type::Map(by, of) => ["map[", &spelled(by), ", ", &spelled(of), "]"].concat(),
        Type::Any => String::from("Variant"),
    }
}

fn ports(held: &[Parameter]) -> String {
    let types: Vec<String> = held.iter().map(|port| spelled(&port.slot.ty)).collect();
    ["(", &types.join(", "), ")"].concat()
}

/// The signature the engine reports: `(types) -> result` of a method, `(types)` of a signal and
/// the type of a property or constant.
fn signature(form: &Form) -> String {
    let given = |slot: &Slot| spelled(&slot.ty);
    match form {
        Form::Method { inputs, output, .. } => {
            let output = output.as_ref().map_or_else(|| "void".to_owned(), given);
            [&ports(inputs), " -> ", &output].concat()
        }
        Form::Signal { parameters } => ports(parameters),
        Form::Property { slot, .. } => given(slot),
        Form::Constant(value) => value.data_type().label().to_owned(),
    }
}

fn parameters(form: &Form) -> &[Parameter] {
    match form {
        Form::Method { inputs, .. } => inputs,
        Form::Signal { parameters } => parameters,
        Form::Property { .. } | Form::Constant(_) => &[],
    }
}

/// The lines of a manifest, then the help there was.
fn help(manifest: &Manifest, told: &Told, more: &[String], before: &str) -> Box<str> {
    let category = told.category.as_ref();
    let category = category.map(|held| ["Category: ", held].concat());
    let by = [
        "Declared by ",
        &manifest.identity,
        " ",
        &manifest.version.text,
        " · ",
        &manifest.provenance,
    ]
    .concat();
    let mut lines: Vec<&str> = [&told.label, &category, &told.help]
        .into_iter()
        .filter_map(Option::as_deref)
        .collect();
    lines.extend(more.iter().map(String::as_str));
    lines.push(&by);
    if !before.is_empty() {
        lines.push(before);
    }
    lines.join("\n").into()
}

/// The class `name` an extension adds; a manifest says nothing of the engine's own.
fn added<'o>(owners: &'o mut [Owner], name: &str) -> Option<&'o mut Owner> {
    owners.iter_mut().find(|owner| {
        let extension = matches!(&owner.sort, NativeSort::Script { path, .. } if path.is_empty());
        extension && &*owner.name == name
    })
}

fn member(manifest: &Manifest, note: &MemberNote, owner: &mut Owner) -> Result<(), StoreError> {
    let called = [&note.class, ".", &note.name].concat();
    let of = |entry: &Entry| *entry.name == *note.name;
    if !owner.members.iter().any(of) {
        return Err(note.place.refuse(&["unknown member ", &called]));
    }
    let usable = |entry: &Entry| !matches!(entry.availability, Availability::Unavailable(_));
    let checked = note.signature.is_some() || !note.pins.is_empty();
    if checked && !owner.members.iter().any(|entry| of(entry) && usable(entry)) {
        let why = [
            "a document cannot use this member, so its signature and pins cannot be checked: ",
            &called,
        ];
        return Err(note.place.refuse(&why));
    }
    let expected = |entry: &Entry| {
        let declared = note.signature.as_ref();
        declared.is_none_or(|declared| usable(entry) && *declared == signature(&entry.form))
    };
    if !owner
        .members
        .iter()
        .any(|entry| of(entry) && expected(entry))
    {
        let reported = owner.members.iter();
        let reported = reported.filter(|entry| of(entry) && usable(entry));
        let reported: Vec<String> = reported.map(|entry| signature(&entry.form)).collect();
        let why = [
            "the signature of ",
            &called,
            " is not the one declared; the engine reports ",
            &reported.join(" and "),
        ];
        return Err(note.place.refuse(&why));
    }
    let mut unseen: BTreeSet<&str> = note.pins.iter().map(|(pin, _)| pin.as_str()).collect();
    let chosen = owner.members.iter_mut();
    for entry in chosen.filter(|entry| of(entry) && expected(entry)) {
        let mut more = Vec::new();
        if note.read_only {
            more.push(
                "Declared read-only by its extension; calls are still treated as writing."
                    .to_owned(),
            );
        }
        for (pin, constraint) in &note.pins {
            let ports = parameters(&entry.form);
            if ports.iter().any(|port| *port.name == **pin) {
                unseen.remove(pin.as_str());
                more.push(["Pin ", pin, ": ", constraint].concat());
            }
        }
        entry.help = help(manifest, &note.told, &more, &entry.help);
    }
    match unseen.first() {
        Some(pin) => Err(note.place.refuse(&["unknown pin ", pin, " of ", &called])),
        None => Ok(()),
    }
}

/// `catalog` with what `manifests` say of its classes, or why one of them cannot be taken.
pub(super) fn annotate(manifests: &[Manifest], catalog: Catalog) -> Result<Catalog, StoreError> {
    let mut owners = catalog.owners().to_vec();
    let mut seen = BTreeSet::new();
    for manifest in manifests {
        for note in &manifest.classes {
            if !seen.insert((note.name.as_str(), "")) {
                return Err(note.place.refuse(&["annotated twice: ", &note.name]));
            }
            let owner = added(&mut owners, &note.name);
            let owner = owner.ok_or_else(|| note.place.refuse(&["unknown class ", &note.name]))?;
            owner.help = help(manifest, &note.told, &[], &owner.help);
        }
        for note in &manifest.members {
            if !seen.insert((note.class.as_str(), note.name.as_str())) {
                let why = ["annotated twice: ", &note.class, ".", &note.name];
                return Err(note.place.refuse(&why));
            }
            let owner = added(&mut owners, &note.class);
            let owner = owner.ok_or_else(|| note.place.refuse(&["unknown class ", &note.class]))?;
            member(manifest, note, owner)?;
        }
    }
    let domains = catalog.domains().to_vec();
    Catalog::new(catalog.engine(), owners, domains).ok_or(StoreError::Refused(
        "the annotated catalog is not a catalog",
    ))
}
