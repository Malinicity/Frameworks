//! Reading a stored catalog back.

use super::super::{
    Availability, Catalog, Default, Domain, Entry, Form, Owner, Parameter, Slot, Type, Unavailable,
};
use super::{CONSTANT, CatalogError, MAGIC, READER};
use crate::document::read_literal;
use crate::graph::{Builtin, DataType, Literal};
use crate::semantic::{Holding, Index, NativeSort, Passing, Receiver, Requirement};

fn unescaped(text: &str) -> Option<Box<str>> {
    if !text.contains('\\') {
        return Some(text.into());
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text.chars();
    while let Some(character) = rest.next() {
        out.push(match character {
            '\\' => match rest.next()? {
                '\\' => '\\',
                't' => '\t',
                'n' => '\n',
                'r' => '\r',
                _ => return None,
            },
            other => other,
        });
    }
    Some(out.into())
}

fn type_of(words: &mut std::str::Split<'_, char>) -> Option<Type> {
    let word = words.next()?;
    if let Some(name) = word.strip_prefix('@') {
        return Some(Type::Object(name.into()));
    }
    if let Some(name) = word.strip_prefix('#') {
        return Some(Type::Enumeration(name.into()));
    }
    Some(match word {
        "?" => Type::Any,
        "list" => Type::List(Box::new(type_of(words)?)),
        "map" => Type::Map(Box::new(type_of(words)?), Box::new(type_of(words)?)),
        other => {
            let mut plain = DataType::PRIMITIVE.into_iter();
            let plain = plain.find(|ty| ty.label() == other);
            Type::Plain(plain.or_else(|| Builtin::of_word(other).map(DataType::Builtin))?)
        }
    })
}

struct Fields<'a>(std::str::Split<'a, char>);

impl<'a> Fields<'a> {
    fn raw(&mut self) -> Option<&'a str> {
        self.0.next()
    }

    fn text(&mut self) -> Option<Box<str>> {
        unescaped(self.raw()?)
    }

    fn slot(&mut self) -> Option<Slot> {
        Some(Slot {
            ty: type_of(&mut self.raw()?.split(' '))?,
            passing: Passing::of_word(self.raw()?)?,
        })
    }

    fn availability(&mut self) -> Option<Availability> {
        Some(match self.raw()? {
            "yes" => Availability::Available,
            "editor" => Availability::Editor,
            other => {
                let mut reasons = Unavailable::ALL.into_iter();
                Availability::Unavailable(reasons.find(|reason| reason.word() == other)?)
            }
        })
    }

    fn literal(&mut self) -> Option<Literal> {
        read_literal(&self.text()?)
    }
}

fn parameter(fields: &mut Fields<'_>) -> Option<Parameter> {
    let (name, slot) = (fields.text()?, fields.slot()?);
    let default = fields.text().map(|text| Default {
        text,
        value: fields.literal(),
    });
    Some(Parameter {
        name,
        slot,
        default,
    })
}

fn member(word: &str, fields: &mut Fields<'_>) -> Option<Entry> {
    let (name, revision) = (fields.text()?, fields.raw()?.parse().ok()?);
    let (availability, help) = (fields.availability()?, fields.text()?);
    let form = match word {
        "method" => {
            let marks = fields.raw()?;
            let output = match fields.0.clone().next() {
                Some(_) => Some(fields.slot()?),
                None => None,
            };
            let receiver = if marks.contains('s') {
                Receiver::Static
            } else {
                Receiver::Instance
            };
            Form::Method {
                receiver,
                overridable: marks.contains('v'),
                dynamic: marks.contains('d'),
                reads: marks.contains('r'),
                inputs: Vec::new(),
                output,
            }
        }
        "property" => Form::Property {
            getter: fields.text()?,
            setter: fields.text()?,
            slot: fields.slot()?,
            index: match fields.raw() {
                Some(value) => Some(Index {
                    value: value.parse().ok()?,
                    passing: Passing::of_word(fields.raw()?)?,
                }),
                None => None,
            },
        },
        "signal" => Form::Signal {
            parameters: Vec::new(),
        },
        _ => Form::Constant(fields.literal()?),
    };
    Some(Entry {
        name,
        revision,
        form,
        availability,
        help,
    })
}

fn owner(word: &str, fields: &mut Fields<'_>) -> Option<Owner> {
    let name = fields.text()?;
    let holding = match fields.raw()? {
        "identity" => Holding::Identity,
        "counted" => Holding::Counted,
        _ => return None,
    };
    let required = fields.raw()?.split(' ').filter(|name| !name.is_empty());
    let required = required.map(|said| {
        let name = said.strip_suffix(CONSTANT);
        Requirement {
            constant: name.is_some(),
            name: name.map_or(said, |name| name).into(),
        }
    });
    let required = required.collect();
    let creatable = fields.raw()? == "new";
    let (availability, help) = (fields.availability()?, fields.text()?);
    let sort = match word {
        "class" => NativeSort::Class,
        "singleton" => NativeSort::Singleton,
        "builtin" => NativeSort::Builtin,
        "utility" => NativeSort::Utility,
        _ => NativeSort::Script {
            uid: fields.text()?,
            path: fields.text()?,
            engine: fields.text()?,
        },
    };
    Some(Owner {
        name,
        sort,
        holding,
        lineage: fields.0.by_ref().map(Box::from).collect(),
        required,
        creatable,
        availability,
        help,
        members: Vec::new(),
    })
}

fn records(text: &str) -> Option<Catalog> {
    let mut lines = text.split('\n');
    let mut head = Fields(lines.next()?.split('\t'));
    head.raw().filter(|word| *word == MAGIC)?;
    head.raw()?;
    let engine = head.text()?;
    let mut owners: Vec<Owner> = Vec::new();
    let mut domains = Vec::new();
    loop {
        let mut fields = Fields(lines.next()?.split('\t'));
        match fields.raw()? {
            "end" => return Catalog::new(&engine, owners, domains),
            "domain" => {
                let name = fields.text()?;
                let mut cases = Vec::new();
                while let Some(case) = fields.text() {
                    cases.push((case, fields.raw()?.parse().ok()?));
                }
                domains.push(Domain { name, cases });
            }
            "pin" => {
                let held = owners.last_mut()?.members.last_mut()?;
                match &mut held.form {
                    Form::Method { inputs: ports, .. } | Form::Signal { parameters: ports } => {
                        ports.push(parameter(&mut fields)?);
                    }
                    Form::Property { .. } | Form::Constant(_) => return None,
                }
            }
            word @ ("method" | "property" | "signal" | "constant") => {
                let held = member(word, &mut fields)?;
                owners.last_mut()?.members.push(held);
            }
            word @ ("class" | "singleton" | "builtin" | "utility" | "script") => {
                owners.push(owner(word, &mut fields)?);
            }
            _ => return None,
        }
    }
}

/// The catalog stored as `text`.
pub fn read(text: &str) -> Result<Catalog, CatalogError> {
    let mut head = text.lines().take(1).flat_map(|line| line.split('\t'));
    if head.next() == Some(MAGIC) && head.next() != Some(READER) {
        return Err(CatalogError::Version);
    }
    records(text).ok_or(CatalogError::Damaged)
}
