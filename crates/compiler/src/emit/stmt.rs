//! Statements as Rust.

/// Constant in each profile, so a Release build keeps nothing of what it guards.
const DEVELOPMENT: &str = "cfg!(debug_assertions)";

use super::frame::Needs;
use super::imports::Need;
use super::lend::Lent;
use super::names::{self, Names};
use super::ty;
use super::values::assign;
use super::writer::Writer;
use crate::ir::{Atom, Callee, Const, Function, LocalId, Program, Qual, Stmt, Ty};
use crate::live::{Set, atoms_of};
use crate::origin::SiteId;
use crate::refusal::Refusal;
use std::collections::BTreeMap;
use visual::graph::Pin;

pub(super) struct Cx<'p> {
    pub program: &'p Program,
    pub names: &'p Names<'p>,
    pub function: &'p Function,
    /// Constant collections that are read, not built (see `fold`).
    pub folded: BTreeMap<LocalId, Vec<Const>>,
    /// The temporaries that hold one text of the source.
    pub texts: BTreeMap<LocalId, super::fold::Text>,
    /// What entering each function needs.
    pub needs: &'p Needs,
    /// The temporaries that are borrowed where they are read (see `lend`).
    pub lent: &'p Lent,
    /// The kept values the function is handed as the wait shares them.
    pub borrowed: Set,
}

