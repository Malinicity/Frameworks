//! Values at the edge of the engine, as Rust: how each type of the program is
//! handed over and taken back. The catalog of real signatures says how the
//! engine spells a value; this only writes it.

use super::names::Names;
use crate::ir::Ty;
use visual::graph::{Builtin, Form};
use visual::semantic::{Holding, Passing, Width};

/// Whose signature the value belongs to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Edge {
    /// A member of the engine, which has enumerations of its own.
    Engine,
    /// A member the program registers: an enumeration is its number.
    Own,
    /// What a method of the engine that the program implements gives back.
    Given,
}

#[derive(Clone, Copy)]
pub(super) struct Cross<'a> {
    pub names: &'a Names<'a>,
    pub edge: Edge,
    /// The site a value without a counterpart is refused at.
    pub site: &'a str,
}

/// A type with how the engine spells it.
type As<'t> = (&'t Ty, Passing);

/// Whether `passing` says that a list is packed, unless it holds lists.
const fn packs(passing: Passing) -> bool {
    matches!(passing, Passing::Packed | Passing::Short | Passing::Bytes)
}

/// How the parts of a collection are spelled.
const fn part(ty: &Ty, whole: Passing) -> Passing {
    match (ty, whole) {
        (_, Passing::Variant | Passing::Untyped) => Passing::Variant,
        // A packed list inside another one keeps its form. Any other list or
        // map inside a typed one says nothing of what it holds.
        (Ty::List(_), _) if packs(whole) => whole,
        (Ty::List(_) | Ty::Set(_) | Ty::Map(..), _) => Passing::Untyped,
        // A method of the engine names objects, never their absence.
        (Ty::Object(..), _) => Passing::Required,
        (Ty::Int, Passing::Bytes) => Passing::Narrow(Width::U8),
        (Ty::Int, Passing::Short) => Passing::Narrow(Width::I32),
        (Ty::Float, Passing::Short) => Passing::Single,
        _ => Passing::Natural,
    }
}

/// Whether a list of `of` is one of the packed forms of the engine.
fn is_packed(of: &Ty, passing: Passing) -> bool {
    packs(passing) && !matches!(of, Ty::List(_))
}

/// Whether handing over `ty` makes a value of any type, which is a method of a
/// trait the module must have at hand.
pub(super) fn loosens(ty: &Ty, passing: Passing) -> bool {
    passing == Passing::Variant
        || match ty {
            Ty::List(of) | Ty::Set(of) => loosens(of, part(of, passing)),
            Ty::Map(by, of) => loosens(by, part(by, passing)) || loosens(of, part(of, passing)),
            _ => false,
        }
}

/// A closure that gives the outcome of `body` for `name`; one that only
/// answers it is the lint `redundant_closure`.
fn closure(name: &str, body: &str) -> String {
    if body == name {
        String::from("Ok")
    } else {
        ["|", name, "| ", &done(body)].concat()
    }
}

/// What gives the outcome of `body`: one that `body` unwraps is given as it
/// is, not unwrapped and wrapped again.
pub(super) fn done(body: &str) -> String {
    match body.strip_suffix('?') {
        Some(outcome) => String::from(outcome),
        None => ["Ok(", body, ")"].concat(),
    }
}

/// Whether values of `ty` have a form the engine can carry.
pub(crate) fn crosses(ty: &Ty) -> bool {
    match ty {
        Ty::Int | Ty::Float | Ty::Bool | Ty::Text | Ty::Enum(_) => true,
        Ty::Object(..) | Ty::Builtin(_) | Ty::Stored(_) => true,
        Ty::List(of) | Ty::Set(of) => crosses(of),
        Ty::Map(by, of) => crosses(by) && crosses(of),
        Ty::Struct(_) | Ty::Weak(_) | Ty::Maybe(_) => false,
    }
}

pub(super) fn builtin(of: Builtin) -> String {
    let name = match of {
        Builtin::Rid => "Rid",
        Builtin::Aabb => "Aabb",
        other => other.label(),
    };
    ["godot::builtin::", name].concat()
}

