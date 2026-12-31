//! The ports of the selected declaration as rows of a form: parameters and
//! results of a function, fields of a structure, cases of an enumeration,
//! parameters of a signal or tunnels of a macro. The form is applied as one
//! refactor.

use visual::authoring::{CaseDraft, PortDraft, Refactor, TunnelDraft};
use visual::graph::{DataType, Literal, SymbolId};
use visual::semantic::{
    Carries, Case, MAX_CASES, MAX_FIELDS, MAX_PARAMETERS, MAX_PORTS, NativeMember, Passing, Port,
    Route, Shape, SymbolError, Symbols, TakenPort, Tunnel,
};

use super::PortEdit;

/// One row as it is being typed.
#[derive(Clone, Debug, PartialEq)]
pub struct PortRow {
    pub id: Option<SymbolId>,
    pub name: String,
    pub ty: DataType,
    pub value: String,
    /// A tunnel that carries execution instead of a value.
    pub execution: bool,
    /// Somebody else declares it, so it keeps its name and its place.
    pub held: Held,
}

/// What an author may change of a row.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Held {
    /// Everything.
    Free,
    /// Its type, which nobody else says.
    Typed,
    Whole,
}

impl PortRow {
    fn of(port: &Port, symbols: &Symbols) -> Self {
        Self {
            id: Some(port.id),
            name: String::from(&*port.name),
            ty: port.ty(),
            value: symbols.value_text(&port.default),
            execution: false,
            held: Held::Free,
        }
    }

    fn taken(port: &TakenPort, symbols: &Symbols) -> Self {
        let loose = matches!(port.passing, Passing::Variant | Passing::Untyped);
        Self {
            held: if loose { Held::Typed } else { Held::Whole },
            ..Self::of(&port.port, symbols)
        }
    }

    fn case(case: &Case) -> Self {
        Self {
            id: Some(case.id),
            name: String::from(&*case.name),
            ty: DataType::Integer,
            value: String::new(),
            execution: false,
            held: Held::Free,
        }
    }

    fn tunnel(tunnel: &Tunnel, symbols: &Symbols) -> Self {
        let (ty, value, execution) = match &tunnel.carries {
            Carries::Execution => (DataType::Integer, String::new(), true),
            Carries::Data(held) => (held.data_type(), symbols.value_text(held), false),
        };
        Self {
            id: Some(tunnel.id),
            name: String::from(&*tunnel.name),
            ty,
            value,
            execution,
            held: Held::Free,
        }
    }
}

/// The declared ports a form was loaded from.
#[derive(Clone, Debug, Eq, PartialEq)]
enum Source {
    /// With the most ports a side of it may hold.
    Function(Vec<Port>, Vec<Port>, usize),
    /// A function nobody else declares, or one whose types are open.
    Native(Vec<TakenPort>, Vec<TakenPort>),
    Fields(Vec<Port>),
    Parameters(Vec<Port>),
    Cases(Vec<Case>),
    Tunnels(Vec<Tunnel>, Vec<Tunnel>),
}

fn source_of(symbols: &Symbols, id: SymbolId) -> Option<Source> {
    if let Some(item) = symbols.function(id) {
        let most = match item.owner {
            Some(_) => MAX_PORTS,
            None => MAX_PARAMETERS,
        };
        Some(Source::Function(
            item.inputs.clone(),
            item.outputs.clone(),
            most,
        ))
    } else if let Some(item) = symbols.structure(id) {
        Some(Source::Fields(item.fields.clone()))
    } else if let Some(item) = symbols.signal(id) {
        Some(Source::Parameters(item.parameters.clone()))
    } else if let Some(item) = symbols.enumeration(id) {
        Some(Source::Cases(item.cases.clone()))
    } else if let Some((_, member)) = symbols.native_member(id) {
        native_source(member)
    } else {
        let item = symbols.expansion(id)?;
        Some(Source::Tunnels(item.inputs.clone(), item.outputs.clone()))
    }
}

/// The ports of a member of an object that is not of this document, where
/// there is something in them for an author to say.
fn native_source(member: &NativeMember) -> Option<Source> {
    let Shape::Function {
        inputs, outputs, ..
    } = &member.shape
    else {
        return None;
    };
    if member.route == Route::Stated {
        let ports = |list: &[TakenPort]| list.iter().map(|held| held.port.clone()).collect();
        return Some(Source::Function(ports(inputs), ports(outputs), MAX_PORTS));
    }
    let mut every = inputs.iter().chain(outputs);
    let open = every.any(|held| matches!(held.passing, Passing::Variant | Passing::Untyped));
    open.then(|| Source::Native(inputs.clone(), outputs.clone()))
}

#[derive(Debug)]
pub struct Form {
    pub inputs: Vec<PortRow>,
    pub outputs: Vec<PortRow>,
    source: Source,
}

impl Form {
    /// Whether what was typed differs from what `id` declares.
    pub fn unapplied(&self, symbols: &Symbols, id: SymbolId) -> bool {
        Self::of(symbols, id).is_some_and(|declared| {
            declared.inputs != self.inputs || declared.outputs != self.outputs
        })
    }

