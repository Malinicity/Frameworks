//! One member of the engine, with its signature as a document can hold it.

use super::{Reader, is, items, named, qualified};
use crate::catalog::{binding, defaults, types};
use crate::json::Json;
use compiler::Fnv;
use visual::catalog::{
    Availability, Default, Entry, Form, GLOBAL, Parameter, Slot, Type, Unavailable,
};
use visual::graph::{DataType, Literal};
use visual::semantic::{Index, Passing, Receiver};

/// The digest of a declaration: everything but its description.
fn digest(of: &Json) -> u64 {
    fn feed(hash: &mut Fnv, of: &Json) {
        match of {
            Json::Null => hash.blob(b"null"),
            Json::Bool(held) => hash.blob(held.to_string().as_bytes()),
            Json::Number(held) => hash.blob(held.as_bytes()),
            Json::Text(held) => hash.blob(held.as_bytes()),
            Json::List(items) => {
                hash.number(items.len() as u128);
                items.iter().for_each(|item| feed(hash, item));
            }
            Json::Object(members) => {
                for (name, held) in members.iter().filter(|(name, _)| name != "description") {
                    hash.blob(name.as_bytes());
                    feed(hash, held);
                }
            }
        }
    }
    let mut hash = Fnv::new();
    feed(&mut hash, of);
    hash.finish()
}

/// The parts of a declaration that names its owner, its type and itself.
#[derive(Clone, Copy)]
pub(super) struct Of<'a> {
    pub owner: &'a str,
    pub method: &'a str,
}

/// The class every stored value comes from.
const RESOURCE: &str = "Resource";
/// The method that makes an object of what it is asked of.
const INSTANTIATE: &str = "instantiate";
/// How the engine names the others that answer with an object made for the
/// call, so that asking again would answer another.
const MAKING: [&str; 4] = ["duplicate", "create_", "generate_", "make_"];
/// Sorts of functions that only compute.
const PURE: [&str; 1] = ["math"];
/// Functions of other sorts that only compute.
const PURE_FUNCTIONS: [&str; 8] = [
    "typeof",
    "type_convert",
    "str",
    "error_string",
    "type_string",
    "var_to_str",
    "hash",
    "is_same",
];

/// A value nobody types.
pub(super) const ANY: Slot = Slot {
    ty: Type::Any,
    passing: Passing::Variant,
};

impl<'j> Reader<'j> {
    fn slot(&self, of: Of<'_>, name: &str, held: &Json) -> Result<Slot, Unavailable> {
        let said = named(held, "type");
        let text = match binding::retyped(of.owner, of.method, name) {
            Some(text) => text,
            None => said,
        };
        let meta = held.get("meta").and_then(Json::text);
        let mut slot = types::slot(&self.names, text, meta)?;
        // Still passed as a plain list: a graph names its objects by their engine class.
        if let Some(class) = binding::listed(of.owner, of.method, name) {
            slot.ty = Type::List(Box::new(Type::Object(class.into())));
        }
        if binding::is_required(of.owner, of.method, name) {
            slot.passing = Passing::Required;
        }
        Ok(slot)
    }

    fn parameter(&self, of: Of<'_>, held: &Json) -> Result<Parameter, Unavailable> {
        let name = named(held, "name");
        let slot = self.slot(of, name, held)?;
        let default = held.get("default_value").and_then(Json::text).map(|text| {
            let ty = slot.ty.stated(DataType::Text, &|_| None);
            Default {
                text: text.into(),
                value: ty.and_then(|ty| defaults::literal(ty, text)),
            }
        });
        Ok(Parameter {
            name: name.into(),
            slot,
            default,
        })
    }

    pub(super) fn parameters(
        &self,
        of: Of<'_>,
        held: &Json,
    ) -> (Vec<Parameter>, Option<Unavailable>) {
        let mut ports = Vec::new();
        for held in items(held, "arguments") {
            match self.parameter(of, held) {
                Ok(port) => ports.push(port),
                Err(reason) => return (Vec::new(), Some(reason)),
            }
        }
        (ports, None)
    }

    fn makes(&self, name: &str, held: &Json) -> bool {
        let returned = held.get("return_value");
        let returned = returned.map_or("", |held| named(held, "type"));
        let object = self.names.has_class(returned);
        name == INSTANTIATE || object && MAKING.iter().any(|word| name.starts_with(word))
    }

    /// What a method, a function or a method of a value type is.
    pub(super) fn method(&self, owner: &str, held: &Json, excluded: Option<Unavailable>) -> Entry {
        let name = named(held, "name");
        let of = Of {
            owner,
            method: name,
        };
        let (inputs, refused) = self.parameters(of, held);
        let result = match (held.get("return_value"), named(held, "return_type")) {
            (Some(held), _) => Some(self.slot(of, "", held)),
            (None, "") => None,
            (None, text) => Some(types::slot(&self.names, text, None)),
        };
        let (output, wrong) = match result {
            Some(Ok(slot)) => (Some(slot), None),
            Some(Err(reason)) => (None, Some(reason)),
            None => (None, None),
        };
        let reads = is(held, "is_const")
            || PURE.contains(&named(held, "category"))
            || PURE_FUNCTIONS.contains(&name);
        let reason = excluded.or(refused).or(wrong);
        self.entry(
            (owner, name),
            held,
            reason,
            Form::Method {
                receiver: if is(held, "is_static") || held.get("category").is_some() {
                    Receiver::Static
                } else {
                    Receiver::Instance
                },
                overridable: is(held, "is_virtual"),
                dynamic: is(held, "is_vararg"),
                reads: reads
                    && output.is_some()
                    && !binding::advances(owner, name)
                    && !self.makes(name, held),
                inputs,
                output,
            },
        )
    }

