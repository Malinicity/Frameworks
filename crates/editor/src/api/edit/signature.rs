//! The ports of a declaration, applied as a whole as the form of the editor
//! applies them: parameters and results of a function, parameters of a signal,
//! fields of a structure, cases of an enumeration and tunnels of a macro.

use super::super::contract::{Code, Refusal};
use super::super::params::{Params, wrong};
use super::batch::{Batch, Made, missing};
use super::symbols::literal;
use builder::Json;
use visual::authoring::{CaseDraft, PortDraft, Refactor, TunnelDraft};
use visual::graph::{DataType, Literal, SymbolId};
use visual::semantic::{Carries, Port, Shape, Symbols};

/// One port as a request states it. What is not said of one that is kept
/// stays as it is.
struct Proposed {
    id: Option<SymbolId>,
    name: Option<String>,
    ty: Option<DataType>,
    value: Option<Literal>,
    execution: Option<bool>,
}

/// One port that is declared now.
struct Held {
    id: SymbolId,
    name: String,
    /// What a data port takes while nothing is connected.
    value: Option<Literal>,
}

impl Held {
    fn of(port: &Port) -> Self {
        Self {
            id: port.id,
            name: String::from(&*port.name),
            value: Some(port.default.clone()),
        }
    }
}

/// The sides of a declaration that has ports.
enum Sort {
    Function,
    Signal,
    Structure,
    Enumeration,
    Macro,
}

fn current(symbols: &Symbols, id: SymbolId) -> Option<(Sort, Vec<Held>, Vec<Held>)> {
    let ports = |held: &[Port]| held.iter().map(Held::of).collect();
    if let Some(item) = symbols.function(id) {
        return Some((Sort::Function, ports(&item.inputs), ports(&item.outputs)));
    }
    if let Some(item) = symbols.signal(id) {
        return Some((Sort::Signal, ports(&item.parameters), Vec::new()));
    }
    if let Some(item) = symbols.structure(id) {
        return Some((Sort::Structure, ports(&item.fields), Vec::new()));
    }
    if let Some(item) = symbols.enumeration(id) {
        let cases = item.cases.iter().map(|case| Held {
            id: case.id,
            name: String::from(&*case.name),
            value: None,
        });
        return Some((Sort::Enumeration, cases.collect(), Vec::new()));
    }
    if let Some(item) = symbols.expansion(id) {
        let tunnels = |held: &[visual::semantic::Tunnel]| {
            let held = held.iter().map(|tunnel| Held {
                id: tunnel.id,
                name: String::from(&*tunnel.name),
                value: match &tunnel.carries {
                    Carries::Execution => None,
                    Carries::Data(value) => Some(value.clone()),
                },
            });
            held.collect()
        };
        return Some((Sort::Macro, tunnels(&item.inputs), tunnels(&item.outputs)));
    }
    // A member of an object of the engine: the document says what it may.
    let (_, member) = symbols.native_member(id)?;
    let Shape::Function {
        inputs, outputs, ..
    } = &member.shape
    else {
        return None;
    };
    let taken = |held: &[visual::semantic::TakenPort]| {
        held.iter().map(|held| Held::of(&held.port)).collect()
    };
    Some((Sort::Function, taken(inputs), taken(outputs)))
}

/// A port of a side that is kept or new, and the name and value it ends with.
struct Settled {
    id: Option<SymbolId>,
    name: String,
    /// `None` for an execution tunnel.
    value: Option<Literal>,
}

fn settled(port: Proposed, held: &[Held]) -> Result<Settled, Refusal> {
    let kept = match port.id {
        Some(id) => {
            let found = held.iter().find(|held| held.id == id);
            Some(found.ok_or_else(|| missing("port"))?)
        }
        None => None,
    };
    let name = port.name.or_else(|| kept.map(|held| held.name.clone()));
    let name = name.ok_or_else(|| wrong("name", "given for a new port"))?;
    let before = kept.and_then(|held| held.value.clone());
    let execution = match port.execution {
        Some(execution) => execution,
        None => kept.is_some() && before.is_none(),
    };
    if execution {
        if port.ty.is_some() || port.value.is_some() {
            return Err(wrong("execution", "alone: it carries no type and no value"));
        }
        return Ok(Settled {
            id: port.id,
            name,
            value: None,
        });
    }
    let value = match (port.value, port.ty, before) {
        (Some(value), ty, _) if ty.is_none_or(|ty| ty == value.data_type()) => value,
        (Some(_), ..) => return Err(wrong("value", "of the type of the port")),
        (None, Some(ty), Some(before)) if before.data_type() == ty => before,
        (None, Some(ty), _) => Literal::default_of(ty),
        (None, None, Some(before)) => before,
        // A port that says nothing is an integer, as the form makes one.
        (None, None, None) => Literal::default_of(DataType::Integer),
    };
    Ok(Settled {
        id: port.id,
        name,
        value: Some(value),
    })
}

