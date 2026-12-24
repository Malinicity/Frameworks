//! What the scenes, resources and scripts of a project name of its library,
//! with the identity of who declares it. Two of them tell what became of a
//! name that a scene still uses.

use super::contract::callable;
use super::exported::shown;
use super::names::{Names, ident, plain};
use crate::ir::{Class, Program, Qual, SignalId, Ty};
use visual::graph::Builtin;

const HEADER: &str = "frameworks-contract 1";

/// A declaration of a document.
pub type Declared = (u128, u32);

/// How a scene keeps a value.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Kept {
    Flag,
    Whole,
    Real,
    Text,
    Name,
    Path,
    /// A number for each case, in the order they are declared.
    Cases(Vec<(u32, i64)>),
    /// Any other type, by what it is.
    Other(String),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Sort {
    Property(Kept),
    Signal,
    Method,
}

/// A member the engine sees.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Seen {
    pub id: Declared,
    pub name: String,
    pub sort: Sort,
}

/// A class the engine sees, with what it inherits from others of the project.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Relied {
    pub id: Declared,
    pub name: String,
    /// The class of the engine it extends.
    pub base: String,
    pub members: Vec<Seen>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Contract {
    pub classes: Vec<Relied>,
}

const fn declared(id: Qual) -> Declared {
    (id.document, id.id.number())
}

fn label(ty: &Ty) -> String {
    let two = |word: &str, first: &Ty, second: &Ty| {
        [word, " ", &label(first), " ", &label(second)].concat()
    };
    match ty {
        Ty::Int | Ty::Enum(_) => String::from("int"),
        Ty::Float => String::from("float"),
        Ty::Bool => String::from("bool"),
        Ty::Builtin(of) => String::from(of.label()),
        Ty::List(of) | Ty::Set(of) => ["list ", &label(of)].concat(),
        Ty::Map(by, of) => two("map", by, of),
        Ty::Object(..) | Ty::Weak(_) => String::from("object"),
        Ty::Text | Ty::Stored(_) | Ty::Struct(_) | Ty::Maybe(_) => String::from("text"),
    }
}

fn kept(program: &Program, ty: &Ty) -> Kept {
    match ty {
        Ty::Int => Kept::Whole,
        Ty::Float => Kept::Real,
        Ty::Bool => Kept::Flag,
        Ty::Text | Ty::Stored(_) => Kept::Text,
        Ty::Builtin(Builtin::StringName) => Kept::Name,
        Ty::Builtin(Builtin::NodePath) => Kept::Path,
        Ty::Enum(id) => {
            let cases = program.enumeration(*id).into_iter();
            let cases = cases.flat_map(|held| &held.cases);
            Kept::Cases(
                cases
                    .map(|case| (case.id.number(), case.discriminant))
                    .collect(),
            )
        }
        other => Kept::Other(label(other)),
    }
}

fn relied(program: &Program, names: &Names<'_>, class: &Class) -> Relied {
    let mut members = Vec::new();
    for (_, member, held) in shown(class) {
        members.push(Seen {
            id: declared(member.id),
            name: plain(&held.name),
            sort: Sort::Property(kept(program, &member.ty)),
        });
    }
    for signal in &class.signals {
        let owner = class.id;
        members.push(Seen {
            id: declared(signal.id),
            name: names.signal(SignalId {
                owner,
                id: signal.id,
            }),
            sort: Sort::Signal,
        });
    }
    for function in callable(program, class) {
        members.push(Seen {
            id: declared(function.id),
            name: ident(&function.name),
            sort: Sort::Method,
        });
    }
    let base = class.engine.first();
    Relied {
        id: declared(class.id),
        name: ident(&class.name),
        base: base.map_or_else(|| String::from("Node"), String::clone),
        members,
    }
}

pub(super) fn contract(program: &Program, names: &Names<'_>) -> Contract {
    let classes = program.built().map(|class| relied(program, names, class));
    Contract {
        classes: classes.collect(),
    }
}

impl Kept {
    fn text(&self) -> String {
        let word = match self {
            Self::Flag => "flag",
            Self::Whole => "whole",
            Self::Real => "real",
            Self::Text => "text",
            Self::Name => "name",
            Self::Path => "path",
            Self::Cases(cases) => {
                let each = cases.iter().flat_map(|(id, number)| {
                    [" ".into(), id.to_string(), ":".into(), number.to_string()]
                });
                return ["cases".into()].into_iter().chain(each).collect();
            }
            Self::Other(of) => return ["other ", of].concat(),
        };
        String::from(word)
    }

    fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "flag" => Self::Flag,
            "whole" => Self::Whole,
            "real" => Self::Real,
            "text" => Self::Text,
            "name" => Self::Name,
            "path" => Self::Path,
            _ => {
                if let Some(of) = text.strip_prefix("other ") {
                    return Some(Self::Other(of.into()));
                }
                let cases = text.strip_prefix("cases")?.split_whitespace().map(|case| {
                    let (id, number) = case.split_once(':')?;
                    Some((id.parse().ok()?, number.parse().ok()?))
                });
                return cases.collect::<Option<_>>().map(Self::Cases);
            }
        })
    }
}

impl Contract {
    /// One line for each class and member, its parts between tabs.
    pub fn text(&self) -> String {
        let mut out = String::from(HEADER);
        let mut row = |tag: &str, id: Declared, parts: [&str; 2]| {
            let [document, number] = [id.0.to_string(), id.1.to_string()];
            let [name, what] = parts;
            out.push('\n');
            out.push_str(&[tag, &document, &number, name, what].join("\t"));
        };
        for class in &self.classes {
            row("class", class.id, [&class.name, &class.base]);
            for member in &class.members {
                let (tag, what) = match &member.sort {
                    Sort::Property(kept) => ("property", kept.text()),
                    Sort::Signal => ("signal", String::new()),
                    Sort::Method => ("method", String::new()),
                };
                row(tag, member.id, [&member.name, &what]);
            }
        }
        out.push('\n');
        out
    }

    /// What [`Contract::text`] wrote, or nothing for any other text.
    pub fn parse(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        if lines.next() != Some(HEADER) {
            return None;
        }
        let mut contract = Self::default();
        for line in lines {
            let parts: Vec<&str> = line.split('\t').collect();
            let [tag, document, number, name, what] = parts.as_slice() else {
                return None;
            };
            let id = (document.parse().ok()?, number.parse().ok()?);
            let name = String::from(*name);
            let sort = match *tag {
                "class" => {
                    contract.classes.push(Relied {
                        id,
                        name,
                        base: String::from(*what),
                        members: Vec::new(),
                    });
                    continue;
                }
                "property" => Sort::Property(Kept::parse(what)?),
                "signal" => Sort::Signal,
                "method" => Sort::Method,
                _ => return None,
            };
            let class = contract.classes.last_mut()?;
            class.members.push(Seen { id, name, sort });
        }
        Some(contract)
    }
}
