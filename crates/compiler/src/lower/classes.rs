//! Classes: their members, with the value each starts with, and their signals.

use super::consts::constant;
use super::doc::Doc;
use crate::ir::{Class, Member, Signal, Ty};
use crate::origin::{Origin, Sites};
use crate::refusal::{Reason, Refusal, Unsupported};
use visual::semantic::{Class as Declared, Scope};

pub(super) fn lower(
    doc: &Doc<'_>,
    declared: &Declared,
    sites: &mut Sites,
) -> Result<Class, Refusal> {
    let origin = Origin::declaration(doc.authoring.id(), declared.id);
    if declared.base.is_some() {
        return Err(Refusal::at(
            Reason::Unsupported(Unsupported::Inheritance),
            origin,
        ));
    }
    let symbols = doc.symbols();
    let mut members = Vec::new();
    let owned = symbols
        .variables
        .iter()
        .filter(|variable| variable.scope == Scope::Class(declared.id));
    for variable in owned {
        members.push(Member {
            id: variable.id,
            name: String::from(&*variable.name),
            ty: doc.ty(variable.ty()),
            init: constant(doc, &variable.default)?,
        });
    }
    let mut signals = Vec::new();
    for signal in symbols
        .signals
        .iter()
        .filter(|held| held.owner == Some(declared.id))
    {
        let mut params = Vec::new();
        for port in &signal.parameters {
            let ty = doc.ty(port.ty());
            if !matches!(ty, Ty::Int | Ty::Float | Ty::Bool | Ty::Text | Ty::Enum(_)) {
                let origin = Origin::declaration(doc.authoring.id(), signal.id);
                return Err(Refusal::at(
                    Reason::Unsupported(Unsupported::SignalParameter),
                    origin,
                ));
            }
            params.push((String::from(&*port.name), ty));
        }
        signals.push(Signal {
            id: signal.id,
            name: String::from(&*signal.name),
            params,
        });
    }
    Ok(Class {
        id: doc.qual(declared.id),
        name: String::from(&*declared.name),
        members,
        signals,
        site: sites.intern(origin),
    })
}
