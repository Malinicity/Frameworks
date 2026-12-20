//! Reaching a member of an object whose class is only known when it runs.
//!
//! The project is closed, so the classes it may be of are listed. One function
//! for each member asks which it is and goes to that class's own, with no
//! names and no table when it runs. Who calls it has already checked that the
//! object is there and is one of them.

use super::family::Family;
use crate::ir::{
    Atom, Block, BlockId, Callee, Const, Function, Local, LocalId, Qual, Reach, Role, Rvalue, Stmt,
    Term, Ty, Variant,
};
use crate::origin::{Origin, SiteId, Sites, number};
use crate::refusal::Refusal;
use visual::graph::SymbolId;
use visual::semantic::{Port, unqualified};

const NONE: &str = "No class of the project can be this object.";
const UNKNOWN: Refusal = Refusal::internal("a member that is gone");

/// A member, what it takes and what it gives.
struct Shape {
    name: String,
    /// The class that declares it.
    of: Qual,
    takes: Vec<Ty>,
    gives: Vec<Ty>,
    origin: Origin,
}

impl Shape {
    fn of(family: &Family<'_>, member: Qual, reach: Reach) -> Result<Self, Refusal> {
        if reach == Reach::Call {
            let method = family.method(member).ok_or(UNKNOWN)?;
            let (doc, declared) = (method.doc, method.declared);
            let ports = |ports: &[Port]| ports.iter().map(|port| doc.ty(port.ty())).collect();
            let name = doc.authoring.name(declared.graph).ok_or(UNKNOWN)?;
            return Ok(Self {
                name: String::from(unqualified(name)),
                of: method.class,
                takes: ports(&declared.inputs),
                gives: ports(&declared.outputs),
                origin: Origin::declaration(doc.authoring.id(), declared.id),
            });
        }
        let (kin, variable) = family.variable(member).ok_or(UNKNOWN)?;
        let ty = kin.doc.ty(variable.ty());
        let (takes, gives) = match reach {
            Reach::Write => (Vec::from([ty]), Vec::new()),
            _ => (Vec::new(), Vec::from([ty])),
        };
        Ok(Self {
            name: String::from(&*variable.name),
            of: kin.doc.qual(kin.declared.id),
            takes,
            gives,
            origin: Origin::declaration(kin.doc.authoring.id(), variable.id),
        })
    }
}

/// The body being written.
struct Draft {
    locals: Vec<Local>,
    blocks: Vec<Block>,
    site: SiteId,
}

impl Draft {
    fn local(&mut self, ty: Ty, role: Role) -> LocalId {
        self.locals.push(Local { ty, role });
        LocalId(number(self.locals.len() - 1))
    }

    fn close(&mut self, stmts: Vec<Stmt>, term: Term) {
        let site = self.site;
        self.blocks.push(Block { stmts, term, site });
    }
}

/// The function that goes to `member` of whichever class the object is of.
pub(super) fn lower(
    family: &Family<'_>,
    sites: &mut Sites,
    (member, reach): (Qual, Reach),
) -> Result<Function, Refusal> {
    let shape = Shape::of(family, member, reach)?;
    let kin = family.kin(shape.of).ok_or(UNKNOWN)?;
    let holding = kin.doc.symbols().holding(kin.declared.id);
    let site = sites.intern(shape.origin.clone());
    let mut draft = Draft {
        locals: Vec::new(),
        blocks: Vec::new(),
        site,
    };
    let whole = draft.local(Ty::Object(shape.of, holding), Role::Param);
    let takes = shape.takes.iter().cloned();
    let given: Vec<LocalId> = takes.map(|ty| draft.local(ty, Role::Param)).collect();
    let whole_atom = Atom::Local(whole);
    let among = family.among(shape.of);
    for (at, class) in among.iter().enumerate() {
        // The last one is not asked about: what uses it checks it.
        if at + 1 < among.len() {
            let known = draft.local(Ty::Bool, Role::Temp);
            let asks = Stmt::Assign {
                dst: known,
                value: Rvalue::Only(*class, whole_atom),
                site,
            };
            let here = number(draft.blocks.len());
            let term = Term::Branch {
                condition: Atom::Local(known),
                then: BlockId(here + 1),
                otherwise: BlockId(here + 2),
            };
            draft.close(Vec::from([asks]), term);
        }
        let ty = Ty::Object(*class, holding);
        let own = draft.local(ty.clone(), Role::Temp);
        let mut stmts = Vec::from([Stmt::Assign {
            dst: own,
            value: Rvalue::Recast(whole_atom, ty),
            site,
        }]);
        let own = Atom::Local(own);
        let gives = shape.gives.iter().cloned();
        let out: Vec<LocalId> = gives.map(|ty| draft.local(ty, Role::Temp)).collect();
        let rest = given.iter().map(|id| Atom::Local(*id));
        stmts.push(match (reach, out.first(), rest.clone().next()) {
            (Reach::Read, Some(dst), _) => Stmt::Assign {
                dst: *dst,
                value: Rvalue::Member(*class, member, own),
                site,
            },
            (Reach::Write, _, Some(value)) => Stmt::SetMember {
                class: *class,
                field: member,
                receiver: own,
                value,
                site,
            },
            _ => Stmt::Call {
                dsts: out.iter().copied().map(Some).collect(),
                callee: Callee::Function(family.runs(*class, member), Some(*class)),
                args: std::iter::once(own).chain(rest).collect(),
                site,
            },
        });
        let out = out.into_iter().map(Atom::Local).collect();
        draft.close(stmts, Term::Return(out));
    }
    if among.is_empty() {
        let message = draft.local(Ty::Text, Role::Temp);
        let says = Stmt::Assign {
            dst: message,
            value: Rvalue::Const(Const::Text(String::from(NONE))),
            site,
        };
        let message = Atom::Local(message);
        draft.close(Vec::from([says]), Term::Fail { message, site });
    }
    Ok(Function {
        variant: Variant::Any(reach),
        id: member,
        owner: None,
        from: None,
        replaced: false,
        scripted: false,
        remote: None,
        hook: None,
        name: shape.name,
        params: std::iter::once(whole).chain(given).collect(),
        results: shape.gives,
        shown: Vec::new(),
        locals: draft.locals,
        blocks: draft.blocks,
        entry: BlockId(0),
        site,
    })
}

impl<'a> Family<'a> {
    /// A variable of a class of the project, with that class.
    fn variable(
        &self,
        id: Qual,
    ) -> Option<(&super::family::Kin<'a>, &'a visual::semantic::Variable)> {
        self.every().find_map(|kin| {
            let doc = kin.doc;
            if doc.key != id.document {
                return None;
            }
            let found: &'a visual::semantic::Variable = doc.symbols().variable(id.id)?;
            let owner: Option<SymbolId> = match found.scope {
                visual::semantic::Scope::Class(owner) => Some(owner),
                _ => None,
            };
            (owner == Some(kin.declared.id)).then_some((kin, found))
        })
    }
}
