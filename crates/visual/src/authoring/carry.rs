//! Pasting into another document what was copied from one.
//!
//! The declarations of one document mean nothing in another. What the engine
//! declares means the same in both: a copy carries the records its nodes use,
//! and they are found, or added, by the name the engine gives them.

use super::plan::Draft;
use super::removal::{Renamed, remap};
use super::{Authoring, StructureError};
use crate::document::{DocumentId, GraphId};
use crate::graph::{Fragment, FramePaste, GraphError, Kind, NodeId, Pin, Position, SymbolId, Wire};
use crate::semantic::{Enumeration, Native, Shape, TakenPort, Unknown};

/// Nodes as they were copied, with what the engine declares of them.
#[derive(Clone, Debug)]
pub struct Copied {
    origin: DocumentId,
    fragment: Fragment,
    natives: Vec<Native>,
    enumerations: Vec<Enumeration>,
    unknown: Unknown,
}

impl Copied {
    pub const fn fragment(&self) -> &Fragment {
        &self.fragment
    }
}

impl Draft {
    pub(super) fn carry_enumeration(
        &mut self,
        theirs: &Enumeration,
        renamed: &mut Renamed,
    ) -> Result<(), StructureError> {
        let mut held = self.symbols.enumerations.iter();
        let known = held.find(|held| held.source.is_engine() && held.name == theirs.name);
        if let Some(known) = known {
            renamed.push((theirs.id, known.id));
            let cases = theirs.cases.iter().filter_map(|case| {
                let mut held = known.cases.iter();
                Some((case.id, held.find(|held| held.name == case.name)?.id))
            });
            renamed.extend(cases);
            return Ok(());
        }
        let mut copy = theirs.clone();
        copy.id = self.allocate()?;
        renamed.push((theirs.id, copy.id));
        for case in &mut copy.cases {
            let id = self.allocate()?;
            renamed.push((case.id, id));
            case.id = id;
        }
        self.symbols.enumerations.push(copy);
        Ok(())
    }

    /// The record of `theirs` without its members, found or added.
    pub(super) fn carry_native(
        &mut self,
        theirs: &Native,
        renamed: &mut Renamed,
    ) -> Result<(), StructureError> {
        let mut held = self.symbols.natives.iter();
        let same = |held: &&Native| held.name == theirs.name && held.sort == theirs.sort;
        let id = match held.find(same) {
            Some(known) => known.id,
            None => {
                let id = self.allocate()?;
                self.symbols.natives.push(Native {
                    id,
                    members: Vec::new(),
                    ..theirs.clone()
                });
                id
            }
        };
        renamed.push((theirs.id, id));
        Ok(())
    }

    pub(super) fn carry_members(
        &mut self,
        theirs: &Native,
        renamed: &mut Renamed,
    ) -> Result<(), StructureError> {
        let owner = remap(renamed, theirs.id);
        for member in &theirs.members {
            let known = self.symbols.native(owner).and_then(|native| {
                let mut members = native.members.iter();
                members.find(|held| held.name == member.name && held.shape.is_like(&member.shape))
            });
            if let Some(known) = known {
                renamed.push((member.id, known.id));
                let matching = |port: &TakenPort| {
                    let mut held = known.shape.ports();
                    let held = held.find(|held| held.port.name == port.port.name)?;
                    Some((port.port.id, held.port.id))
                };
                renamed.extend(member.shape.ports().filter_map(matching));
                continue;
            }
            let mut copy = member.clone();
            copy.id = self.allocate()?;
            renamed.push((member.id, copy.id));
            for taken in copy.shape.ports_mut() {
                let id = self.allocate()?;
                renamed.push((taken.port.id, id));
                taken.port.id = id;
                taken.origin = id;
                taken.port.default = taken.port.default.renamed(&|id| remap(renamed, id));
            }
            if let Shape::Variable { default, .. } = &mut copy.shape {
                *default = default.renamed(&|id| remap(renamed, id));
            }
            let mut natives = self.symbols.natives.iter_mut();
            let native = natives.find(|native| native.id == owner);
            let native = native.ok_or(StructureError::MissingSymbol)?;
            native.members.push(copy);
        }
        Ok(())
    }
}

impl Authoring {
    /// Copy `ids` of `graph`, in ascending order, to paste them in any document.
    pub fn copy(&self, graph: GraphId, ids: &[NodeId]) -> Result<Copied, GraphError> {
        let session = self.session(graph).ok_or(GraphError::StaleRevision)?;
        let fragment = Fragment::capture(session.graph(), ids)?;
        let symbols = &self.symbols;
        let used: Vec<SymbolId> = fragment.kinds().flat_map(|kind| kind.mentions()).collect();
        let (natives, enumerations) = self.natives_behind(used);
        Ok(Copied {
            origin: self.id,
            fragment,
            natives,
            enumerations,
            unknown: symbols.unknown.clone(),
        })
    }

    /// Add what was copied at `position`, as one step. Nodes of declarations
    /// that only exist in the document they come from are refused.
    pub fn paste_copied(
        &mut self,
        graph: GraphId,
        copied: &Copied,
        position: Position,
    ) -> Result<Vec<NodeId>, StructureError> {
        if self.is_borrowed(graph) {
            return Err(StructureError::DeclaredElsewhere);
        }
        let fragment = &copied.fragment;
        let foreign = |kind: Kind| matches!(kind, Kind::Unknown(_));
        if fragment.kinds().any(foreign) && copied.unknown != self.symbols.unknown {
            return Err(GraphError::Unresolved.into());
        }
        let plain = fragment
            .kinds()
            .all(|kind| kind.mentions().next().is_none());
        if copied.origin == self.id || plain {
            return Ok(self.paste(graph, copied.origin, fragment, position)?);
        }
        let mut draft = self.draft();
        let mut renamed = Renamed::new();
        for theirs in &copied.enumerations {
            draft.carry_enumeration(theirs, &mut renamed)?;
        }
        for theirs in &copied.natives {
            draft.carry_native(theirs, &mut renamed)?;
        }
        for theirs in &copied.natives {
            draft.carry_members(theirs, &mut renamed)?;
        }
        let known = |id: SymbolId| renamed.iter().any(|(old, _)| *old == id);
        if !fragment.kinds().flat_map(|kind| kind.mentions()).all(known) {
            return Err(GraphError::Unresolved.into());
        }
        let rename = |id: SymbolId| remap(&renamed, id);
        let mut templates = Vec::new();
        for template in fragment.placed(position)? {
            let kind = template.kind().renamed(rename);
            draft.symbols.visible(kind, graph)?;
            let contract = draft.symbols.contract(kind, |id| self.name(id));
            templates.push(template.rebound(kind, contract).revalued(&rename));
        }
        let pin = |pin: Pin| match pin {
            Pin::Port(id) => Pin::Port(rename(id)),
            other => other,
        };
        let links = fragment.internal().map(|(from, output, to, input)| {
            (
                Wire::Inserted(from, pin(output)),
                Wire::Inserted(to, pin(input)),
            )
        });
        let links = links.collect();
        self.insert_copies(
            graph,
            draft,
            templates,
            links,
            FramePaste::of(fragment, position)?,
        )
    }
}
