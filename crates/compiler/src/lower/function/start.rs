//! Beginning a function: its parameters, variables and the blocks that
//! follow from its entry or from one of its handlers.

use super::{At, Builder, Start};
use crate::ir::{Atom, Block, Function, Role, Ty, Variant};
use crate::lower::frames::Frames;
use crate::origin::Origin;
use crate::refusal::Refusal;
use visual::graph::{Kind, Node, Pin};

impl Builder<'_, '_> {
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
                (node, Variant::Handler { index, signal })
            }
        };
        let mut params = Vec::new();
        let owner = self.declared.owner.map(|class| self.doc.qual(class));
        if let Some(class) = owner {
            let local = self.new_local(Ty::Object(class), Role::Param)?;
            self.receiver_local = Some(local);
            params.push(local);
        }
        let ports = match variant {
            Variant::Handler { signal, .. } => {
                let declared = self.doc.symbols().signal(signal);
                declared.map_or_else(Vec::new, |held| held.parameters.clone())
            }
            _ => self.declared.inputs.clone(),
        };
        for port in &ports {
            let local = self.new_local(self.doc.ty(port.ty()), Role::Param)?;
            self.bound
                .insert((root, first, Pin::Port(port.id)), Atom::Local(local));
            params.push(local);
        }
        let symbols = self.doc.symbols();
        for variable in symbols.locals(self.declared.id) {
            let ty = self.doc.ty(variable.ty());
            let role = Role::Variable(self.doc.qual(variable.id));
            let local = self.new_local(ty, role)?;
            self.variables.insert(variable.id, local);
            if symbols.is_complete(&variable.default) {
                let value = crate::lower::consts::constant(&self.doc, &variable.default)?;
                self.inits.push((local, value));
            }
        }
        let results = match variant {
            Variant::Plain => self
                .declared
                .outputs
                .iter()
                .map(|port| self.doc.ty(port.ty()))
                .collect(),
            _ => Vec::new(),
        };
        let begin = self.arrive(At {
            frame: root,
            node: first,
            entry: None,
        })?;
        let resumes = std::mem::take(&mut self.resumes);
        let blocks: Option<Vec<Block>> = self.blocks.into_iter().collect();
        let blocks = blocks.ok_or(Refusal::internal("a block was never built"))?;
        let name = visual::semantic::unqualified(
            self.doc
                .authoring
                .name(self.declared.graph)
                .ok_or(Refusal::internal("function without a name"))?,
        );
        let function = Function {
            id: self.doc.qual(self.declared.id),
            variant,
            owner,
            name: String::from(name),
            params,
            results,
            locals: self.locals,
            blocks,
            entry: begin,
            site,
        };
        let index = match variant {
            Variant::Handler { index, .. } => index,
            _ => 0,
        };
        let origin = Origin::declaration(self.doc.authoring.id(), self.declared.id);
        crate::lower::split::cut(function, &resumes, index, self.budget, &origin)
    }
}
