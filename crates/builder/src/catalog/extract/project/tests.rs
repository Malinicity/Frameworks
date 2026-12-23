use super::project;
use crate::json::parse;
use visual::catalog::{Availability, Catalog, Form, Owner, Unavailable};
use visual::semantic::{Holding, NativeSort, Receiver};

const DUMP: &str = r#"{"frameworks": 2, "broken": [], "classes": [
    {"name": "Enemy", "path": "res://enemy.gd", "inherits": "Node", "methods": [
        {"name": "twice", "is_static": true, "return_value": {"type": "int"}},
        {"name": "many", "is_vararg": true}
    ]},
    {"name": "Extension", "path": "", "inherits": "Node", "methods": [
        {"name": "shared", "is_static": true},
        {"name": "own"}
    ]},
    {"name": "DialogueRunner", "path": "", "inherits": "Node", "methods": [
        {"name": "choice_count", "return_value": {"type": "int"}},
        {"name": "choose", "return_value": {"type": "bool"}}
    ]}
]}"#;

fn engine() -> Option<Catalog> {
    let node = Owner {
        name: "Node".into(),
        sort: NativeSort::Class,
        holding: Holding::Identity,
        lineage: Vec::new(),
        required: Vec::new(),
        creatable: true,
        availability: Availability::Available,
        help: Box::default(),
        members: Vec::new(),
    };
    Catalog::new("4.8", vec![node], Vec::new())
}

/// A class of an extension that extends a scripting class is one too.
#[test]
fn a_class_of_a_scripting_language_is_not_taken_from_an_extension() -> Result<(), &'static str> {
    let mut owners = Vec::new();
    for held in engine().ok_or("no engine catalog")?.owners() {
        owners.push(held.clone());
    }
    let mut language = owners.first().ok_or("no node")?.clone();
    language.name = "ScriptExtension".into();
    language.availability = Availability::Unavailable(Unavailable::Scripting);
    owners.push(language);
    let engine = Catalog::new("4.8", owners, Vec::new()).ok_or("no catalog")?;
    let dump = r#"{"frameworks": 2, "broken": [], "classes": [
        {"name": "Mine", "path": "", "inherits": "ScriptExtension", "methods": [{"name": "run"}]},
        {"name": "Plain", "path": "", "inherits": "Node", "methods": []}
    ]}"#;
    let dump = parse(dump).ok_or("not json")?;
    let found = project(&dump, &engine).ok_or("not read")?.catalog;
    assert!(found.owner("Mine").is_none());
    // A class without methods is still a class that exists.
    assert!(
        found
            .owner("Plain")
            .is_some_and(|held| held.members.is_empty())
    );
    Ok(())
}

#[test]
fn a_function_of_a_project_is_offered_only_as_it_can_be_called() -> Result<(), &'static str> {
    let engine = engine().ok_or("no engine catalog")?;
    let dump = parse(DUMP).ok_or("not json")?;
    let found = project(&dump, &engine).ok_or("not read")?.catalog;
    let said = |owner: &str, name: &str| {
        let found = found.member(owner, name, |_| true);
        found.map(|(_, entry)| (entry.availability, &entry.form))
    };
    let (availability, form) = said("Enemy", "twice").ok_or("no static method")?;
    assert_eq!(availability, Availability::Available);
    // Of the runtime, what only reads is asked without an execution wire.
    let reads = |name| match said("DialogueRunner", name) {
        Some((_, Form::Method { reads, .. })) => Some(*reads),
        _ => None,
    };
    assert_eq!(reads("choice_count"), Some(true));
    assert_eq!(reads("choose"), Some(false));
    // Nothing else of a project is taken to change nothing.
    assert!(matches!(
        form,
        Form::Method {
            receiver: Receiver::Static,
            reads: false,
            ..
        }
    ));
    let refused = |owner, name, why| {
        said(owner, name).is_some_and(|(held, _)| held == Availability::Unavailable(why))
    };
    assert!(refused("Enemy", "many", Unavailable::Untyped));
    assert!(refused("Extension", "shared", Unavailable::Absent));
    assert!(said("Extension", "own").is_some_and(|(held, _)| held == Availability::Available));
    // A description of an earlier form is asked again, not read.
    let old = parse(r#"{"frameworks": 1, "classes": []}"#).ok_or("not json")?;
    assert!(project(&old, &engine).is_none());
    Ok(())
}