/// One side: what was proposed for it, or what it holds when nothing was.
fn side(proposed: Option<Vec<Proposed>>, held: &[Held]) -> Result<Vec<Settled>, Refusal> {
    match proposed {
        Some(proposed) => proposed
            .into_iter()
            .map(|port| settled(port, held))
            .collect(),
        None => Ok(held
            .iter()
            .map(|port| Settled {
                id: Some(port.id),
                name: port.name.clone(),
                value: port.value.clone(),
            })
            .collect()),
    }
}

fn no_execution() -> Refusal {
    let why = "Only a tunnel of a macro carries execution";
    Refusal::new(Code::EditRefused, why)
}

fn data(ports: Vec<Settled>) -> Result<Vec<PortDraft>, Refusal> {
    let ports = ports.into_iter().map(|port| {
        Ok(PortDraft {
            id: port.id,
            name: port.name,
            default: port.value.ok_or_else(no_execution)?,
        })
    });
    ports.collect()
}

fn tunnels(ports: Vec<Settled>) -> Vec<TunnelDraft> {
    let ports = ports.into_iter().map(|port| TunnelDraft {
        id: port.id,
        name: port.name,
        carries: port.value.map_or(Carries::Execution, Carries::Data),
    });
    ports.collect()
}

impl Batch<'_> {
    fn proposed(&self, held: Json) -> Result<Proposed, Refusal> {
        let mut params = Params::within("port", held)?;
        let id = params.take("symbol");
        let id = id.map(|held| self.symbol_in("symbol", held)).transpose()?;
        let name = params.optional_text("name")?;
        let ty = params.optional_text("type")?;
        let ty = ty.map(|held| self.data_type(&held)).transpose()?;
        let value = params.optional_text("value")?;
        let value = value.as_deref().map(literal).transpose()?;
        let execution = params.flag("execution")?;
        params.end()?;
        Ok(Proposed {
            id,
            name,
            ty,
            value,
            execution,
        })
    }

    fn proposals(&self, params: &mut Params, name: &str) -> Result<Option<Vec<Proposed>>, Refusal> {
        match params.take(name) {
            None => Ok(None),
            Some(Json::List(held)) => {
                let ports = held.into_iter().map(|held| self.proposed(held));
                ports.collect::<Result<_, _>>().map(Some)
            }
            Some(_) => Err(wrong(name, "a list")),
        }
    }

    pub(super) fn set_signature(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let id = self.declared(&mut params)?;
        let inputs = self.proposals(&mut params, "inputs")?;
        let outputs = self.proposals(&mut params, "outputs")?;
        params.end()?;
        if inputs.is_none() && outputs.is_none() {
            return Err(wrong("inputs", "given, or `outputs`"));
        }
        let (sort, held_in, held_out) = current(self.held.symbols(), id).ok_or_else(|| {
            let why = "That declaration has no ports to edit";
            Refusal::new(Code::EditRefused, why)
        })?;
        if outputs.is_some() && !matches!(sort, Sort::Function | Sort::Macro) {
            let why = "Only a function or a macro has outputs";
            return Err(Refusal::new(Code::EditRefused, why));
        }
        let typed =
            |port: &Proposed| port.ty.is_some() || port.value.is_some() || port.execution.is_some();
        if matches!(sort, Sort::Enumeration) && inputs.iter().flatten().any(typed) {
            let why = "A case has a name and nothing else";
            return Err(Refusal::new(Code::EditRefused, why));
        }
        let cases = |ports: Vec<Proposed>| -> Result<Vec<CaseDraft>, Refusal> {
            let cases = ports.into_iter().map(|port| {
                let kept = port
                    .id
                    .and_then(|id| held_in.iter().find(|held| held.id == id));
                let name = port.name.or_else(|| kept.map(|held| held.name.clone()));
                let name = name.ok_or_else(|| wrong("name", "given for a new case"))?;
                Ok(CaseDraft { id: port.id, name })
            });
            cases.collect()
        };
        let refactor = match sort {
            Sort::Function => Refactor::SetSignature {
                id,
                inputs: data(side(inputs, &held_in)?)?,
                outputs: data(side(outputs, &held_out)?)?,
            },
            Sort::Signal => Refactor::SetParameters {
                id,
                parameters: data(side(inputs, &held_in)?)?,
            },
            Sort::Structure => Refactor::SetFields {
                id,
                fields: data(side(inputs, &held_in)?)?,
            },
            Sort::Enumeration => Refactor::SetCases {
                id,
                cases: match inputs {
                    Some(inputs) => cases(inputs)?,
                    None => return Ok(Made::default()),
                },
            },
            Sort::Macro => Refactor::SetTunnels {
                id,
                inputs: tunnels(side(inputs, &held_in)?),
                outputs: tunnels(side(outputs, &held_out)?),
            },
        };
        self.settle(&refactor)?;
        Ok(Made::default())
    }
}
