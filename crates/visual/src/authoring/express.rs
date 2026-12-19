//! A formula typed as text, turned into the operator nodes that compute it:
//! the math expression node of other editors, as nodes that can be read.

use super::formula::{Sign, Term, parse};
use super::plan::Draft;
use super::{Authoring, FormulaError, StructureError};
use crate::document::GraphId;
use crate::graph::{
    DataType, Endpoint, Float, Kind, Literal, NodeTemplate, Pin, Position, Rewrite, ValueType, Wire,
};
use crate::semantic::Scope;

const COLUMN: i32 = 230;
const ROW: i32 = 110;

/// What a part of the formula gives.
#[derive(Clone)]
enum From {
    Written(Literal),
    Wired(Wire),
}

#[derive(Clone)]
struct Part {
    real: bool,
    from: From,
    /// How many operators deep it is, which places the node that uses it.
    height: i32,
    y: i32,
}

struct Builder<'a> {
    authoring: &'a Authoring,
    graph: GraphId,
    origin: Position,
    nodes: Vec<NodeTemplate>,
    wires: Vec<(Wire, Wire)>,
    /// The names already read, each through one pin.
    read: Vec<(Box<str>, Part)>,
    /// How many numbers and names have taken a row.
    rows: i32,
}

const fn numeric(ty: DataType) -> Option<bool> {
    match ty {
        DataType::Integer => Some(false),
        DataType::Float => Some(true),
        _ => None,
    }
}