    /// The form of `id`, or `None` if that declaration has no ports to edit.
    pub fn of(symbols: &Symbols, id: SymbolId) -> Option<Self> {
        let source = source_of(symbols, id)?;
        let ports = |ports: &[Port]| {
            let rows = ports.iter().map(|port| PortRow::of(port, symbols));
            rows.collect::<Vec<_>>()
        };
        let tunnels = |tunnels: &[Tunnel]| {
            let rows = tunnels.iter().map(|t| PortRow::tunnel(t, symbols));
            rows.collect::<Vec<_>>()
        };
        let taken = |ports: &[TakenPort]| {
            let rows = ports.iter().map(|port| PortRow::taken(port, symbols));
            rows.collect::<Vec<_>>()
        };
        let (inputs, outputs) = match &source {
            Source::Native(inputs, outputs) => (taken(inputs), taken(outputs)),
            Source::Function(inputs, outputs, _) => (ports(inputs), ports(outputs)),
            Source::Fields(fields) | Source::Parameters(fields) => (ports(fields), Vec::new()),
            Source::Cases(cases) => (cases.iter().map(PortRow::case).collect(), Vec::new()),
            Source::Tunnels(inputs, outputs) => (tunnels(inputs), tunnels(outputs)),
        };
        Some(Self {
            inputs,
            outputs,
            source,
        })
    }

    pub fn is_of(&self, symbols: &Symbols, id: SymbolId) -> bool {
        source_of(symbols, id).as_ref() == Some(&self.source)
    }

    /// Apply one keystroke or button to the rows. Returns why not, if refused.
    pub fn edit(&mut self, output: bool, edit: PortEdit) -> Option<&'static str> {
        let base = match (&self.source, output) {
            (Source::Function(..) | Source::Native(..), true) => "result",
            (Source::Function(..) | Source::Parameters(_), false) => "value",
            (Source::Fields(_), _) => "field",
            (Source::Cases(_), _) => "case",
            (_, true) => "output",
            _ => "input",
        };
        // How many this declaration holds, and what admission says past it.
        let (most, full) = match &self.source {
            Source::Fields(_) => (MAX_FIELDS, SymbolError::TooManyFields),
            Source::Cases(_) => (MAX_CASES, SymbolError::TooManyCases),
            Source::Function(_, _, most) => (*most, SymbolError::TooManyPorts),
            _ => (MAX_PORTS, SymbolError::TooManyPorts),
        };
        let rows = if output {
            &mut self.outputs
        } else {
            &mut self.inputs
        };
        match edit {
            PortEdit::Add if rows.len() < most => {
                let mut name = String::from(base);
                if !rows.is_empty() {
                    name.push('_');
                    name.push_str(&(rows.len() + 1).to_string());
                }
                rows.push(PortRow {
                    id: None,
                    name,
                    ty: DataType::Integer,
                    value: Literal::default_of(DataType::Integer).text(),
                    execution: false,
                    held: Held::Free,
                });
            }
            PortEdit::Add => return Some(full.message()),
            PortEdit::Name(index, name) => {
                if let Some(row) = rows.get_mut(index) {
                    row.name = name;
                }
            }
            PortEdit::Type(index, ty) => {
                if let Some(row) = rows.get_mut(index)
                    && row.ty != ty
                {
                    row.ty = ty;
                    row.value = if ty.is_primitive() {
                        Literal::default_of(ty).text()
                    } else {
                        String::new()
                    };
                }
            }
            PortEdit::Execution(index, execution) => {
                if let Some(row) = rows.get_mut(index) {
                    row.execution = execution;
                }
            }
            PortEdit::Value(index, value) => {
                if let Some(row) = rows.get_mut(index) {
                    row.value = value;
                }
            }
            PortEdit::Remove(index) => {
                if index < rows.len() {
                    rows.remove(index);
                }
            }
            PortEdit::Raise(index) => {
                if index > 0 && index < rows.len() {
                    rows.swap(index - 1, index);
                }
            }
        }
        None
    }

    /// The refactor that makes the declaration `id` look like these rows.
    pub fn refactor(&self, symbols: &Symbols, id: SymbolId) -> Result<Refactor, &'static str> {
        let ports = |rows: &[PortRow]| -> Result<Vec<PortDraft>, &'static str> {
            let draft = |row: &PortRow| {
                let parsed = symbols.parse_value(row.ty, &row.value);
                Ok(PortDraft {
                    id: row.id,
                    name: row.name.clone(),
                    default: parsed.map_err(|error| error.message())?,
                })
            };
            rows.iter().map(draft).collect()
        };
        let tunnels = |rows: &[PortRow]| -> Result<Vec<TunnelDraft>, &'static str> {
            let draft = |row: &PortRow| {
                let carries = if row.execution {
                    Carries::Execution
                } else {
                    let parsed = symbols.parse_value(row.ty, &row.value);
                    Carries::Data(parsed.map_err(|error| error.message())?)
                };
                Ok(TunnelDraft {
                    id: row.id,
                    name: row.name.clone(),
                    carries,
                })
            };
            rows.iter().map(draft).collect()
        };
        Ok(match self.source {
            Source::Function(..) | Source::Native(..) => Refactor::SetSignature {
                id,
                inputs: ports(&self.inputs)?,
                outputs: ports(&self.outputs)?,
            },
            Source::Fields(_) => Refactor::SetFields {
                id,
                fields: ports(&self.inputs)?,
            },
            Source::Parameters(_) => Refactor::SetParameters {
                id,
                parameters: ports(&self.inputs)?,
            },
            Source::Cases(_) => Refactor::SetCases {
                id,
                cases: self
                    .inputs
                    .iter()
                    .map(|row| CaseDraft {
                        id: row.id,
                        name: row.name.clone(),
                    })
                    .collect(),
            },
            Source::Tunnels(..) => Refactor::SetTunnels {
                id,
                inputs: tunnels(&self.inputs)?,
                outputs: tunnels(&self.outputs)?,
            },
        })
    }
}
