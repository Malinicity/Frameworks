//! Types and values checked against the declarations that define them.

use super::{SymbolError, Symbols};
use crate::graph::{DataType, Element, Key, Literal, SymbolId};

impl Symbols {
    /// Whether every declaration `ty` mentions exists and is of the right
    /// kind. A type that fails this takes no new nodes; stored uses of it are
    /// kept and diagnosed.
    pub fn declares_type(&self, ty: DataType) -> bool {
        let element = |element: Element| match element {
            Element::Struct(id) => self.structure(id).is_some(),
            Element::Enum(id) => self.enumeration(id).is_some(),
            Element::Object(id) => self.class(id).is_some() || self.import(id).is_some(),
            _ => true,
        };
        let key = |key: Key| match key {
            Key::Enum(id) => self.enumeration(id).is_some(),
            _ => true,
        };
        match ty {
            DataType::List(of) => element(of),
            DataType::Set(of) => key(of),
            DataType::Map(by, of) => key(by) && element(of),
            other => Element::of(other).is_none_or(element),
        }
    }

    /// The type as an author reads it: `DamageInfo`, `list<f32>`.
    pub fn type_name(&self, ty: DataType) -> String {
        let mut out = String::new();
        self.write_type(ty, &mut out);
        out
    }

    fn write_type(&self, ty: DataType, out: &mut String) {
        let named = |name: Option<&str>, out: &mut String| {
            out.push_str(match name {
                Some(name) => name,
                None => "missing type",
            });
        };
        match ty {
            DataType::Struct(id) => named(self.structure(id).map(|item| &*item.name), out),
            DataType::Enum(id) => named(self.enumeration(id).map(|item| &*item.name), out),
            DataType::Object(id) => {
                let class = self.class(id).map(|item| &*item.name);
                named(class.or(self.import(id).map(|item| &*item.name)), out);
            }
            DataType::List(of) => {
                out.push_str("list<");
                self.write_type(of.ty(), out);
                out.push('>');
            }
            DataType::Set(of) => {
                out.push_str("set<");
                self.write_type(of.ty(), out);
                out.push('>');
            }
            DataType::Map(key, of) => {
                out.push_str("map<");
                self.write_type(key.ty(), out);
                out.push_str(", ");
                self.write_type(of.ty(), out);
                out.push('>');
            }
            primitive => out.push_str(primitive.label()),
        }
    }

    /// Whether `value` may be held by a document with these declarations. A
    /// value of a type that is no longer declared cannot be checked and is
    /// kept as it is.
    pub fn admit_value(&self, value: &Literal) -> Result<(), SymbolError> {
        value.admit().map_err(SymbolError::InvalidDefault)?;
        self.check(value)
    }

    fn check(&self, value: &Literal) -> Result<(), SymbolError> {
        match value {
            Literal::Case { of, case } => match self.enumeration(*of) {
                Some(owner) if owner.case(*case).is_none() => Err(SymbolError::MissingCase),
                _ => Ok(()),
            },
            Literal::Record { of, fields } => {
                let Some(owner) = self.structure(*of) else {
                    return Ok(());
                };
                for (id, held) in fields {
                    let field = owner.fields.iter().find(|field| field.id == *id);
                    let field = field.ok_or(SymbolError::MissingField)?;
                    if field.ty() != held.data_type() || matches!(held, Literal::Absent(_)) {
                        return Err(SymbolError::FieldType);
                    }
                    self.check(held)?;
                }
                Ok(())
            }
            Literal::List { items, .. } | Literal::Set { items, .. } => {
                items.iter().try_for_each(|item| self.check(item))
            }
            Literal::Map { entries, .. } => entries.iter().try_for_each(|(key, held)| {
                self.check(key)?;
                self.check(held)
            }),
            _ => Ok(()),
        }
    }

    /// `value` without the parts these declarations no longer admit: fields
    /// that are gone or changed type, and cases that are gone. A value whose
    /// own case is gone is left without a value.
    pub fn conform(&self, value: &Literal) -> Literal {
        let kept = |held: &Literal| match self.conform(held) {
            Literal::Absent(_) => None,
            conformed => Some(conformed),
        };
        match value {
            Literal::Case { of, case } => match self.enumeration(*of) {
                Some(owner) if owner.case(*case).is_none() => Literal::Absent(DataType::Enum(*of)),
                _ => value.clone(),
            },
            Literal::Record { of, fields } => {
                let Some(owner) = self.structure(*of) else {
                    return value.clone();
                };
                let fields = fields.iter().filter_map(|(id, held)| {
                    let field = owner.fields.iter().find(|field| field.id == *id)?;
                    if field.ty() != held.data_type() {
                        return None;
                    }
                    Some((*id, kept(held)?))
                });
                Literal::Record {
                    of: *of,
                    fields: fields.collect(),
                }
            }
            Literal::List { of, items } => Literal::List {
                of: *of,
                items: items.iter().filter_map(kept).collect(),
            },
            Literal::Set { of, items } => Literal::Set {
                of: *of,
                items: items.iter().filter_map(kept).collect(),
            },
            Literal::Map { key, of, entries } => Literal::Map {
                key: *key,
                of: *of,
                entries: entries
                    .iter()
                    .filter_map(|(at, held)| Some((kept(at)?, kept(held)?)))
                    .collect(),
            },
            other => other.clone(),
        }
    }

    /// Whether some structure contains itself by value, directly or through
    /// other structures. A collection or an object reference is indirection
    /// and does not count.
    pub(super) fn has_value_cycle(&self) -> bool {
        #[derive(Clone, Copy, Eq, PartialEq)]
        enum State {
            New,
            Open,
            Done,
        }
        let mut states = vec![State::New; self.structures.len()];
        let mut stack: Vec<(usize, usize)> = Vec::new();
        let index_of = |id: SymbolId| self.structures.iter().position(|s| s.id == id);
        for start in 0..self.structures.len() {
            if states.get(start) != Some(&State::New) {
                continue;
            }
            stack.push((start, 0));
            if let Some(state) = states.get_mut(start) {
                *state = State::Open;
            }
            while let Some((at, field)) = stack.last_mut() {
                let current = *at;
                let structure = self.structures.get(current);
                let Some(port) = structure.and_then(|s| s.fields.get(*field)) else {
                    if let Some(state) = states.get_mut(current) {
                        *state = State::Done;
                    }
                    stack.pop();
                    continue;
                };
                *field += 1;
                let DataType::Struct(inner) = port.ty() else {
                    continue;
                };
                let Some(next) = index_of(inner) else {
                    continue;
                };
                match states.get_mut(next) {
                    Some(state @ State::New) => {
                        *state = State::Open;
                        stack.push((next, 0));
                    }
                    Some(State::Open) => return true,
                    _ => {}
                }
            }
        }
        false
    }
}

impl Symbols {
    /// The nominal types as a graph needs them to admit connections.
    pub(crate) fn nominals(&self) -> std::sync::Arc<crate::graph::Nominals> {
        let structures = self.structures.iter().map(|item| item.id);
        let enumerations = self.enumerations.iter().map(|item| item.id);
        let classes = self.classes.iter().map(|item| item.id);
        let imports = self.imports.iter().map(|item| item.id);
        let declared = structures.chain(enumerations).chain(classes).chain(imports);
        let bases = self.classes.iter().filter_map(|item| {
            let base = self.class(item.base?)?;
            Some((item.id, base.id))
        });
        let nominals = crate::graph::Nominals::new(declared.collect(), bases.collect());
        std::sync::Arc::new(nominals)
    }
}
