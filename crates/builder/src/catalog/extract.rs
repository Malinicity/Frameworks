//! What the engine dumps of its interface, read as a catalog.
//!
//! A member whose signature a document cannot hold, or that the binding does
//! not offer, stays with the reason. A dump without a part it must have is
//! refused whole.

mod members;
mod project;

pub(super) use project::{Found, project};

use super::binding;
use super::notes::Notes;
use crate::json::Json;
use members::Of;
use std::collections::{BTreeMap, BTreeSet};
use visual::catalog::{
    Availability, Catalog, Domain, Form, GLOBAL, Owner, Slot, TEXT, Type, Unavailable,
};
use visual::graph::{Builtin, DataType};
use visual::semantic::{Holding, NativeSort, Passing, Requirement};

/// The names the engine declares.
#[derive(Default)]
pub(super) struct Names<'j> {
    classes: BTreeSet<&'j str>,
    domains: BTreeSet<String>,
    flags: BTreeSet<String>,
}

impl Names<'_> {
    pub fn has_class(&self, name: &str) -> bool {
        self.classes.contains(name) && binding::class(name).is_none()
    }

    pub fn has_domain(&self, name: &str) -> bool {
        self.domains.contains(name)
    }

    pub fn is_flags(&self, name: &str) -> bool {
        self.flags.contains(name)
    }

    /// A set of bits is a whole number whose parts are constants.
    pub fn flags(&self, name: &str) -> Result<Slot, Unavailable> {
        self.is_flags(name)
            .then_some(Slot {
                ty: Type::Plain(DataType::Integer),
                passing: Passing::Flags,
            })
            .ok_or(Unavailable::Untyped)
    }
}

type Classes<'j> = BTreeMap<&'j str, &'j Json>;

struct Reader<'j> {
    names: Names<'j>,
    classes: Classes<'j>,
    singletons: BTreeSet<&'j str>,
    notes: &'j Notes,
}

fn named<'j>(of: &'j Json, key: &str) -> &'j str {
    let Some(text) = of.get(key).and_then(Json::text) else {
        return "";
    };
    text
}

fn is(of: &Json, key: &str) -> bool {
    of.get(key).and_then(Json::boolean) == Some(true)
}

fn items<'j>(of: &'j Json, key: &str) -> &'j [Json] {
    of.get(key).map_or(&[], Json::list)
}

fn qualified(owner: Option<&str>, name: &str) -> String {
    match owner {
        Some(owner) => [owner, ".", name].concat(),
        None => String::from(name),
    }
}

impl<'j> Reader<'j> {
    fn new(dump: &'j Json, notes: &'j Notes) -> Option<Self> {
        let classes = items(dump, "classes");
        let classes: Classes<'j> = classes.iter().map(|of| (named(of, "name"), of)).collect();
        let singletons = items(dump, "singletons").iter();
        let singletons: BTreeSet<&str> = singletons.map(|of| named(of, "name")).collect();
        if classes.is_empty() || singletons.is_empty() {
            return None;
        }
        let mut names = Names {
            // The shared instances are used through their own functions.
            classes: classes
                .keys()
                .copied()
                .filter(|name| !singletons.contains(name))
                .collect(),
            ..Names::default()
        };
        let mut declare = |owner: Option<&str>, of: &Json| {
            let name = qualified(owner, named(of, "name"));
            if is(of, "is_bitfield") || binding::is_flags(&name) {
                names.flags.insert(name);
            } else {
                names.domains.insert(name);
            }
        };
        for of in items(dump, "global_enums") {
            declare(None, of);
        }
        for list in ["classes", "builtin_classes"] {
            for class in items(dump, list) {
                for of in items(class, "enums") {
                    declare(Some(named(class, "name")), of);
                }
            }
        }
        Some(Self {
            names,
            classes,
            singletons,
            notes,
        })
    }