    pub(super) fn entry(
        &self,
        (owner, name): (&str, &str),
        held: &Json,
        reason: Option<Unavailable>,
        form: Form,
    ) -> Entry {
        let help = named(held, "description");
        let note = self.notes.of(owner, name);
        Entry {
            name: name.into(),
            revision: digest(held),
            form,
            availability: reason.map_or(Availability::Available, Availability::Unavailable),
            help: match note {
                Some(note) => [note, "\n", help].concat().into(),
                None => help.into(),
            },
        }
    }

    /// The method `name` of `class` or of one above it, as the binding has it.
    fn accessor(&self, class: &'j str, name: &str) -> Option<(&'j str, &'j Json)> {
        let above = self.lineage(class);
        std::iter::once(class).chain(above).find_map(|class| {
            let methods = items(self.classes.get(class)?, "methods");
            let found = methods.iter().find(|held| named(held, "name") == name)?;
            let offered = binding::method(class, name).is_none() && !is(found, "is_virtual");
            offered.then_some((class, found))
        })
    }

    /// A property, through its methods when the binding has both, and by its
    /// name when not.
    pub(super) fn property(&self, class: &'j str, held: &'j Json) -> Entry {
        let (getter, setter) = (named(held, "getter"), named(held, "setter"));
        let index = held.get("index").and_then(Json::whole);
        let index = index.filter(|index| *index >= 0);
        let read = self.accessor(class, getter);
        // One whose value may be left out is not called as a setter.
        let write = self.accessor(class, setter).filter(|(_, method)| {
            let last = items(method, "arguments").last();
            last.is_some_and(|held| held.get("default_value").is_none())
        });
        let whole = read.is_some() && (setter.is_empty() || write.is_some());
        let through = read.filter(|_| whole).and_then(|(owner, method)| {
            let of = Of {
                owner,
                method: getter,
            };
            let slot = self.slot(of, "", method.get("return_value")?).ok()?;
            let index = match index {
                Some(value) => {
                    let first = items(method, "arguments").first()?;
                    let passing = self.slot(of, named(first, "name"), first).ok()?.passing;
                    Some(Index { value, passing })
                }
                None => None,
            };
            Some((slot, index))
        });
        let (getter, slot, index) = match through {
            Some((slot, index)) => (getter, Ok(slot), index),
            None => ("", self.named_type(named(held, "type")), None),
        };
        let name = named(held, "name");
        let (slot, reason) = match slot {
            Ok(slot) => (slot, None),
            Err(reason) => (ANY, Some(reason)),
        };
        self.entry(
            (class, name),
            held,
            reason,
            Form::Property {
                getter: getter.into(),
                setter: setter.into(),
                index,
                slot,
            },
        )
    }

    /// The type of a property that is reached by its name. One that admits
    /// several classes is the one they all come from.
    pub(super) fn named_type(&self, text: &str) -> Result<Slot, Unavailable> {
        let text = if text.contains(',') { RESOURCE } else { text };
        let slot = types::slot(&self.names, text, None)?;
        // A typed list or map keeps saying so: the engine takes one only as
        // such. A packed one it converts by itself.
        let kept = slot.ty.is_collection() && slot.passing == Passing::Natural;
        let passing = if kept { slot.passing } else { Passing::Variant };
        Ok(Slot { passing, ..slot })
    }

    fn constant(&self, owner: &str, held: &Json) -> Option<Entry> {
        let value = match held.get("value")? {
            Json::Text(text) => {
                let ty = types::slot(&self.names, named(held, "type"), None).ok()?.ty;
                defaults::literal(ty.stated(DataType::Text, &|_| None)?, text)?
            }
            number => Literal::Integer(number.whole()?),
        };
        let name = named(held, "name");
        Some(self.entry((owner, name), held, None, Form::Constant(value)))
    }

    /// The constants of `of`, and the bits of its sets of bits.
    pub(super) fn constants(&self, owner: &str, of: &Json, enums: &str, plain: &str) -> Vec<Entry> {
        let sets = items(of, enums).iter().filter(|held| {
            let scope = Some(owner).filter(|owner| *owner != GLOBAL);
            self.names.is_flags(&qualified(scope, named(held, "name")))
        });
        let bits = sets.flat_map(|held| items(held, "values"));
        let held = items(of, plain).iter().chain(bits);
        held.filter_map(|held| self.constant(owner, held)).collect()
    }
}
