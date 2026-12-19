//! What an author says of the members of an object whose signature nobody
//! else states: functions called by their name, and the types of the values
//! the engine leaves open.

use super::plan::{Draft, PortDraft};
use super::{Authoring, StructureError};
use crate::graph::{DataType, GraphError, SymbolId};
use crate::semantic::{
    NativeMember, NativeSort, Passing, Port, Purity, Route, Shape, Symbols, TakenPort,
};

/// What a function is called until its author names it.
const UNNAMED: &str = "method";

/// Whether a value stated as `known` can be stated as `wanted` instead.
fn opens(passing: Passing, known: DataType, wanted: DataType) -> bool {
    match passing {
        Passing::Variant => true,
        Passing::Untyped => matches!(
            (known, wanted),
            (DataType::List(_), DataType::List(_)) | (DataType::Map(..), DataType::Map(..))
        ),
        _ => known == wanted,
    }
}

/// `ports` with the types `proposed` gives them. Nothing else of a signature
/// the engine states is for a document to say.
fn retyped(ports: &[TakenPort], proposed: &[PortDraft]) -> Result<Vec<TakenPort>, StructureError> {
    if ports.len() != proposed.len() {
        return Err(StructureError::DeclaredElsewhere);
    }
    let each = ports.iter().zip(proposed).map(|(held, wanted)| {
        let same = wanted.id == Some(held.port.id) && *wanted.name == *held.port.name;
        let ty = wanted.default.data_type();
        if !same || !opens(held.passing, held.port.ty(), ty) {
            return Err(StructureError::DeclaredElsewhere);
        }
        let mut port = held.clone();
        if ty != held.port.ty() {
            port.port.default = wanted.default.clone();
        }
        Ok(port)
    });
    each.collect()
}

fn member(symbols: &mut Symbols, id: SymbolId) -> Option<&mut NativeMember> {
    let natives = symbols.natives.iter_mut();
    let mut members = natives.flat_map(|native| &mut native.members);
    members.find(|member| member.id == id)
}

impl Draft {
    /// The ports an author declares for a function called by its name.
    fn stated(
        &mut self,
        proposed: &[PortDraft],
        known: &[TakenPort],
    ) -> Result<Vec<TakenPort>, StructureError> {
        let known: Vec<Port> = known.iter().map(|held| held.port.clone()).collect();
        let ports = super::types::proposed_ports(self, proposed, &known)?;
        let ports = ports
            .into_iter()
            .map(|port| TakenPort::plain(port.id, port));
        Ok(ports.collect())
    }
}

impl Authoring {
    /// Say that the objects of `native` have one more function.
    pub(super) fn state(&self, native: SymbolId) -> Result<Draft, StructureError> {
        let mut draft = self.draft();
        let id = draft.allocate()?;
        let mut natives = draft.symbols.natives.iter_mut();
        let native = natives.find(|held| held.id == native);
        let native = native.ok_or(StructureError::MissingSymbol)?;
        if !matches!(native.sort, NativeSort::Class | NativeSort::Script { .. }) {
            return Err(StructureError::Unavailable);
        }
        native.members.push(NativeMember {
            id,
            name: UNNAMED.into(),
            revision: 0,
            route: Route::Stated,
            shape: Shape::Function {
                purity: Purity::Impure,
                inputs: Vec::new(),
                outputs: Vec::new(),
            },
        });
        draft.outcome.symbol = Some(id);
        Ok(draft)
    }

    /// The signature of a member of an object that is not of this document.
    pub(super) fn set_stated(
        &self,
        id: SymbolId,
        inputs: &[PortDraft],
        outputs: &[PortDraft],
    ) -> Result<Draft, StructureError> {
        let (_, known) = self
            .symbols
            .native_member(id)
            .ok_or(StructureError::MissingSymbol)?;
        let mut draft = self.draft();
        let mut shape = known.shape.clone();
        match &mut shape {
            Shape::Function {
                inputs: held_in,
                outputs: held_out,
                ..
            } => {
                if known.route == Route::Stated {
                    if outputs.len() > 1 {
                        return Err(StructureError::SeveralResults);
                    }
                    *held_in = draft.stated(inputs, held_in)?;
                    *held_out = draft.stated(outputs, held_out)?;
                } else {
                    *held_in = retyped(held_in, inputs)?;
                    *held_out = retyped(held_out, outputs)?;
                }
            }
            Shape::Signal { parameters } => *parameters = retyped(parameters, inputs)?,
            Shape::Variable { default, .. } => {
                let passing = match known.route {
                    Route::Property { passing, .. } => passing,
                    _ => Passing::Natural,
                };
                let wanted = match inputs {
                    [wanted] if opens(passing, default.data_type(), wanted.default.data_type()) => {
                        wanted
                    }
                    _ => return Err(StructureError::DeclaredElsewhere),
                };
                *default = wanted.default.clone();
            }
            Shape::Constant(_) => return Err(StructureError::DeclaredElsewhere),
        }
        if shape == known.shape {
            return Err(GraphError::NoChange.into());
        }
        let held = member(&mut draft.symbols, id).ok_or(StructureError::MissingSymbol)?;
        held.shape = shape;
        draft.outcome.symbol = Some(id);
        Ok(draft)
    }

    /// Take back a function its author declared.
    pub(super) fn withdraw(&self, draft: &mut Draft, id: SymbolId) -> bool {
        let stated = |held: &NativeMember| held.id == id && held.route == Route::Stated;
        let mut natives = self.symbols.natives.iter();
        let found = natives.any(|native| native.members.iter().any(stated));
        for native in &mut draft.symbols.natives {
            native.members.retain(|held| !stated(held));
        }
        found
    }
}

/// The name of a member that its author declared, to be changed.
pub(super) fn stated_name(symbols: &mut Symbols, id: SymbolId) -> Option<&mut Box<str>> {
    let found = member(symbols, id)?;
    (found.route == Route::Stated).then_some(&mut found.name)
}