impl Builder<'_> {
    fn position(&self, column: i32, y: i32) -> Position {
        let x = self
            .origin
            .x()
            .saturating_add(column.saturating_mul(COLUMN));
        Position::new(x, self.origin.y().saturating_add(y))
    }

    fn row(&mut self) -> i32 {
        let y = self.rows.saturating_mul(ROW);
        self.rows = self.rows.saturating_add(1);
        y
    }

    /// Add a node of `kind` in the column `height`, giving or connecting each
    /// of its inputs, and hand out its result.
    fn node(&mut self, kind: Kind, inputs: &[(Pin, &Part)], real: bool) -> Part {
        let heights = inputs.iter().map(|(_, part)| part.height);
        let height = heights.fold(0, i32::max).saturating_add(1);
        // Halfway between what feeds it, one value or two.
        let rows = inputs.iter().map(|(_, part)| part.y);
        let y = rows.reduce(i32::midpoint).into_iter().sum();
        let index = self.nodes.len();
        let mut node = NodeTemplate::new(kind, self.position(height, y));
        for (pin, part) in inputs {
            match &part.from {
                From::Written(value) => node = node.giving(*pin, value.clone()),
                From::Wired(from) => {
                    self.wires.push((*from, Wire::Inserted(index, *pin)));
                }
            }
        }
        self.nodes.push(node);
        Part {
            real,
            from: From::Wired(Wire::Inserted(index, Pin::Result)),
            height,
            y,
        }
    }

    /// The value called `name` where the formula is written: a local, then a
    /// parameter, then a variable of the class or the document.
    fn named(&mut self, name: &str) -> Result<Part, FormulaError> {
        if let Some((_, part)) = self.read.iter().find(|(held, _)| &**held == name) {
            return Ok(part.clone());
        }
        let symbols = self.authoring.symbols();
        let visible = |id| symbols.visible(Kind::Get(id), self.graph).is_ok();
        let variables = symbols.variables.iter();
        let found = variables.filter(|held| &*held.name == name && visible(held.id));
        let local = |scope: &Scope| matches!(scope, Scope::Local(_));
        let variable = found.min_by_key(|held| u8::from(!local(&held.scope)));
        let session = self.authoring.session(self.graph);
        let parameter = session.into_iter().find_map(|session| {
            session.graph().nodes().find_map(|node| {
                if !matches!(node.kind(), Kind::Entry(_) | Kind::Handler(_)) {
                    return None;
                }
                let spec = node.outputs().iter().find(|spec| spec.label() == name)?;
                let ValueType::Data(ty) = spec.ty else {
                    return None;
                };
                let node = node.id();
                Some((
                    ty,
                    Endpoint {
                        node,
                        pin: spec.pin,
                    },
                ))
            })
        });
        let is_local = variable.is_some_and(|held| local(&held.scope));
        let (real, from, y) = match (parameter, variable) {
            (Some((ty, endpoint)), _) if !is_local => {
                let real = numeric(ty).ok_or(FormulaError::NotNumber)?;
                (real, Wire::Existing(endpoint), self.row())
            }
            (_, Some(held)) => {
                let real = numeric(held.ty()).ok_or(FormulaError::NotNumber)?;
                let y = self.row();
                let index = self.nodes.len();
                let kind = Kind::Get(held.id);
                let contract = symbols.contract(kind, |graph| self.authoring.name(graph));
                let contract = contract.ok_or(FormulaError::Unknown)?;
                let node = NodeTemplate::resolved(kind, self.position(0, y), contract);
                self.nodes.push(node);
                (real, Wire::Inserted(index, Pin::Value), y)
            }
            _ => return Err(FormulaError::Unknown),
        };
        let part = Part {
            real,
            from: From::Wired(from),
            height: 0,
            y,
        };
        self.read.push((name.into(), part.clone()));
        Ok(part)
    }

    fn written(&mut self, value: Literal, real: bool) -> Part {
        Part {
            real,
            from: From::Written(value),
            height: 0,
            y: self.row(),
        }
    }

    fn real(&mut self, part: Part) -> Part {
        if part.real {
            return part;
        }
        if let From::Written(Literal::Integer(whole)) = part.from
            && let Some(real) = whole.to_string().parse().ok().and_then(Float::new)
        {
            let from = From::Written(Literal::Float(real));
            return Part {
                real: true,
                from,
                ..part
            };
        }
        self.node(Kind::ToFloat, &[(Pin::Value, &part)], true)
    }

    fn apply(&mut self, sign: Sign, left: Part, right: Part) -> Part {
        let real = left.real || right.real;
        let (left, right) = if real {
            (self.real(left), self.real(right))
        } else {
            (left, right)
        };
        let kind = match (sign, real) {
            (Sign::Add, true) => Kind::Add,
            (Sign::Add, false) => Kind::AddInteger,
            (Sign::Subtract, true) => Kind::Subtract,
            (Sign::Subtract, false) => Kind::SubtractInteger,
            (Sign::Multiply, true) => Kind::Multiply,
            (Sign::Multiply, false) => Kind::MultiplyInteger,
            (Sign::Divide, true) => Kind::Divide,
            (Sign::Divide, false) => Kind::DivideInteger,
            (Sign::Remainder, true) => Kind::Remainder,
            (Sign::Remainder, false) => Kind::RemainderInteger,
        };
        self.node(kind, &[(Pin::Left, &left), (Pin::Right, &right)], real)
    }

    fn build(&mut self, term: &Term) -> Result<Part, FormulaError> {
        Ok(match term {
            Term::Number(Some(whole), _) => self.written(Literal::Integer(*whole), false),
            Term::Number(None, real) => self.written(Literal::Float(*real), true),
            Term::Name(name) => self.named(name)?,
            Term::Negate(inner) => {
                let part = self.build(inner)?;
                match part.from {
                    From::Written(Literal::Integer(whole)) => Part {
                        from: From::Written(Literal::Integer(
                            whole.checked_neg().ok_or(FormulaError::IntegerRange)?,
                        )),
                        ..part
                    },
                    From::Written(Literal::Float(real)) => {
                        let negated = Float::new(-real.get()).ok_or(FormulaError::Syntax)?;
                        Part {
                            from: From::Written(Literal::Float(negated)),
                            ..part
                        }
                    }
                    _ => {
                        let zero = if part.real {
                            Literal::Float(Float::default())
                        } else {
                            Literal::Integer(0)
                        };
                        let zero = Part {
                            from: From::Written(zero),
                            height: 0,
                            ..part
                        };
                        self.apply(Sign::Subtract, zero, part)
                    }
                }
            }
            Term::Binary(sign, left, right) => {
                let left = self.build(left)?;
                let right = self.build(right)?;
                self.apply(*sign, left, right)
            }
        })
    }
}

impl Authoring {
    /// Place in `graph`, from `position`, the nodes that compute `formula`.
    pub(super) fn express(
        &self,
        graph: GraphId,
        formula: &str,
        position: Position,
    ) -> Result<Draft, StructureError> {
        let term = parse(formula).map_err(StructureError::Formula)?;
        let mut builder = Builder {
            authoring: self,
            graph,
            origin: position,
            nodes: Vec::new(),
            wires: Vec::new(),
            read: Vec::new(),
            rows: 0,
        };
        let part = builder.build(&term).map_err(StructureError::Formula)?;
        // A number or a name alone computes nothing.
        if part.height == 0 {
            return Err(StructureError::Formula(FormulaError::Nothing));
        }
        let mut draft = self.draft();
        let rewrite = Rewrite {
            insert: builder.nodes,
            connect: builder.wires,
            ..Rewrite::default()
        };
        draft.rewrites.push((graph, rewrite));
        draft.outcome.graph = Some(graph);
        Ok(draft)
    }
}
