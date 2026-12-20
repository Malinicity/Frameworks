//! Beginning a function: its parameters, variables and the blocks that
//! follow from its entry or from one of its handlers.

use super::{At, Builder, Start};
use crate::aid::Aid;
use crate::ir::{Atom, Block, BlockId, Function, Role, Stmt, Term, Ty, Variant};
use crate::lower::frames::Frames;
use crate::lower::rest::RestId;
use crate::origin::{Origin, SiteId};
use crate::readable::Shown;
use crate::refusal::{Reason, Refusal, Unsupported};
use visual::graph::{Kind, Node, Pin, ValueType};

/// Have a class remove what it made before it makes it again: returns the
/// block it begins at.
fn built(
    blocks: &mut Vec<Block>,
    (begin, this): (BlockId, Atom),
    site: SiteId,
) -> Result<BlockId, Refusal> {
    let serve = |what| Stmt::Serve {
        dsts: Vec::new(),
        what,
        class: None,
        args: Vec::from([this]),
        site,
    };
    for block in blocks.iter_mut() {
        if matches!(block.term, Term::Return(_)) {
            block.stmts.push(serve(Aid::Built));
        }
    }
    let id = u32::try_from(blocks.len()).map_err(|_| Refusal::new(Reason::TooLarge))?;
    blocks.push(Block {
        stmts: Vec::from([serve(Aid::Rebuild)]),
        term: Term::Goto(begin),
        site,
    });
    Ok(BlockId(id))
}

impl Builder<'_, '_> {
    /// Whether it runs as an instance of a class of nodes.
    fn is_node(&self) -> bool {
        let symbols = self.doc.symbols();
        let owner = self.declared.owner.into_iter();
        let mut lineage = owner.flat_map(|class| symbols.engine_lineage(class));
        lineage.any(|name| name == "Node")
    }

    /// Declare the parameters and variables, then build every block.
    /// A function with handlers comes out as several: the body that runs
    /// from its entry, and one for each handler it holds.
    pub fn function(mut self, start: Start) -> Result<Vec<Function>, Refusal> {
        let root = Frames::ROOT;
        let site = self.declaration_site();
        let graph = self.doc.graph(self.declared.graph)?;
        let (first, variant) = match start {
            Start::Entry => {
                let entry = graph
                    .nodes()
                    .find(|node| node.kind() == Kind::Entry(self.declared.id))
                    .map(Node::id)
                    .ok_or(Refusal::internal("function without an entry"))?;
                (entry, Variant::Plain)
            }
            Start::Handler(node, index) => {
                let Kind::Handler(signal) = self.node(root, node)?.kind() else {
                    return Err(Refusal::internal("a handler start that is not a handler"));
                };
                self.handler = true;
                let named = self.own_signal(signal);
                let signal = named.ok_or(Refusal::internal("a handler of an unknown signal"))?;
                (node, Variant::Handler { index, signal })
            }
            Start::Moment(node, _, moment, index) => {
                let Kind::Timeline(timeline) = self.node(root, node)?.kind() else {
                    return Err(Refusal::internal("a moment of something else"));
                };
                self.handler = true;
                let timeline = self.doc.qual(timeline);
                let variant = Variant::Moment {
                    index,
                    timeline,
                    moment,
                };
                (node, variant)
            }
        };
        let begins = match start {
            Start::Moment(_, pin, ..) => Some(pin),
            _ => None,
        };
        let mut params = Vec::new();
        let id = self.doc.qual(self.declared.id);
        let owner = self.own.map(|(class, _)| class);
        if let Some((class, holding)) = self.own {
            let local = self.new_local(Ty::Object(class, holding), Role::Param)?;
            self.receiver_local = Some(local);
            params.push(local);
        }
        for spec in self.node(root, first)?.outputs() {
            if let (Pin::Port(_), ValueType::Data(ty)) = (spec.pin, spec.ty) {
                let local = self.new_local(self.doc.ty(ty), Role::Param)?;
                self.bound
                    .insert((root, first, spec.pin), Atom::Local(local));
                self.show(root, first, spec.pin, local)?;
                params.push(local);
            }
        }
        self.declare_locals(root, self.declared.id)?;
        let results = match variant {
            Variant::Plain => self
                .declared
                .outputs
                .iter()
                .map(|port| self.doc.ty(port.ty()))
                .collect(),
            _ => Vec::new(),
        };
        let replaced = owner.is_some_and(|class| self.family.runs(class, id) != id);
        let plain = variant == Variant::Plain && !replaced;
        let hook = match self.family.implements(id).filter(|_| plain) {
            Some((doc, id)) => {
                let found = doc.symbols().native_member(id);
                let found = found.ok_or(Refusal::internal("an unknown native method"))?;
                let what = doc.native(found, crate::lower::natives::Doing::Call)?;
                Some(Box::new(what))
            }
            None => None,
        };
        let begin = self.arrive(At {
            frame: root,
            node: first,
            entry: begins,
            rest: RestId::default(),
        })?;
        let makes_itself = plain && hook.is_none() && self.is_node();
        let resumes = std::mem::take(&mut self.resumes);
        let blocks: Option<Vec<Block>> = self.blocks.into_iter().collect();
        let mut blocks = blocks.ok_or(Refusal::internal("a block was never built"))?;
        let mut begin = begin;
        let name = visual::semantic::unqualified(
            self.doc
                .authoring
                .name(self.declared.graph)
                .ok_or(Refusal::internal("function without a name"))?,
        );
        let first = params.first().filter(|_| makes_itself);
        if let (Some(this), true) = (first, crate::construct::is_named(name)) {
            if params.len() > 1 || !results.is_empty() {
                let origin = Origin::declaration(self.doc.authoring.id(), self.declared.id);
                let why = Reason::Unsupported(Unsupported::Construction);
                return Err(Refusal::at(why, origin));
            }
            begin = built(&mut blocks, (begin, Atom::Local(*this)), site)?;
        }
        let scripted = plain && self.family.is_scripted(id);
        let remote = owner.filter(|_| plain);
        let remote = remote.and_then(|class| self.family.remote(class, id));
        let carried = params.iter().skip(1);
        let mut carried = carried.filter_map(|held: &crate::ir::LocalId| {
            let at = usize::try_from(held.0).ok()?;
            self.locals.get(at).map(|local| &local.ty)
        });
        let carries = carried.all(crate::emit::crosses) && results.iter().all(crate::emit::crosses);
        if scripted && (!carries || results.len() > 1) {
            let origin = Origin::declaration(self.doc.authoring.id(), self.declared.id);
            let why = Reason::Unsupported(Unsupported::ScriptedValue);
            return Err(Refusal::at(why, origin));
        }
        let function = Function {
            id,
            variant,
            owner,
            from: self.declared.owner.map(|class| self.doc.qual(class)),
            replaced,
            scripted,
            remote,
            hook,
            name: String::from(name),
            params,
            results,
            shown: self
                .shown
                .into_iter()
                .map(|(site, label, local)| Shown { site, label, local })
                .collect(),
            locals: self.locals,
            blocks,
            entry: begin,
            site,
        };
        let index = match variant {
            Variant::Handler { index, .. } | Variant::Moment { index, .. } => index,
            _ => 0,
        };
        let origin = Origin::declaration(self.doc.authoring.id(), self.declared.id);
        crate::lower::split::cut(function, &resumes, index, self.budget, &origin)
    }
}
