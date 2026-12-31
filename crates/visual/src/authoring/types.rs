//! Drafts of the changes that concern structures, enumerations and signals.

use super::plan::{CaseDraft, Draft, PortDraft};
use super::{Authoring, Renaming, StructureError};
use crate::graph::{GraphError, SymbolId};
use crate::semantic::{
    Enumeration, Port, RowLink, Signal, Source, Structure, SymbolError, Visibility, carried,
    signal_name, valid_identifier,
};

/// The ports an editor proposes, keeping the identity of those it continues
/// and allocating one for each new port.
pub(super) fn proposed_ports(
    draft: &mut Draft,
    proposed: &[PortDraft],
    existing: &[Port],
) -> Result<Vec<Port>, StructureError> {
    let mut result: Vec<Port> = Vec::new();
    for port in proposed {
        let id = match port.id {
            Some(id) => {
                let kept = existing.iter().any(|known| known.id == id);
                if !kept || result.iter().any(|taken| taken.id == id) {
                    return Err(StructureError::MissingSymbol);
                }
                id
            }
            None => draft.allocate()?,
        };
        result.push(Port {
            id,
            name: port.name.as_str().into(),
            default: port.default.clone(),
        });
    }
    Ok(result)
}

/// Whether a file written with one can be read as the other without more: the
/// same fields, of the same types, whatever their names and order.
fn alike(one: &[Port], other: &[Port]) -> bool {
    let has = |port: &Port| {
        let mut others = other.iter();
        others.any(|held| held.id == port.id && held.ty() == port.ty())
    };
    one.len() == other.len() && one.iter().all(has)
}

fn unchanged() -> StructureError {
    GraphError::NoChange.into()
}

impl Authoring {
    pub(super) fn create_structure(&self) -> Result<Draft, StructureError> {
        let mut draft = self.draft();
        let id = draft.allocate()?;
        draft.symbols.structures.push(Structure {
            id,
            name: self.free_symbol_name("Structure"),
            version: 1,
            fields: Vec::new(),
            row_links: Vec::new(),
            source: Source::Here,
        });
        draft.outcome.symbol = Some(id);
        Ok(draft)
    }

    pub(super) fn create_enumeration(&self) -> Result<Draft, StructureError> {
        let mut draft = self.draft();
        let id = draft.allocate()?;
        draft.symbols.enumerations.push(Enumeration {
            source: Source::Here,
            id,
            name: self.free_symbol_name("Enumeration"),
            next: 0,
            cases: Vec::new(),
        });
        draft.outcome.symbol = Some(id);
        Ok(draft)
    }

    pub(super) fn create_signal(&self, owner: Option<SymbolId>) -> Result<Draft, StructureError> {
        if let Some(class) = owner {
            self.symbols
                .class(class)
                .ok_or(StructureError::MissingSymbol)?;
        }
        let mut draft = self.draft();
        let id = draft.allocate()?;
        draft.symbols.signals.push(Signal {
            id,
            name: self.free_symbol_name("signal"),
            owner,
            visibility: Visibility::Public,
            parameters: Vec::new(),
        });
        draft.outcome.symbol = Some(id);
        Ok(draft)
    }

    /// Refuse to change here what is declared elsewhere.
    pub(super) fn own(&self, id: SymbolId) -> Result<(), StructureError> {
        if self.symbols.is_foreign(id) {
            return Err(StructureError::DeclaredElsewhere);
        }
        Ok(())
    }

    pub(super) fn set_fields(
        &self,
        id: SymbolId,
        fields: &[PortDraft],
    ) -> Result<Draft, StructureError> {
        let current = self
            .symbols
            .structure(id)
            .ok_or(StructureError::MissingSymbol)?;
        self.own(id)?;
        let mut draft = self.draft();
        let fields = proposed_ports(&mut draft, fields, &current.fields)?;
        if fields == current.fields {
            return Err(unchanged());
        }
        for structure in &mut draft.symbols.structures {
            if structure.id == id {
                if !alike(&structure.fields, &fields) {
                    let next = structure.version.checked_add(1);
                    structure.version = next.ok_or(GraphError::Exhausted)?;
                }
                structure.fields = fields;
                // A link goes with its field, and with the field's type.
                let fields = &structure.fields;
                structure.row_links.retain(|link| {
                    let field = fields.iter().find(|port| port.id == link.field);
                    field.is_some_and(|port| Structure::links(port.ty()))
                });
                break;
            }
        }
        draft.outcome.symbol = Some(id);
        Ok(draft)
    }

    /// Say whose rows the field `field` of the structure `id` names, or none.
    pub(super) fn set_row_link(
        &self,
        id: SymbolId,
        field: SymbolId,
        of: Option<SymbolId>,
    ) -> Result<Draft, StructureError> {
        let current = self
            .symbols
            .structure(id)
            .ok_or(StructureError::MissingSymbol)?;
        self.own(id)?;
        let port = current.fields.iter().find(|port| port.id == field);
        let port = port.ok_or(StructureError::MissingSymbol)?;
        if of.is_some() && !Structure::links(port.ty()) {
            return Err(SymbolError::RowLink.into());
        }
        if of.is_some_and(|of| self.symbols.structure(of).is_none()) {
            return Err(StructureError::MissingSymbol);
        }
        if current.linked(field) == of {
            return Err(unchanged());
        }
        let mut draft = self.draft();
        for structure in &mut draft.symbols.structures {
            if structure.id == id {
                structure.row_links.retain(|link| link.field != field);
                let added = of.map(|of| RowLink { field, of });
                structure.row_links.extend(added);
                structure.row_links.sort_unstable_by_key(|link| link.field);
                break;
            }
        }
        draft.outcome.symbol = Some(id);
        Ok(draft)
    }