    /// Every class `name` inherits from, nearest first.
    fn lineage(&self, name: &str) -> Vec<&'j str> {
        let mut above = Vec::new();
        let mut at = self.classes.get(name).map(|of| named(of, "inherits"));
        while let Some(name) = at.filter(|name| !name.is_empty()) {
            // A dump that says a class is above itself ends here.
            if above.contains(&name) {
                break;
            }
            above.push(name);
            at = self.classes.get(name).map(|of| named(of, "inherits"));
        }
        above
    }

    /// The methods a class that extends `name` must define, and whether it can
    /// define them all.
    fn required(&self, name: &str) -> (Vec<Requirement>, bool) {
        let mut found: Vec<Requirement> = Vec::new();
        let mut whole = true;
        let above = self.lineage(name).into_iter();
        for owner in std::iter::once(name).chain(above) {
            let Some(of) = self.classes.get(owner) else {
                continue;
            };
            for held in items(of, "methods") {
                let called = named(held, "name");
                let needed = match binding::presence(name, called) {
                    Some(needed) => needed,
                    None => is(held, "is_required"),
                };
                if !needed || found.iter().any(|held| &*held.name == called) {
                    continue;
                }
                found.push(Requirement {
                    name: called.into(),
                    constant: is(held, "is_const"),
                });
                let entry = self.method(owner, held, binding::method(owner, called));
                whole &= !matches!(entry.availability, Availability::Unavailable(_));
            }
        }
        found.sort_by(|a, b| a.name.cmp(&b.name));
        (found, whole)
    }

    fn class(&self, name: &'j str, of: &'j Json) -> Owner {
        let shared = self.singletons.contains(name);
        let mut members = self.constants(name, of, "enums", "constants");
        for held in items(of, "methods") {
            let reason = binding::method(name, named(held, "name"));
            members.push(self.method(name, held, reason));
        }
        members.extend(
            items(of, "properties")
                .iter()
                .map(|held| self.property(name, held)),
        );
        for held in items(of, "signals") {
            let called = named(held, "name");
            let of = Of {
                owner: name,
                method: called,
            };
            let (parameters, refused) = self.parameters(of, held);
            let form = Form::Signal { parameters };
            members.push(self.entry((name, called), held, refused, form));
        }
        let (required, whole) = self.required(name);
        let availability = match binding::class(name) {
            Some(reason) => Availability::Unavailable(reason),
            None if named(of, "api_type") == "editor" => Availability::Editor,
            None => Availability::Available,
        };
        for member in &mut members {
            if binding::scripting(name, &member.name) {
                member.availability = Availability::Unavailable(Unavailable::Scripting);
            } else if member.availability == Availability::Available {
                member.availability = availability;
            }
        }
        Owner {
            name: name.into(),
            sort: if shared {
                NativeSort::Singleton
            } else {
                NativeSort::Class
            },
            holding: if is(of, "is_refcounted") {
                Holding::Counted
            } else {
                Holding::Identity
            },
            lineage: self.lineage(name).into_iter().map(Box::from).collect(),
            required,
            creatable: is(of, "is_instantiable")
                && !shared
                && !binding::is_abstract(name)
                && binding::class(name).is_none()
                && whole,
            availability,
            help: self.described(name, of),
            members,
        }
    }

    fn described(&self, name: &str, of: &Json) -> Box<str> {
        let parts = [
            self.notes.of(name, ""),
            Some(named(of, "brief_description")),
            Some(named(of, "description")),
        ];
        let parts = parts.into_iter().flatten().filter(|part| !part.is_empty());
        let parts: Vec<&str> = parts.collect();
        parts.join("\n").into()
    }

    /// A value type: its methods and its constants. Its parts are read and
    /// put together by nodes of the language.
    fn builtin(&self, name: &str, of: &Json) -> Owner {
        let mut members = self.constants(name, of, "enums", "constants");
        members.extend(
            items(of, "methods")
                .iter()
                .map(|held| self.method(name, held, None)),
        );
        Owner {
            name: name.into(),
            sort: NativeSort::Builtin,
            holding: Holding::Identity,
            lineage: Vec::new(),
            required: Vec::new(),
            creatable: false,
            availability: Availability::Available,
            help: self.described(name, of),
            members,
        }
    }
}

/// The cases of `of`: the first name of each number.
fn domain(name: String, of: &Json) -> Domain {
    let mut cases: Vec<(Box<str>, i64)> = Vec::new();
    for held in items(of, "values") {
        let Some(value) = held.get("value").and_then(Json::whole) else {
            continue;
        };
        if !cases.iter().any(|(_, known)| *known == value) {
            cases.push((named(held, "name").into(), value));
        }
    }
    Domain {
        name: name.into(),
        cases,
    }
}

/// The catalog that `dump` describes. `None` if it lacks a part every dump has
/// or repeats a name.
pub(super) fn catalog(dump: &Json, notes: &Notes) -> Option<Catalog> {
    let engine = named(dump.get("header")?, "version_full_name");
    let reader = Reader::new(dump, notes)?;
    let functions = items(dump, "utility_functions");
    if engine.is_empty() || functions.is_empty() {
        return None;
    }
    let mut owners: Vec<Owner> = Vec::new();
    for (name, of) in &reader.classes {
        owners.push(reader.class(name, of));
    }
    for of in items(dump, "builtin_classes") {
        let name = named(of, "name");
        if name == TEXT || Builtin::of_label(name).is_some() {
            owners.push(reader.builtin(name, of));
        }
    }
    let mut members = reader.constants(GLOBAL, dump, "global_enums", "global_constants");
    members.extend(functions.iter().map(|held| {
        let reason = binding::utility(named(held, "name"));
        reader.method(GLOBAL, held, reason)
    }));
    owners.push(Owner {
        name: GLOBAL.into(),
        sort: NativeSort::Utility,
        holding: Holding::Identity,
        lineage: Vec::new(),
        required: Vec::new(),
        creatable: false,
        availability: Availability::Available,
        help: Box::default(),
        members,
    });
    let mut domains = Vec::new();
    let globals = items(dump, "global_enums").iter().map(|of| (None, of));
    let scoped = ["classes", "builtin_classes"].into_iter().flat_map(|list| {
        items(dump, list).iter().flat_map(|class| {
            let owner = named(class, "name");
            items(class, "enums")
                .iter()
                .map(move |of| (Some(owner), of))
        })
    });
    for (owner, of) in globals.chain(scoped) {
        let name = qualified(owner, named(of, "name"));
        if reader.names.has_domain(&name) {
            domains.push(domain(name, of));
        }
    }
    Catalog::new(engine, owners, domains)
}
