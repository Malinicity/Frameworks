//! The signatures of the classes the extensions of a project add to the engine, written as the JSON
//! the builder reads. It runs in a temporary project that holds those extensions and nothing else of
//! the project, so that no autoload of it starts. A script is not a class here. Arguments after `--`: the
//! file to write and the file that lists the names the engine has without the project.

use super::OURS;
use super::dict::{list, number, plain_list, table, text};
use godot::classes::file_access::ModeFlags;
use godot::classes::{ClassDb, FileAccess, Json};
use godot::global::{type_string, var_to_str};
use godot::prelude::*;
use godot::register::info::{MethodFlags, PropertyHint, PropertyUsageFlags};
use std::collections::HashSet;

const FORMAT: i64 = 2;
/// What a class of ours is called: the tools' own classes are not the project's.
const NIL: i64 = 0;
const INT: i64 = 2;
const OBJECT: i64 = 24;
const DICTIONARY: i64 = 27;
const ARRAY: i64 = 28;
const FIRST_TYPE: i64 = 1;
const LAST_TYPE: i64 = 38;

/// Writes the file the builder reads. `answer` is where, `listed` the file of the names the engine
/// has without the project.
pub(super) fn run(answer: &str, listed: &str) -> Result<String, String> {
    let listed = FileAccess::get_file_as_string(listed).to_string();
    let found = Names::new(&listed).inspect();
    let Some(mut file) = FileAccess::open(answer, ModeFlags::WRITE) else {
        return Err(String::from("catalog: the answer cannot be written"));
    };
    file.store_string(&Json::stringify(&found.to_variant()));
    Ok(String::from("FRAMEWORKS_CATALOG_PASS"))
}

fn usage(item: &VarDictionary, flag: PropertyUsageFlags) -> bool {
    number(item, "usage") & flag.ord() as i64 != 0
}

struct Names {
    known: HashSet<String>,
    plain: HashSet<String>,
    ours: HashSet<String>,
}

impl Names {
    fn new(listed: &str) -> Self {
        Self {
            known: listed
                .lines()
                .filter(|line| !line.is_empty())
                .map(String::from)
                .collect(),
            plain: (FIRST_TYPE..=LAST_TYPE)
                .map(|kind| type_string(kind).to_string())
                .collect(),
            ours: HashSet::new(),
        }
    }

    fn is_type(&self, name: &str) -> bool {
        self.plain.contains(name) || self.known.contains(name) || self.ours.contains(name)
    }

    fn inspect(mut self) -> VarDictionary {
        let db = ClassDb::singleton();
        let mut classes = Vec::new();
        for name in db.get_class_list().as_slice() {
            let name = name.to_string();
            let own = OURS.contains(&name.as_str());
            let marked = db
                .class_has_method_ex(&StringName::from(name.as_str()), "fault_site")
                .no_inheritance(true)
                .done();
            if !self.known.contains(&name) && !marked && !own {
                self.ours.insert(name.clone());
                classes.push(name);
            }
        }
        let mut found = VarArray::new();
        for name in &classes {
            found.push(&self.of_class(name).to_variant());
        }
        let mut all = VarDictionary::new();
        all.set("frameworks", &(FORMAT).to_variant());
        all.set("classes", &(found).to_variant());
        all.set("broken", &(VarArray::new()).to_variant());
        all
    }

    fn of_class(&self, name: &str) -> VarDictionary {
        let db = ClassDb::singleton();
        let class = StringName::from(name);
        let parent = |of: &str| db.get_parent_class(&StringName::from(of)).to_string();
        let (between, base) = lineage(name, &self.known, parent);
        let mut above = VarArray::new();
        for held in between {
            above.push(&held.to_variant());
        }
        let mut methods = VarArray::new();
        for item in db
            .class_get_method_list_ex(&class)
            .no_inheritance(true)
            .done()
            .iter_shared()
        {
            methods.push(&self.method(&item).to_variant());
        }
        let mut properties = VarArray::new();
        for item in db
            .class_get_property_list_ex(&class)
            .no_inheritance(true)
            .done()
            .iter_shared()
        {
            let heading = PropertyUsageFlags::GROUP.ord()
                | PropertyUsageFlags::SUBGROUP.ord()
                | PropertyUsageFlags::CATEGORY.ord();
            if number(&item, "usage") & heading as i64 == 0 {
                properties.push(&self.property(&item).to_variant());
            }
        }
        let mut signals = VarArray::new();
        for item in db
            .class_get_signal_list_ex(&class)
            .no_inheritance(true)
            .done()
            .iter_shared()
        {
            signals.push(&self.signal(&item).to_variant());
        }
        let mut constants = VarArray::new();
        let listed = db
            .class_get_integer_constant_list_ex(&class)
            .no_inheritance(true)
            .done();
        for held in listed.as_slice() {
            let value = db.class_get_integer_constant(&class, &StringName::from(&held.to_string()));
            constants.push(&constant(&held.to_string(), value).to_variant());
        }
        let mut whole = VarDictionary::new();
        whole.set("name", &(name).to_variant());
        whole.set("path", &("").to_variant());
        whole.set("uid", &("").to_variant());
        whole.set("above", &(above).to_variant());
        whole.set("inherits", &(base).to_variant());
        // What the engine can make is what a scene may hold a node of.
        whole.set(
            "is_instantiable",
            &(db.can_instantiate(&class)).to_variant(),
        );
        whole.set("methods", &(methods).to_variant());
        whole.set("properties", &(properties).to_variant());
        whole.set("signals", &(signals).to_variant());
        whole.set("constants", &(constants).to_variant());
        whole
    }

