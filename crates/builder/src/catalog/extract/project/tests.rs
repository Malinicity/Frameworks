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
    // Nothing of a project is taken to change nothing.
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