impl Cx<'_> {
    /// The place that holds `id`: what a shared value refers to, not the borrow.
    pub fn local(&self, id: LocalId) -> String {
        if self.borrowed.contains(&id) {
            return ["(**", &self.name(id), ")"].concat();
        }
        self.name(id)
    }

    pub fn name(&self, id: LocalId) -> String {
        names::local(self.function, id)
    }

    /// Whether no value is made for `id`: what reads it takes another form.
    pub(super) fn is_unbuilt(&self, id: LocalId) -> bool {
        self.folded.contains_key(&id) || self.texts.get(&id).is_some_and(|held| held.unbuilt)
    }

    pub(super) fn ty_of(&self, id: LocalId) -> Option<&Ty> {
        self.function.local(id).map(|held| &held.ty)
    }

    /// The text that reads `atoms[at]`: moved when nothing reads it again,
    /// copied otherwise.
    pub fn read(&self, atoms: &[Atom], at: usize, live: &Set) -> String {
        let Some(atom) = atoms.get(at).copied() else {
            return String::new();
        };
        match atom {
            Atom::Int(value) => ty::int(value),
            Atom::Float(value) => ty::float(value),
            Atom::Bool(value) => value.to_string(),
            Atom::Development => String::from(DEVELOPMENT),
            Atom::Local(id) => {
                let name = self.local(id);
                let plain = self.ty_of(id).is_some_and(Ty::is_plain);
                let later = atoms
                    .iter()
                    .skip(at + 1)
                    .any(|rest| *rest == Atom::Local(id));
                // What is shared is never taken: it is only borrowed here.
                let taken = !self.borrowed.contains(&id) && !live.contains(&id) && !later;
                if plain || taken {
                    name
                } else {
                    [&name, ".clone()"].concat()
                }
            }
        }
    }

    /// An atom to look at where it is, without taking it.
    pub fn seen(&self, atom: Atom) -> String {
        match atom {
            Atom::Int(value) => ty::int(value),
            Atom::Float(value) => ty::float(value),
            Atom::Bool(value) => value.to_string(),
            Atom::Development => String::from(DEVELOPMENT),
            Atom::Local(id) => self.local(id),
        }
    }

    /// An atom as one side of `==`: what a lent one refers to, not the borrow.
    pub fn compared(&self, atom: Atom) -> String {
        match atom {
            Atom::Local(id) if self.lent.contains(id) => ["*", &self.name(id)].concat(),
            Atom::Local(id) if self.borrowed.contains(&id) => ["**", &self.name(id)].concat(),
            _ => self.seen(atom),
        }
    }

    pub fn atom_ty(&self, atom: Atom) -> Option<&Ty> {
        match atom {
            Atom::Local(id) => self.ty_of(id),
            _ => None,
        }
    }

    /// Whether reading the atom copies it.
    pub fn is_plain(&self, atom: Atom) -> bool {
        self.atom_ty(atom).is_none_or(Ty::is_plain)
    }

    /// The site of a fault that the input `pin` of the node at `site` causes.
    pub fn blame(&self, site: SiteId, pin: Pin) -> String {
        let site = self.program.sites.input(site, pin);
        site.number().to_string()
    }

    /// Whether `atom` is the instance the method runs for. While the method
    /// runs it is alive: what may free it is followed by a check.
    pub fn is_own(&self, atom: Option<Atom>) -> bool {
        let first = self.function.params.first();
        let first = first.filter(|_| self.function.owner.is_some());
        matches!((atom, first), (Some(Atom::Local(id)), Some(first)) if id == *first)
    }

    /// The instance the method runs for, where the first of `atoms` is it and
    /// it is held as one of `class`: what entered the method has it already,
    /// so that nothing has to look for it and ask what it is.
    pub fn own(&self, class: Qual, atoms: &[Atom]) -> Option<&'static str> {
        let same = self.function.owner == Some(class) && self.is_own(atoms.first().copied());
        same.then_some("own")
    }

    /// The object the first of `atoms` refers to, which is of `class` and of
    /// no other.
    pub fn object(&self, class: Qual, atoms: &[Atom], site: u32) -> String {
        if let Some(own) = self.own(class, atoms) {
            return [own, ".clone()"].concat();
        }
        self.object_as(&self.names.own_path(class), atoms, site)
    }

    /// The same, held as whatever all that `class` stands for are.
    pub fn shared(&self, class: Qual, atoms: &[Atom], site: u32) -> String {
        if let Some(own) = self.own(class, atoms) {
            return [own, ".clone()"].concat();
        }
        self.object_as(&self.names.class_path(class), atoms, site)
    }

    fn object_as(&self, class: &str, atoms: &[Atom], site: u32) -> String {
        let place = atoms.first().map_or_else(String::new, |atom| {
            let sign = if self.is_plain(*atom) { "" } else { "&" };
            [sign, &self.seen(*atom)].concat()
        });
        let site = self.blame(SiteId(site), Pin::Target);
        [
            "support::resolve::<",
            class,
            ">(",
            &place,
            ", ",
            &site,
            ")?",
        ]
        .concat()
    }

    /// A local to look at without taking it.
    pub fn borrow(&self, atoms: &[Atom], at: usize) -> String {
        match atoms.get(at) {
            Some(Atom::Local(id)) if self.lent.contains(*id) => self.local(*id),
            Some(Atom::Local(id)) if self.borrowed.contains(id) => {
                ["&**", &self.name(*id)].concat()
            }
            Some(Atom::Local(id)) => ["&", &self.local(*id)].concat(),
            Some(Atom::Int(value)) => ["&", &ty::int(*value)].concat(),
            Some(Atom::Float(value)) => ["&", &ty::float(*value)].concat(),
            Some(Atom::Bool(value)) => ["&", &value.to_string()].concat(),
            Some(Atom::Development) => ["&", DEVELOPMENT].concat(),
            None => String::new(),
        }
    }

    /// After code that may have freed it, check that the instance this
    /// activation belongs to is still there. The line belongs to no node.
    pub fn outlived(&self, w: &mut Writer, site: SiteId) -> Result<(), Refusal> {
        if self.function.owner.is_none() {
            return Ok(());
        }
        let receiver = self.function.params.first().copied();
        let receiver = receiver.ok_or(Refusal::internal("a method without its receiver"))?;
        // An instance that is counted lives while the activation holds it.
        if !self.is_plain(Atom::Local(receiver)) {
            return Ok(());
        }
        w.require(Need::Support);
        let check = [
            "support::still_alive(",
            &self.local(receiver),
            ", ",
            &site.number().to_string(),
            ")?;",
        ];
        w.line(&check.concat());
        Ok(())
    }

    /// Where a result goes: nowhere when nothing reads it afterwards.
    pub fn target(&self, dst: Option<LocalId>, live: &Set) -> String {
        match dst {
            Some(id) if live.contains(&id) => self.local(id),
            _ => String::from("_"),
        }
    }
}