    pub(super) fn set_parameters(
        &self,
        id: SymbolId,
        parameters: &[PortDraft],
    ) -> Result<Draft, StructureError> {
        let current = self
            .symbols
            .signal(id)
            .ok_or(StructureError::MissingSymbol)?;
        let mut draft = self.draft();
        let parameters = proposed_ports(&mut draft, parameters, &current.parameters)?;
        if parameters == current.parameters {
            return Err(unchanged());
        }
        if !parameters.iter().all(|port| carried(port.ty())) {
            return Err(SymbolError::SignalParameter.into());
        }
        for signal in &mut draft.symbols.signals {
            if signal.id == id {
                signal.parameters = parameters;
                break;
            }
        }
        draft.outcome.symbol = Some(id);
        Ok(draft)
    }

    /// Cases keep the discriminant they were created with, whatever their new
    /// order; a new case takes the next one, never a freed one.
    pub(super) fn set_cases(
        &self,
        id: SymbolId,
        cases: &[CaseDraft],
    ) -> Result<Draft, StructureError> {
        let current = self
            .symbols
            .enumeration(id)
            .ok_or(StructureError::MissingSymbol)?;
        self.own(id)?;
        let mut draft = self.draft();
        let mut next = current.next;
        let mut result = Vec::new();
        for proposed in cases {
            let (case_id, discriminant) = match proposed.id {
                Some(known) => {
                    let case = current.case(known).ok_or(StructureError::MissingSymbol)?;
                    (known, case.discriminant)
                }
                None => {
                    let assigned = next;
                    next = next.checked_add(1).ok_or(GraphError::Exhausted)?;
                    (draft.allocate()?, i64::from(assigned))
                }
            };
            result.push(crate::semantic::Case {
                id: case_id,
                name: proposed.name.as_str().into(),
                discriminant,
            });
        }
        if result == current.cases {
            return Err(unchanged());
        }
        for enumeration in &mut draft.symbols.enumerations {
            if enumeration.id == id {
                enumeration.cases = result;
                enumeration.next = next;
                break;
            }
        }
        draft.outcome.symbol = Some(id);
        Ok(draft)
    }

    /// Rename a declaration that is not named by a graph. Renaming a class
    /// renames the bodies of its functions with it.
    pub(super) fn rename_declaration(
        &self,
        id: SymbolId,
        name: &str,
    ) -> Result<Draft, StructureError> {
        if !valid_identifier(name) {
            return Err(SymbolError::InvalidName.into());
        }
        self.own(id)?;
        if self.symbols.signal(id).is_some() && !signal_name(name) {
            return Err(SymbolError::SignalName.into());
        }
        let mut draft = self.draft();
        let symbols = &mut draft.symbols;
        let slot = if let Some(item) = symbols.structures.iter_mut().find(|i| i.id == id) {
            &mut item.name
        } else if let Some(item) = symbols.enumerations.iter_mut().find(|i| i.id == id) {
            &mut item.name
        } else if let Some(item) = symbols.signals.iter_mut().find(|i| i.id == id) {
            &mut item.name
        } else if let Some(item) = symbols.imports.iter_mut().find(|i| i.id == id) {
            &mut item.name
        } else if let Some(item) = symbols.contents.iter_mut().find(|i| i.id == id) {
            &mut item.name
        } else if let Some(item) = symbols.classes.iter_mut().find(|i| i.id == id) {
            &mut item.name
        } else if let Some(field) = symbols
            .structures
            .iter_mut()
            .flat_map(|item| &mut item.fields)
            .find(|field| field.id == id)
        {
            &mut field.name
        } else if self.symbols.native_member(id).is_some() {
            let named = super::stated::stated_name(symbols, id);
            named.ok_or(StructureError::DeclaredElsewhere)?
        } else {
            let cases = symbols.enumerations.iter_mut();
            let mut cases = cases.flat_map(|item| &mut item.cases);
            let case = cases.find(|case| case.id == id);
            &mut case.ok_or(StructureError::MissingSymbol)?.name
        };
        if &**slot == name {
            return Err(unchanged());
        }
        *slot = name.into();
        // The cells that name an ability class or a dialogue go on naming it.
        if let Some((subject, old)) = self.called(id) {
            let calculations = &Default::default();
            let renaming = Renaming {
                subject,
                old,
                new: name,
                calculations,
            };
            self.follow_renamed(&mut draft, &renaming)?;
        }
        if self.symbols.class(id).is_some() {
            for function in &self.symbols.functions {
                if function.owner != Some(id) {
                    continue;
                }
                let Some(body) = self.name(function.graph) else {
                    continue;
                };
                let mut renamed = String::from(name);
                renamed.push('.');
                renamed.push_str(crate::semantic::unqualified(body));
                draft.renames.push((function.graph, renamed.into()));
            }
        }
        draft.outcome.symbol = Some(id);
        Ok(draft)
    }
}
