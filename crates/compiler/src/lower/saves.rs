//! The structures a program writes in files, with everything inside them.

use super::consts::constant;
use super::doc::Doc;
use super::natives::Natives;
use crate::aid::Aid;
use crate::input::Input;
use crate::ir::{Program, Qual, Saved, Stmt, Ty};
use crate::origin::SiteId;
use crate::refusal::{Reason, Refusal, Unsupported};
use std::collections::BTreeSet;
use visual::graph::{Builtin, Literal};

/// The structures `ty` holds, or nothing when a file cannot hold it.
fn inside(ty: &Ty) -> Option<Vec<Qual>> {
    match ty {
        Ty::Struct(of) => Some(Vec::from([*of])),
        Ty::Object(..) | Ty::Weak(_) | Ty::Maybe(_) => None,
        Ty::Builtin(Builtin::Rid | Builtin::Callable) => None,
        Ty::List(of) | Ty::Set(of) => inside(of),
        Ty::Map(by, of) => {
            let mut all = inside(by)?;
            all.extend(inside(of)?);
            Some(all)
        }
        _ => Some(Vec::new()),
    }
}

/// Where the program writes or reads a structure.
fn uses(program: &Program) -> Vec<(Qual, SiteId)> {
    let blocks = program.functions.iter().flat_map(|held| &held.blocks);
    let mut found = Vec::new();
    for stmt in blocks.flat_map(|block| &block.stmts) {
        if let Stmt::Serve {
            what: Aid::Save | Aid::Restore,
            class: Some(of),
            site,
            ..
        } = stmt
        {
            found.push((*of, *site));
        }
    }
    found
}

/// The declaration of `of`, as a file keeps it.
fn kept(input: &Input<'_>, natives: &Natives, of: Qual) -> Result<Option<Saved>, Refusal> {
    let mut documents = input.documents();
    let document = documents.find(|held| held.id().number() == of.document);
    let Some(doc) = document.map(|held| Doc::new(held, natives)) else {
        return Ok(None);
    };
    let symbols = doc.symbols();
    let Some(declared) = symbols.structure(of.id) else {
        return Ok(None);
    };
    let start = Literal::Record {
        of: of.id,
        fields: Box::default(),
    };
    if !symbols.is_complete(&start) {
        return Ok(None);
    }
    Ok(Some(Saved {
        id: of,
        version: i64::from(declared.version),
        start: constant(&doc, &start)?,
    }))
}

pub(super) fn gather(
    input: &Input<'_>,
    natives: &Natives,
    program: &mut Program,
) -> Result<(), Refusal> {
    let mut seen = BTreeSet::new();
    for (of, site) in uses(program) {
        let refused = |program: &Program| {
            let why = Reason::Unsupported(Unsupported::Saved);
            Refusal::new(why).found_at(program.sites.get(site))
        };
        let mut pending = Vec::from([of]);
        while let Some(of) = pending.pop() {
            if !seen.insert(of) {
                continue;
            }
            let saved = kept(input, natives, of)?.ok_or_else(|| refused(program))?;
            let structure = program.structure(of).ok_or_else(|| refused(program))?;
            for field in &structure.fields {
                pending.extend(inside(&field.ty).ok_or_else(|| refused(program))?);
            }
            program.saved.push(saved);
        }
    }
    Ok(())
}
