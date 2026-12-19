//! A value that is known before the program runs.

use super::{Qual, Ty};
use visual::graph::{Builtin, Parts, SymbolId};
use visual::semantic::Holding;

/// A constant of any type, with every structure field spelled out.
#[derive(Clone, Debug, PartialEq)]
pub enum Const {
    Int(i64),
    Float(f64),
    Bool(bool),
    Text(String),
    Case(Qual, SymbolId),
    Null(Qual, Holding),
    Released(Qual),
    Stored { of: Qual, uid: String, path: String },
    Builtin(Builtin, Parts),
    Record(Qual, Vec<Const>),
    List(Ty, Vec<Const>),
    Set(Ty, Vec<Const>),
    Map(Ty, Ty, Vec<(Const, Const)>),
}

impl Const {
    pub fn ty(&self) -> Ty {
        match self {
            Self::Int(_) => Ty::Int,
            Self::Float(_) => Ty::Float,
            Self::Bool(_) => Ty::Bool,
            Self::Text(_) => Ty::Text,
            Self::Case(of, _) => Ty::Enum(*of),
            Self::Null(class, holding) => Ty::Object(*class, *holding),
            Self::Released(class) => Ty::Weak(*class),
            Self::Stored { of, .. } => Ty::Stored(*of),
            Self::Builtin(of, _) => Ty::Builtin(*of),
            Self::Record(of, _) => Ty::Struct(*of),
            Self::List(of, _) => Ty::List(Box::new(of.clone())),
            Self::Set(of, _) => Ty::Set(Box::new(of.clone())),
            Self::Map(by, of, _) => Ty::Map(Box::new(by.clone()), Box::new(of.clone())),
        }
    }
}
