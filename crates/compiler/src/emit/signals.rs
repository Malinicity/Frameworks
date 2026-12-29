//! Signals as Rust: emitting one, joining one to a method, and arming a wait
//! for one.

use super::classes::resumes;
use super::contract::Auxiliary;
use super::cross::{Cross, Edge};
use super::imports::Need;
use super::names::ident;
use super::stmt::Cx;
use super::writer::Writer;
use crate::ir::{Atom, Function, Qual, SignalId, Ty};
use crate::origin::SiteId;
use crate::refusal::Refusal;
use visual::graph::Tie;
use visual::semantic::Passing;

/// The operands of a statement and the node it belongs to.
type Where<'a> = (&'a [Atom], SiteId);

pub(super) fn emit(
    w: &mut Writer,
    cx: &Cx<'_>,
    signal: SignalId,
    (atoms, site): Where<'_>,
) -> Result<(), Refusal> {
    let object = cx.shared(signal.owner, atoms, site.number());
    let declared = cx.program.signal(signal);
    let number = site.number().to_string();
    let cross = Cross {
        names: cx.names,
        edge: Edge::Own,
        site: &number,
    };
    let mut found = Vec::new();
    let mut sent = Vec::new();
    for (at, (_, ty)) in declared
        .iter()
        .flat_map(|held| held.params.iter())
        .enumerate()
    {
        let place = atoms
            .get(at + 1)
            .map_or_else(String::new, |atom| cx.seen(*atom));
        match cross.looked_up(ty, &place) {
            // Looking an object up builds nothing, so it is done for nobody too.
            Some(lookup) => {
                let held = ["handed", &at.to_string()].concat();
                found.push(["let ", &held, " = ", &lookup, "; "].concat());
                sent.push([&held, ".to_variant()"].concat());
            }
            None => sent.push(cross.value((ty, Passing::Variant), &place)),
        }
    }
    // An argument is handed over as the engine's own value.
    if !sent.is_empty() {
        w.require(Need::Godot);
    }
    // Nothing is built for nobody: the arguments only once somebody is
    // connected. The engine refuses an emission while signals are blocked,
    // which is a fault whether or not anybody would have heard.
    let fault = [
        "return Err(support::Fault { site: ",
        &number,
        ", kind: support::FaultKind::Signal });",
    ]
    .concat();
    let name = ["support::name(\"", &cx.names.signal(signal), "\")"].concat();
    let emit = [
        "if object.has_connections(&",
        &name,
        ") { let sent = object.emit_signal(&",
        &name,
        ", &[",
        &sent.join(", "),
        "]); if sent != godot::global::Error::OK { ",
        &fault,
        " } } else if object.is_blocking_signals() { ",
        &fault,
        " }",
    ]
    .concat();
    // Whatever the handlers did, the emitter may no longer exist: then the
    // activation ends, quietly.
    // The instance the method runs for is looked after below.
    let first = atoms.first().copied();
    let looked = cx.is_own(first) && first.is_some_and(|atom| cx.is_plain(atom));
    let gone = if looked {
        String::new()
    } else {
        [
            " if !object.is_instance_valid() { return Err(support::Fault { site: ",
            &number,
            ", kind: support::FaultKind::Gone }); }",
        ]
        .concat()
    };
    w.site_line(
        site,
        &[
            "{ let mut object = ",
            &object,
            "; ",
            &found.concat(),
            &emit,
            &gone,
            " }",
        ]
        .concat(),
    );
    cx.outlived(w, site)
}

/// Undo every connection of a signal of the first operand to a function.
pub(super) fn unbind(
    w: &mut Writer,
    cx: &Cx<'_>,
    signal: SignalId,
    (atoms, site): Where<'_>,
) -> Result<(), Refusal> {
    w.require(Need::Godot);
    let source = cx.shared(signal.owner, atoms, site.number());
    let line = [
        "{ let source = ",
        &source,
        "; support::part_all(&source, \"",
        &cx.names.signal(signal),
        "\"); }",
    ];
    w.site_line(site, &line.concat());
    Ok(())
}

/// Join a signal of the first operand to `method` of the second.
pub(super) fn listen(
    w: &mut Writer,
    cx: &Cx<'_>,
    (tie, signal, method): (Tie, SignalId, &str),
    (atoms, site): Where<'_>,
    dst: &str,
) -> Result<(), Refusal> {
    w.require(Need::Godot);
    let number = site.number().to_string();
    let receiver = atoms.get(1..).map_or(&[][..], |rest| rest);
    let class = match receiver.first().map(|atom| cx.atom_ty(*atom)) {
        Some(Some(Ty::Object(class, _))) => *class,
        _ => return Err(Refusal::internal("a connection to something else")),
    };
    let source = cx.shared(signal.owner, atoms, site.number());
    let receiver = cx.shared(class, receiver, site.number());
    let signal = cx.names.signal(signal);
    let call = match tie {
        Tie::Connect { deferred, once } => {
            let flags = [deferred, once].map(|flag| flag.to_string()).join(", ");
            let ends = ["(\"", &signal, "\", &callable), (", &flags, "), ", &number];
            ["support::join_once(&source, ", &ends.concat(), ")?;"].concat()
        }
        Tie::Disconnect => {
            let ends = ["\"", &signal, "\", &callable, ", &number];
            ["support::part(&source, ", &ends.concat(), ");"].concat()
        }
        Tie::DisconnectAll => return Err(Refusal::internal("every connection, one function")),
        Tie::Asks => {
            let ends = ["\"", &signal, "\", &callable"];
            let asks = ["support::is_joined(&source, ", &ends.concat(), ");"].concat();
            [dst, " = ", &asks].concat()
        }
    };
    let callable = [
        "Callable::from_object_method(&receiver, \"",
        &ident(method),
        "\")",
    ];
    let line = [
        "{ let source = ",
        &source,
        "; let receiver = ",
        &receiver,
        "; let callable = ",
        &callable.concat(),
        "; ",
        &call,
        " }",
    ];
    w.site_line(site, &line.concat());
    Ok(())
}

/// The part of a handler that the storage `ring` of `class` continues, and its
/// place among all of them.
pub(super) fn part_of<'p>(
    cx: &Cx<'p>,
    class: Qual,
    ring: &str,
) -> Result<(usize, &'p Function), Refusal> {
    let class = cx.program.class(class);
    let waiting = resumes(
        cx.program,
        class.ok_or(Refusal::internal("a wait outside a class"))?,
    );
    let mut places = waiting.into_iter().enumerate();
    let found = places.find(|(_, part)| cx.names.waits_of(part) == ring);
    found.ok_or(Refusal::internal("a wait without its storage"))
}

/// Arm the storage `ring` of `class`, the class the body runs as, with
/// `held` until `signal` of `source` arrives.
pub(super) fn arm(
    cx: &Cx<'_>,
    (class, ring, held): (Qual, &str, &str),
    (signal, source, limit): (SignalId, Atom, Atom),
    site: SiteId,
) -> Result<String, Refusal> {
    let number = site.number().to_string();
    let (at, part) = part_of(cx, class, ring)?;
    let none = crate::live::Set::new();
    Ok([
        "let source = ",
        &cx.shared(signal.owner, &[source], site.number()),
        "; let tie = support::listen(&object, \"",
        &Auxiliary::Wake(at, part).name(),
        "\", &source, \"",
        &cx.names.signal(signal),
        "\", ",
        &number,
        ")?; object.bind_mut().",
        ring,
        ".arm_signal(tie, ",
        &cx.read(&[limit], 0, &none),
        ", ",
        held,
        ", ",
        &number,
        ")?;",
    ]
    .concat())
}