impl Cross<'_> {
    fn call(&self, verb: &str, args: &[&str]) -> String {
        [
            "support::",
            verb,
            "(",
            &args.join(", "),
            ", ",
            self.site,
            ")?",
        ]
        .concat()
    }

    fn object(&self, verb: &str, class: crate::ir::Qual, place: &str) -> String {
        let verb = [verb, "::<", &self.names.class_path(class), ">"].concat();
        self.call(&verb, &[&["&", place].concat()])
    }

    /// A closure over one part of a collection, named by value where its type
    /// is copied and by reference where not.
    fn each(&self, ty: &Ty, name: &str, body: &str) -> String {
        if ty.is_plain() {
            ["|&", name, "| ", &done(body)].concat()
        } else {
            closure(name, body)
        }
    }

    /// How the parts of a collection are spelled in this signature. The
    /// program's own members take the empty slots Godot lets anyone leave in a
    /// list of objects.
    fn part_of(&self, ty: &Ty, whole: Passing) -> Passing {
        match part(ty, whole) {
            Passing::Required if self.edge == Edge::Own => Passing::Natural,
            held => held,
        }
    }

    /// `place` as an owned value of the engine.
    pub fn value(&self, (ty, passing): As<'_>, place: &str) -> String {
        if passing == Passing::Variant {
            return self.loose(ty, place);
        }
        match ty {
            Ty::Int => match passing {
                Passing::Narrow(_) => self.call("give", &[place]),
                Passing::Flags if self.edge == Edge::Given => String::from(place),
                Passing::Flags => self.call("flags", &[place]),
                _ => String::from(place),
            },
            Ty::Float => match passing {
                Passing::Single => self.call("narrow", &[place]),
                _ => String::from(place),
            },
            Ty::Text => ["godot::builtin::GString::from(", place, ".as_str())"].concat(),
            Ty::Stored(_) => ["support::located(&", place, ")"].concat(),
            Ty::Enum(_) => {
                let number = ["support::Numbered::number(", place, ")"].concat();
                match self.edge {
                    Edge::Own | Edge::Given => number,
                    Edge::Engine => self.call("ordinal", &[&number]),
                }
            }
            Ty::Object(class, _) | Ty::Weak(class) => {
                let verb = match passing {
                    Passing::Required => "reach",
                    _ => "reach_optional",
                };
                self.object(verb, *class, place)
            }
            Ty::List(of) => {
                let item = self.value((of, self.part_of(of, passing)), "item");
                let each = self.each(of, "item", &item);
                let verb = if is_packed(of, passing) {
                    "packed"
                } else {
                    "array"
                };
                self.widened(
                    passing,
                    ["support::", verb, "(&", place, ", ", &each, ")?"].concat(),
                )
            }
            Ty::Set(of) => {
                let item = self.value((of, self.part_of(of, passing)), "item");
                let each = self.each(of, "item", &item);
                let made = ["support::array(", place, ".items(), ", &each, ")?"].concat();
                self.widened(passing, made)
            }
            Ty::Map(by, of) => {
                let made = self.dictionary((by, of), passing, place);
                match (self.edge, passing) {
                    (Edge::Engine | Edge::Given, Passing::Untyped) => {
                        [&made, ".upcast_any_dictionary()"].concat()
                    }
                    _ => made,
                }
            }
            _ if ty.is_plain() => String::from(place),
            _ => [place, ".clone()"].concat(),
        }
    }

    /// A list whose items the engine does not type, as it asks for it.
    fn widened(&self, passing: Passing, made: String) -> String {
        match (self.edge, passing) {
            (Edge::Engine | Edge::Given, Passing::Untyped) => {
                [&made, ".upcast_any_array()"].concat()
            }
            _ => made,
        }
    }

    fn dictionary(&self, (by, of): (&Ty, &Ty), passing: Passing, place: &str) -> String {
        let key = self.value((by, self.part_of(by, passing)), "key");
        let held = self.value((of, self.part_of(of, passing)), "held");
        let sign = |ty: &Ty| if ty.is_plain() { "&" } else { "" };
        let names = ["|", sign(by), "key, ", sign(of), "held| Ok(("].concat();
        let body = [names.as_str(), &key, ", ", &held, "))"].concat();
        ["support::dictionary(&", place, ", ", &body, ")?"].concat()
    }

    /// `place` as a value of any type.
    /// The lookup of an object handed over, for a caller that makes the engine's value
    /// only later: a dead object is a fault whether or not anybody takes it. None for a
    /// value that is no object itself.
    pub fn looked_up(&self, ty: &Ty, place: &str) -> Option<String> {
        match ty {
            Ty::Object(class, _) => Some(self.object("reach_optional", *class, place)),
            _ => None,
        }
    }

    fn loose(&self, ty: &Ty, place: &str) -> String {
        let held = match ty {
            Ty::Enum(_) => ["support::Numbered::number(", place, ")"].concat(),
            Ty::Object(class, _) | Ty::Weak(class) => self.object("reach_optional", *class, place),
            Ty::List(of) | Ty::Set(of) => {
                let items = if matches!(ty, Ty::Set(_)) {
                    [place, ".items()"].concat()
                } else {
                    ["&", place].concat()
                };
                let each = self.each(of, "item", &self.loose(of, "item"));
                ["support::array(", &items, ", ", &each, ")?"].concat()
            }
            Ty::Map(by, of) => self.dictionary((by, of), Passing::Variant, place),
            Ty::Stored(_) => ["support::located(&", place, ")"].concat(),
            _ => String::from(place),
        };
        [&held, ".to_variant()"].concat()
    }

    /// `place` as an argument of a function of the engine.
    pub fn argument(&self, (ty, passing): As<'_>, place: &str) -> String {
        let value = || self.value((ty, passing), place);
        if passing == Passing::Variant {
            return ["&", &value()].concat();
        }
        match ty {
            Ty::Text => [place, ".as_str()"].concat(),
            Ty::Object(..) | Ty::Weak(_) if passing != Passing::Required => {
                [&value(), ".as_ref()"].concat()
            }
            Ty::Builtin(_) if !ty.is_plain() => ["&", place].concat(),
            Ty::Object(..) | Ty::Weak(_) | Ty::List(_) | Ty::Set(_) | Ty::Map(..) => {
                ["&", &value()].concat()
            }
            _ => value(),
        }
    }

    /// What the engine gave, as a value of the program.
    pub fn taken(&self, (ty, passing): As<'_>, given: &str) -> String {
        if passing == Passing::Variant {
            return self.tightened(ty, given);
        }
        match ty {
            Ty::Int => match passing {
                Passing::Narrow(_) => self.call("wide", &[given]),
                Passing::Flags => self.call("bits", &[given]),
                _ => String::from(given),
            },
            Ty::Float => match passing {
                Passing::Single => self.call("double", &[given]),
                _ => self.call("finite", &[given]),
            },
            Ty::Text => [given, ".to_string()"].concat(),
            Ty::Stored(_) => ["support::Stored::at(&", given, ")"].concat(),
            Ty::Enum(_) => match self.edge {
                Edge::Own | Edge::Given => self.call("case", &[given]),
                Edge::Engine => self.call("numbered", &[given]),
            },
            Ty::Object(class, holding) => {
                let made = match holding {
                    Holding::Counted => ["support::Held::from(", given, ")"].concat(),
                    Holding::Identity => ["support::Ref::from(", given, ")"].concat(),
                };
                if self.names.is_shared(*class) {
                    return self.names.among(*class, &made, self.site);
                }
                made
            }
            Ty::Weak(_) => ["support::Ref::from(", given, ")"].concat(),
            Ty::Builtin(of) if matches!(of.form(), Form::Reals(_)) => {
                self.call("measured", &[given])
            }
            Ty::List(of) | Ty::Set(of) => {
                let item = self.taken((of, self.part_of(of, passing)), "item");
                let verb = if is_packed(of, passing) {
                    "unpacked"
                } else {
                    "list"
                };
                let list = [
                    "support::",
                    verb,
                    "(&",
                    given,
                    ", ",
                    &closure("item", &item),
                    ")?",
                ];
                self.gathered(ty, list.concat())
            }
            Ty::Map(by, of) => {
                let key = self.taken((by, self.part_of(by, passing)), "key");
                let held = self.taken((of, self.part_of(of, passing)), "held");
                let each = ["|key, held| Ok((", &key, ", ", &held, "))"].concat();
                ["support::map(&", given, ", ", &each, ")?"].concat()
            }
            _ => String::from(given),
        }
    }

    /// A set is the list it crosses as, with no item twice.
    fn gathered(&self, ty: &Ty, list: String) -> String {
        match ty {
            Ty::Set(_) => self.call("unique", &[&list]),
            _ => list,
        }
    }

    /// A value of any type, as the type its user expects.
    fn tightened(&self, ty: &Ty, given: &str) -> String {
        let seen = ["&", given].concat();
        match ty {
            Ty::List(of) | Ty::Set(of) => {
                let item = closure("item", &self.tightened(of, "item"));
                self.gathered(ty, self.call("loose_list", &[&seen, &item]))
            }
            Ty::Map(by, of) => {
                let key = self.tightened(by, "key");
                let held = self.tightened(of, "held");
                let each = ["|key, held| Ok((", &key, ", ", &held, "))"].concat();
                self.call("loose_map", &[&seen, &each])
            }
            _ => {
                let own = Cross {
                    edge: Edge::Own,
                    ..*self
                };
                let verb = ["typed::<", &own.spelled((ty, Passing::Natural)), ">"].concat();
                own.taken((ty, Passing::Natural), &self.call(&verb, &[&seen]))
            }
        }
    }

    /// The engine's type for a value of the program, as a member it registers
    /// states it.
    pub fn spelled(&self, (ty, passing): As<'_>) -> String {
        let object = |class: &crate::ir::Qual| {
            ["godot::obj::Gd<", &self.names.class_path(*class), ">"].concat()
        };
        if passing == Passing::Variant {
            return String::from("godot::builtin::Variant");
        }
        match ty {
            Ty::Int => match passing {
                Passing::Narrow(width) => String::from(width.word()),
                _ => String::from("i64"),
            },
            Ty::Enum(_) => String::from("i64"),
            Ty::Float if passing == Passing::Single => String::from("f32"),
            Ty::Float => String::from("f64"),
            Ty::Bool => String::from("bool"),
            Ty::Object(class, _) | Ty::Weak(class) if passing == Passing::Required => object(class),
            Ty::Object(class, _) | Ty::Weak(class) => ["Option<", &object(class), ">"].concat(),
            Ty::Builtin(of) => builtin(*of),
            Ty::List(_) | Ty::Set(_) if passing == Passing::Untyped => {
                String::from(match self.edge {
                    Edge::Given => "godot::builtin::AnyArray",
                    _ => "godot::builtin::VarArray",
                })
            }
            Ty::Map(..) if passing == Passing::Untyped => String::from(match self.edge {
                Edge::Given => "godot::builtin::AnyDictionary",
                _ => "godot::builtin::VarDictionary",
            }),
            Ty::List(of) | Ty::Set(of) => {
                let held = self.spelled((of, self.part_of(of, passing)));
                let array = if is_packed(of, passing) {
                    "godot::builtin::PackedArray<"
                } else {
                    "godot::builtin::Array<"
                };
                [array, &held, ">"].concat()
            }
            Ty::Map(by, of) => {
                let key = self.spelled((by, self.part_of(by, passing)));
                let held = self.spelled((of, self.part_of(of, passing)));
                ["godot::builtin::Dictionary<", &key, ", ", &held, ">"].concat()
            }
            Ty::Text | Ty::Struct(_) | Ty::Stored(_) | Ty::Maybe(_) => {
                String::from("godot::builtin::GString")
            }
        }
    }

    /// The value the engine is given when there is none.
    pub fn absent(&self, (ty, passing): As<'_>) -> &'static str {
        match ty {
            Ty::List(_) | Ty::Set(_) | Ty::Map(..)
                if self.edge == Edge::Given && passing == Passing::Untyped =>
            {
                match ty {
                    Ty::Map(..) => "VarDictionary::new().upcast_any_dictionary()",
                    _ => "VarArray::new().upcast_any_array()",
                }
            }
            Ty::Builtin(Builtin::Callable) => "Callable::invalid()",
            Ty::Builtin(Builtin::Rid) => "Rid::Invalid",
            Ty::Builtin(Builtin::Plane) => "Plane::invalid()",
            _ => "Default::default()",
        }
    }
}
