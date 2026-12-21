//! The signatures of the classes a project adds to the engine, those of its scripts and those of
//! its extensions, written as the JSON the builder reads. It runs as a main loop of its own and
//! not as a scene tree, so that no autoload of the project starts. Arguments after `--`: the
//! file to write and the file that lists the names the engine has without the project.

use super::OURS;
use super::dict::{list, number, plain_list, table, text};
use godot::classes::file_access::ModeFlags;
use godot::classes::{ClassDb, DirAccess, FileAccess, Json, ResourceLoader, ResourceUid, Script};
use godot::global::{type_string, var_to_str};
use godot::prelude::*;
use godot::register::info::{MethodFlags, PropertyHint, PropertyUsageFlags};
use std::collections::HashSet;

const FORMAT: i64 = 2;
const SKIPPED: [&str; 2] = [".godot", "frameworks_generated"];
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
        let mut loaded: Vec<(String, Gd<Script>)> = Vec::new();
        let mut broken = VarArray::new();
        for path in scripts("res://") {
            let script = ResourceLoader::singleton()
                .load(&path)
                .and_then(|resource| resource.try_cast::<Script>().ok());
            match script {
                Some(script)
                    if script.can_instantiate() || !script.get_instance_base_type().is_empty() =>
                {
                    self.ours.insert(called(&script, &path));
                    loaded.push((path, script));
                }
                _ => broken.push(&path.to_variant()),
            }
        }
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
        for (path, script) in &loaded {
            found.push(&self.of_script(script, path).to_variant());
        }
        for name in &classes {
            found.push(&self.of_class(name).to_variant());
        }
        let mut all = VarDictionary::new();
        all.set("frameworks", &(FORMAT).to_variant());
        all.set("classes", &(found).to_variant());
        all.set("broken", &(broken).to_variant());
        all
    }

    fn of_script(&self, script: &Gd<Script>, path: &str) -> VarDictionary {
        let mut above = VarArray::new();
        let mut held: HashSet<String> = HashSet::new();
        let mut next = script.get_base_script();
        let first = next.clone();
        while let Some(base) = next {
            above.push(&called(&base, &base.get_path().to_string()).to_variant());
            next = base.get_base_script();
        }
        if let Some(base) = first {
            for item in base.get_script_method_list().iter_shared() {
                held.insert(text(&item, "name"));
            }
            for item in base.get_script_signal_list().iter_shared() {
                held.insert(["signal ", &text(&item, "name")].concat());
            }
            for item in base.get_script_property_list().iter_shared() {
                held.insert(["property ", &text(&item, "name")].concat());
            }
        }
        let mut methods = VarArray::new();
        for item in script.get_script_method_list().iter_shared() {
            let name = text(&item, "name");
            if !held.contains(&name) && !name.starts_with('@') {
                methods.push(&self.method(&item).to_variant());
            }
        }
        let mut properties = VarArray::new();
        for item in script.get_script_property_list().iter_shared() {
            let name = text(&item, "name");
            if usage(&item, PropertyUsageFlags::SCRIPT_VARIABLE)
                && !held.contains(&["property ", &name].concat())
            {
                properties.push(&self.property(&item).to_variant());
            }
        }
        let mut signals = VarArray::new();
        for item in script.get_script_signal_list().iter_shared() {
            if !held.contains(&["signal ", &text(&item, "name")].concat()) {
                signals.push(&self.signal(&item).to_variant());
            }
        }
        let mut constants = VarArray::new();
        for (name, value) in script.get_script_constant_map().iter_shared() {
            if let Ok(value) = value.try_to::<i64>() {
                constants.push(&constant(&name.stringify().to_string(), value).to_variant());
            }
        }
        let id = ResourceLoader::singleton().get_resource_uid(path);
        let uid = if id == -1 {
            String::new()
        } else {
            ResourceUid::singleton().id_to_text(id).to_string()
        };
        let mut whole = VarDictionary::new();
        whole.set("name", &(called(script, path)).to_variant());
        whole.set("path", &(path).to_variant());
        whole.set("uid", &(uid).to_variant());
        whole.set("above", &(above).to_variant());
        whole.set(
            "inherits",
            &(script.get_instance_base_type().to_string()).to_variant(),
        );
        whole.set("methods", &(methods).to_variant());
        whole.set("properties", &(properties).to_variant());
        whole.set("signals", &(signals).to_variant());
        whole.set("constants", &(constants).to_variant());
        whole
    }

    fn of_class(&self, name: &str) -> VarDictionary {
        let db = ClassDb::singleton();
        let class = StringName::from(name);
        let mut above = VarArray::new();
        let mut base = db.get_parent_class(&class).to_string();
        let inherits = base.clone();
        let mut chain = base.clone();
        while !chain.is_empty() && !self.known.contains(&chain) {
            above.push(&chain.to_variant());
            chain = db
                .get_parent_class(&StringName::from(chain.as_str()))
                .to_string();
        }
        if !base.is_empty() && self.known.contains(&base) {
            base = inherits;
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
        if kind == DICTIONARY {
            let parts: Vec<&str> = hint_text.split(';').collect();
            let whole = parts.len() == 2 && parts.iter().all(|part| self.is_type(part));
            if hint == PropertyHint::DICTIONARY_TYPE.ord() as i64 && whole {
                return ["typeddictionary::", &hint_text].concat();
            }
        }
        type_string(kind).to_string()
    }
}

fn constant(name: &str, value: i64) -> VarDictionary {
    let mut said = VarDictionary::new();
    said.set("name", &(name).to_variant());
    said.set("value", &(value).to_variant());
    said
}

fn called(script: &Gd<Script>, path: &str) -> String {
    let name = script.get_global_name().to_string();
    if name.is_empty() {
        path.trim_start_matches("res://").to_owned()
    } else {
        name
    }
}

/// The scripts of a folder and of those under it, but not of a folder that is told to be left
/// alone nor of the folders of the engine's own cache.
fn joined(folder: &str, name: &str) -> String {
    if folder.ends_with('/') {
        [folder, name].concat()
    } else {
        [folder, "/", name].concat()
    }
}

/// The scripts of a folder and of those under it.
fn scripts(folder: &str) -> Vec<String> {
    let mut found = Vec::new();
    if FileAccess::file_exists(&joined(folder, ".gdignore")) {
        return found;
    }
    for name in DirAccess::get_files_at(folder).as_slice() {
        let name = name.to_string();
        if name.ends_with(".gd") || name.ends_with(".cs") {
            found.push(joined(folder, &name));
        }
    }
    for name in DirAccess::get_directories_at(folder).as_slice() {
        let name = name.to_string();
        if !SKIPPED.contains(&name.as_str()) {
            found.extend(scripts(&joined(folder, &name)));
        }
    }
    found
}