    fn property(&self, item: &VarDictionary) -> VarDictionary {
        let mut said = VarDictionary::new();
        said.set("name", &(text(item, "name")).to_variant());
        said.set("type", &(self.typed(item, "Variant")).to_variant());
        said
    }

    fn signal(&self, item: &VarDictionary) -> VarDictionary {
        let mut said = VarDictionary::new();
        said.set("name", &(text(item, "name")).to_variant());
        said.set("arguments", &(self.ports(item)).to_variant());
        said
    }

    fn method(&self, item: &VarDictionary) -> VarDictionary {
        let mut said = VarDictionary::new();
        let name = text(item, "name");
        said.set("name", &(name.clone()).to_variant());
        said.set("arguments", &(self.ports(item)).to_variant());
        let gives = self.typed(&table(item, "return"), "");
        if !gives.is_empty() {
            let mut value = VarDictionary::new();
            value.set("type", &(gives).to_variant());
            said.set("return_value", &(value).to_variant());
        }
        let flags = number(item, "flags");
        let has = |flag: MethodFlags| flags & flag.ord() as i64 != 0;
        said.set(
            "is_virtual",
            &(has(MethodFlags::VIRTUAL) && name.starts_with('_')).to_variant(),
        );
        said.set("is_static", &(has(MethodFlags::STATIC)).to_variant());
        said.set("is_vararg", &(has(MethodFlags::VARARG)).to_variant());
        said
    }

    fn ports(&self, item: &VarDictionary) -> VarArray {
        let defaults = plain_list(item, "default_args");
        let given = list(item, "args");
        let first = given.len().saturating_sub(defaults.len());
        let mut found = VarArray::new();
        for (at, argument) in given.iter_shared().enumerate() {
            let mut port = VarDictionary::new();
            port.set("name", &(text(&argument, "name")).to_variant());
            port.set("type", &(self.typed(&argument, "Variant")).to_variant());
            if at >= first
                && let Some(default) = defaults.get(at - first)
            {
                port.set(
                    "default_value",
                    &(var_to_str(&default).to_string()).to_variant(),
                );
            }
            found.push(&port.to_variant());
        }
        found
    }

    /// The type of a value as the engine writes it in the dump of its interface. One without a
    /// type is of any, unless it is the result of what gives none.
    fn typed(&self, item: &VarDictionary, none: &str) -> String {
        let name = text(item, "class_name");
        let kind = number(item, "type");
        let hint = number(item, "hint");
        let hint_text = text(item, "hint_string");
        if kind == NIL {
            return if usage(item, PropertyUsageFlags::NIL_IS_VARIANT) {
                String::from("Variant")
            } else {
                none.to_owned()
            };
        }
        if kind == INT
            && usage(item, PropertyUsageFlags::CLASS_IS_ENUM)
            && self.known.contains(&["enum::", &name].concat())
        {
            return ["enum::", &name].concat();
        }
        if kind == OBJECT {
            let name = if name.is_empty() && hint == PropertyHint::RESOURCE_TYPE.ord() as i64 {
                hint_text
            } else {
                name
            };
            return if self.known.contains(&name) || self.ours.contains(&name) {
                name
            } else {
                String::from("Object")
            };
        }
        if kind == ARRAY
            && hint == PropertyHint::ARRAY_TYPE.ord() as i64
            && self.is_type(&hint_text)
        {
            return ["typedarray::", &hint_text].concat();
        }
        // A property a scene keeps states its items as `kind:` or `kind/hint:name`.
        let exported = hint == PropertyHint::TYPE_STRING.ord() as i64;
        if kind == ARRAY
            && exported
            && let Some(of) = self.exported(&hint_text)
        {
            return ["typedarray::", &of].concat();
        }
        if kind == DICTIONARY
            && exported
            && let Some((by, of)) = hint_text.split_once(';')
            && let Some((by, of)) = self.exported(by).zip(self.exported(of))
        {
            return ["typeddictionary::", &by, ";", &of].concat();
        }
        if kind == DICTIONARY {
            let parts: Vec<&str> = hint_text.split(';').collect();
            let whole = parts.len() == 2 && parts.iter().all(|part| self.is_type(part));
            if hint == PropertyHint::DICTIONARY_TYPE.ord() as i64 && whole {
                return ["typeddictionary::", &hint_text].concat();
            }
        }
        type_string(kind).to_string()
    }

    /// The type of one part of an exported collection; none where it names no
    /// type a document can state.
    fn exported(&self, part: &str) -> Option<String> {
        let (head, name) = part.split_once(':')?;
        let kind = head.split('/').next()?.parse::<i64>().ok()?;
        match kind {
            OBJECT => self.is_type(name).then(|| name.to_owned()),
            ARRAY | DICTIONARY | NIL => None,
            FIRST_TYPE..=LAST_TYPE => Some(type_string(kind).to_string()),
            _ => None,
        }
    }
}

fn constant(name: &str, value: i64) -> VarDictionary {
    let mut said = VarDictionary::new();
    said.set("name", &(name).to_variant());
    said.set("value", &(value).to_variant());
    said
}

/// The classes between `name` and the nearest one above it that is `known`
/// without the project, nearest first, and that one.
fn lineage(
    name: &str,
    known: &HashSet<String>,
    parent: impl Fn(&str) -> String,
) -> (Vec<String>, String) {
    let mut above = Vec::new();
    let mut base = parent(name);
    while !base.is_empty() && !known.contains(&base) {
        let next = parent(&base);
        above.push(std::mem::replace(&mut base, next));
    }
    (above, base)
}

#[cfg(test)]
mod tests;
