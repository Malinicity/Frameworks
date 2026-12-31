use super::project;
use crate::json::parse;
use visual::catalog::{Availability, Catalog, Form, Owner, Type, Unavailable};
use visual::semantic::{Holding, NativeSort, Passing, Receiver};

const DUMP: &str = r#"{"frameworks": 2, "broken": [], "classes": [
    {"name": "Enemy", "path": "res://enemy.gd", "inherits": "Node", "methods": [
        {"name": "twice", "is_static": true, "return_value": {"type": "int"}},
        {"name": "many", "is_vararg": true}
    ]},
    {"name": "Extension", "path": "", "inherits": "Node", "methods": [
        {"name": "shared", "is_static": true},
        {"name": "own"}
    ]},
    {"name": "DialogueRunner", "path": "", "inherits": "Node", "is_instantiable": true, "methods": [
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
    // What the engine can make is what a scene may hold.
    let made = |name: &str| found.owner(name).map(|held| held.creatable);
    assert_eq!(made("DialogueRunner"), Some(true));
    assert_eq!(made("Enemy"), Some(false));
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
    let offered =
        |owner, name| said(owner, name).is_some_and(|(held, _)| held == Availability::Available);
    assert!(offered("Enemy", "many"));
    assert!(offered("Extension", "shared"));
    assert!(offered("Extension", "own"));
    assert!(matches!(
        said("Enemy", "many"),
        Some((_, Form::Method { dynamic: true, .. }))
    ));
    // A description of an earlier form is asked again, not read.
    let old = parse(r#"{"frameworks": 1, "classes": []}"#).ok_or("not json")?;
    assert!(project(&old, &engine).is_none());
    Ok(())
}

/// The number of a grant never changes; that of a notice is not a member to ask for.
#[test]
fn a_number_is_read_of_a_grant_and_not_of_a_notice() -> Result<(), &'static str> {
    let engine = engine().ok_or("no engine catalog")?;
    let dump = r#"{"frameworks": 2, "broken": [], "classes": [
        {"name": "GasGrant", "path": "", "inherits": "Node", "methods": [
            {"name": "number", "return_value": {"type": "int"}}
        ]},
        {"name": "GasNotice", "path": "", "inherits": "Node", "methods": [
            {"name": "number", "return_value": {"type": "int"}}
        ]}
    ]}"#;
    let dump = parse(dump).ok_or("not json")?;
    let found = project(&dump, &engine).ok_or("not read")?.catalog;
    let reads = |owner| match found.member(owner, "number", |_| true) {
        Some((_, entry)) => match &entry.form {
            Form::Method { reads, .. } => Some(*reads),
            _ => None,
        },
        None => None,
    };
    assert_eq!(reads("GasGrant"), Some(true));
    assert_eq!(reads("GasNotice"), Some(false));
    Ok(())
}

/// The level of a grant is asked; making a spec reads the source at that moment, so it keeps its
/// place in the run.
#[test]
fn a_level_is_asked_and_a_spec_is_made_in_its_turn() -> Result<(), &'static str> {
    let engine = engine().ok_or("no engine catalog")?;
    let dump = r#"{"frameworks": 2, "broken": [], "classes": [
        {"name": "GasGrant", "path": "", "inherits": "Node", "methods": [
            {"name": "level", "return_value": {"type": "float"}}
        ]},
        {"name": "AbilitySystemComponent", "path": "", "inherits": "Node", "methods": [
            {"name": "get_ability_level", "args": [{"name": "name", "type": "StringName"}],
             "return_value": {"type": "float"}},
            {"name": "make_effect_spec", "args": [{"name": "name", "type": "StringName"}],
             "return_value": {"type": "Object", "class_name": "RefCounted"}}
        ]}
    ]}"#;
    let dump = parse(dump).ok_or("not json")?;
    let found = project(&dump, &engine).ok_or("not read")?.catalog;
    let reads = |owner, name| match found.member(owner, name, |_| true) {
        Some((_, entry)) => match &entry.form {
            Form::Method { reads, .. } => Some(*reads),
            _ => None,
        },
        None => None,
    };
    assert_eq!(reads("GasGrant", "level"), Some(true));
    assert_eq!(
        reads("AbilitySystemComponent", "get_ability_level"),
        Some(true)
    );
    assert_eq!(
        reads("AbilitySystemComponent", "make_effect_spec"),
        Some(false)
    );
    Ok(())
}

/// Asking whether an objective is hidden changes nothing, as asking whether it is done does not.
#[test]
fn an_objective_is_asked_about_without_an_execution_wire() -> Result<(), &'static str> {
    let engine = engine().ok_or("no engine catalog")?;
    let dump = r#"{"frameworks": 2, "broken": [], "classes": [
        {"name": "QuestJournal", "path": "", "inherits": "Node", "methods": [
            {"name": "objective_hidden", "return_value": {"type": "bool"}}
        ]}
    ]}"#;
    let dump = parse(dump).ok_or("not json")?;
    let found = project(&dump, &engine).ok_or("not read")?.catalog;
    let (_, entry) = found
        .member("QuestJournal", "objective_hidden", |_| true)
        .ok_or("no member")?;
    assert!(matches!(&entry.form, Form::Method { reads: true, .. }));
    Ok(())
}

/// The engine types none of the list, and a graph still wires a list of bags to it.
#[test]
fn the_other_bags_of_a_trade_are_a_list_of_bags() -> Result<(), &'static str> {
    let engine = engine().ok_or("no engine catalog")?;
    let dump = r#"{"frameworks": 2, "broken": [], "classes": [
        {"name": "ItemBag", "path": "", "inherits": "Node", "methods": [
            {"name": "trade", "arguments": [{"name": "others", "type": "Array"}]},
            {"name": "worn_item_name", "arguments": [{"name": "slot", "type": "StringName"}],
             "return_value": {"type": "StringName"}}
        ]}
    ]}"#;
    let dump = parse(dump).ok_or("not json")?;
    let found = project(&dump, &engine).ok_or("not read")?.catalog;
    let form = |name| {
        let found = found.member("ItemBag", name, |_| true);
        found.map(|(_, entry)| &entry.form)
    };
    let Some(Form::Method { inputs, .. }) = form("trade") else {
        return Err("no trade");
    };
    let others = &inputs.first().ok_or("no parameter")?.slot;
    let bags = Type::List(Box::new(Type::Object("ItemBag".into())));
    assert_eq!((&others.ty, others.passing), (&bags, Passing::Untyped));
    // What a slot wears is asked without an execution wire.
    let asked = form("worn_item_name");
    assert!(matches!(asked, Some(Form::Method { reads: true, .. })));
    Ok(())
}