pub(super) fn statement(
    w: &mut Writer,
    cx: &Cx<'_>,
    stmt: &Stmt,
    live: &Set,
) -> Result<(), Refusal> {
    let atoms = atoms_of(stmt);
    let site = match stmt {
        Stmt::Assign { site, .. }
        | Stmt::Collect { site, .. }
        | Stmt::Call { site, .. }
        | Stmt::SetMember { site, .. }
        | Stmt::Emit { site, .. }
        | Stmt::Listen { site, .. }
        | Stmt::Unbind { site, .. }
        | Stmt::Native { site, .. }
        | Stmt::CancelWaits { site, .. }
        | Stmt::Serve { site, .. }
        | Stmt::Print { site, .. } => *site,
    };
    if matches!(
        stmt,
        Stmt::SetMember { .. } | Stmt::CancelWaits { .. } | Stmt::Emit { .. } | Stmt::Print { .. }
    ) {
        w.require(Need::Support);
    }
    match stmt {
        Stmt::Assign { dst, value, .. } => {
            if cx.is_unbuilt(*dst) {
                return Ok(());
            }
            let text = assign(cx, w.uses(), (value, &atoms), live, site.number());
            // A result nobody reads is still computed when computing it can fault.
            let line = if live.contains(dst) {
                [&cx.local(*dst), " = ", ty::bare(&text), ";"].concat()
            } else {
                ["let _ = ", ty::bare(&text), ";"].concat()
            };
            w.site_line(site, &line);
        }
        Stmt::SetMember { class, field, .. } => {
            let object = cx.object(*class, &atoms, site.number());
            // A shared value is written into the room the variable already has.
            let (between, value, end) = match atoms.get(1) {
                Some(Atom::Local(id)) if cx.borrowed.contains(id) => {
                    (".clone_from(", cx.borrow(&atoms, 1), ");")
                }
                _ => (" = ", cx.read(&atoms, 1, live), ";"),
            };
            let write = [
                "object.bind_mut().",
                &cx.names.member(*class, *field),
                between,
                &value,
                end,
            ]
            .concat();
            w.site_line(
                site,
                &["{ let mut object = ", &object, "; ", &write, " }"].concat(),
            );
        }
        Stmt::Native {
            dst,
            what,
            receiver,
            args,
            ..
        } => {
            let held = super::native::Use {
                dst: *dst,
                what,
                receiver: *receiver,
                args,
                site,
            };
            super::native::write(w, cx, &held, live)?;
        }
        Stmt::CancelWaits { class, .. } => {
            let object = cx.object(*class, &atoms, site.number());
            let text = [
                "{ let mut object = ",
                &object,
                "; object.bind_mut().cancel_waits(); }",
            ];
            w.site_line(site, &text.concat());
        }
        Stmt::Emit { signal, .. } => {
            super::signals::emit(w, cx, *signal, (&atoms, site))?;
        }
        Stmt::Listen {
            dst,
            tie,
            signal,
            method,
            ..
        } => {
            let to = cx.target(*dst, live);
            super::signals::listen(w, cx, (*tie, *signal, method), (&atoms, site), &to)?;
        }
        Stmt::Unbind { signal, .. } => super::signals::unbind(w, cx, *signal, (&atoms, site))?,
        Stmt::Serve {
            dsts, what, class, ..
        } => super::serve::write(w, cx, (*what, *class, dsts), (&atoms, live, site))?,
        Stmt::Print { .. } => {
            let text = cx.borrow(&atoms, 0);
            w.site_line(site, &["support::print(", &text, ");"].concat());
        }
        Stmt::Call { dsts, callee, .. } => {
            let held = cx.program.called(*callee);
            let held = held.ok_or(Refusal::internal("a call of an unknown function"))?;
            let name = ["crate::functions::", &cx.names.of(held)].concat();
            let mut args: Vec<String> = (0..atoms.len())
                .map(|at| cx.read(&atoms, at, live))
                .collect();
            // The receiver is what it claims to be before anything runs.
            if let Some(owner) = held.owner {
                w.require(Need::Support);
                let own = match cx.own(owner, &atoms) {
                    Some(own) => String::from(own),
                    None => ["&", &cx.object(owner, &atoms, site.number())].concat(),
                };
                args.insert(0, own);
            }
            if super::ability::runs_in_world(cx.program, held) {
                args.insert(0, String::from("cx"));
            }
            let targets: Vec<String> = dsts.iter().map(|dst| cx.target(*dst, live)).collect();
            let binding = match targets.len() {
                0 => String::new(),
                1 => [targets.join(""), String::from(" = ")].concat(),
                _ => ["(", &targets.join(", "), ") = "].concat(),
            };
            let call = [&name, "(", &args.join(", "), ")?;"].concat();
            // Depth and room for the callee's frame are asked before it is
            // entered, at the site of its declaration. The line belongs to no
            // node, so the first line of the node is the call itself.
            let probe = [
                "_activation.probe(",
                &cx.needs.of(cx.names, held)?.to_string(),
                ", ",
                &held.site.number().to_string(),
                ")?;",
            ];
            w.line(&probe.concat());
            if let (Callee::Any(..), Some(Ty::Object(class, _))) =
                (callee, atoms.first().and_then(|atom| cx.atom_ty(*atom)))
            {
                w.require(Need::Support);
                let object = cx.shared(*class, &atoms, site.number());
                w.line(&["drop(", &object, ");"].concat());
                let seen = cx.borrow(&atoms, 0);
                let known = cx.names.among(*class, &seen, &site.number().to_string());
                w.line(&["let _ = ", &known, ";"].concat());
            }
            w.site_line(site, &[binding.as_str(), call.as_str()].concat());
            cx.outlived(w, site)?;
        }
        Stmt::Collect {
            dsts,
            op,
            ty,
            missing,
            ..
        } => {
            let given = (dsts, missing.as_ref());
            super::collect::collect(w, cx, (*op, ty), given, (&atoms, live, site));
        }
    }
    Ok(())
}
