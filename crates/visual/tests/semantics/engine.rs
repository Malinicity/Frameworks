//! A small engine, written as the descriptors a real one is read into.

use crate::support::Made;
use visual::catalog::{
    Availability, Catalog, Default, Domain, Entry, Form, GLOBAL, Offer, Owner, Parameter, Slot,
    Type, Unavailable,
};
use visual::graph::{Builtin, DataType, Float, Literal, Parts};
use visual::semantic::{Holding, NativeSort, Passing, Receiver, Requirement};

pub fn slot(ty: Type, passing: Passing) -> Slot {
    Slot { ty, passing }
}

pub fn plain(ty: DataType) -> Slot {
    slot(Type::Plain(ty), Passing::Natural)
}

pub fn object(name: &str) -> Slot {
    slot(Type::Object(name.into()), Passing::Natural)
}

pub fn pin(name: &str, slot: Slot) -> Parameter {
    Parameter {
        name: name.into(),
        slot,
        default: None,
    }
}

pub fn optional(name: &str, slot: Slot, text: &str, value: Option<Literal>) -> Parameter {
    let text = text.into();
    Parameter {
        default: Some(Default { text, value }),
        ..pin(name, slot)
    }
}

pub fn method(inputs: Vec<Parameter>, output: Option<Slot>) -> Form {
    Form::Method {
        receiver: Receiver::Instance,
        overridable: false,
        dynamic: false,
        reads: false,
        inputs,
        output,
    }
}

pub fn reading(inputs: Vec<Parameter>, output: Slot) -> Form {
    Form::Method {
        receiver: Receiver::Instance,
        overridable: false,
        dynamic: false,
        reads: true,
        inputs,
        output: Some(output),
    }
}

pub fn property(getter: &str, setter: &str, slot: Slot) -> Form {
    Form::Property {
        getter: getter.into(),
        setter: setter.into(),
        index: None,
        slot,
    }
}

pub fn entry(name: &str, form: Form) -> Entry {
    Entry {
        name: name.into(),
        revision: 1,
        form,
        availability: Availability::Available,
        help: "Does something.\nAnd says so.".into(),
    }
}

pub fn class(name: &str, lineage: &[&str], members: Vec<Entry>) -> Owner {
    let counted = name == "RefCounted" || lineage.contains(&"RefCounted");
    Owner {
        name: name.into(),
        sort: NativeSort::Class,
        holding: if counted {
            Holding::Counted
        } else {
            Holding::Identity
        },
        lineage: lineage.iter().map(|name| Box::from(*name)).collect(),
        required: Vec::new(),
        creatable: true,
        availability: Availability::Available,
        help: "A class.".into(),
        members,
    }
}

pub const VECTOR: DataType = DataType::Builtin(Builtin::Vector2);
pub const NAME: DataType = DataType::Builtin(Builtin::StringName);

fn asked(name: &str, constant: bool) -> Requirement {
    Requirement {
        name: name.into(),
        constant,
    }
}

/// `form` as a method a class may have one of its own of.
fn replaced(form: Form) -> Form {
    match form {
        Form::Method {
            receiver,
            dynamic,
            reads,
            inputs,
            output,
            ..
        } => Form::Method {
            receiver,
            overridable: true,
            dynamic,
            reads,
            inputs,
            output,
        },
        other => other,
    }
}

/// `move_and_slide` and what surrounds it, as the engine states them.
pub fn owners() -> Vec<Owner> {
    let body = [
        entry(
            "move_and_slide",
            method(Vec::new(), Some(plain(DataType::Boolean))),
        ),
        entry(
            "velocity",
            property("get_velocity", "set_velocity", plain(VECTOR)),
        ),
    ];
    let mode = slot(
        Type::Enumeration("Node.ProcessMode".into()),
        Passing::Natural,
    );
    let node = [
        entry(
            "add_child",
            method(
                Vec::from([
                    pin("node", slot(Type::Object("Node".into()), Passing::Required)),
                    optional(
                        "force_readable_name",
                        plain(DataType::Boolean),
                        "false",
                        Some(Literal::Boolean(false)),
                    ),
                    optional("internal", mode.clone(), "0", None),
                ]),
                None,
            ),
        ),
        entry("get_parent", reading(Vec::new(), object("Node"))),
        entry(
            "process_mode",
            property("get_process_mode", "set_process_mode", mode),
        ),
        entry(
            "ready",
            Form::Signal {
                parameters: Vec::new(),
            },
        ),
        Entry {
            availability: Availability::Unavailable(Unavailable::Absent),
            ..entry(
                "get_node",
                reading(Vec::from([pin("path", plain(NAME))]), object("Node")),
            )
        },
    ];
    let width = plain(DataType::Integer);
    let shade = method(Vec::from([pin("amount", plain(DataType::Float))]), None);
    let texture = [
        entry("_get_height", replaced(reading(Vec::new(), width.clone()))),
        entry("_get_width", replaced(reading(Vec::new(), width.clone()))),
        entry("_redraw", replaced(method(Vec::new(), None))),
        entry("_shade", replaced(shade)),
        entry("get_width", reading(Vec::new(), width)),
    ];
    let set_meta = method(
        Vec::from([
            pin("name", plain(NAME)),
            pin("value", slot(Type::Any, Passing::Variant)),
        ]),
        None,
    );
    Vec::from([
        class("Object", &[], Vec::from([entry("set_meta", set_meta)])),
        class("Node", &["Object"], node.into()),
        class("CanvasItem", &["Node", "Object"], Vec::new()),
        class("Node2D", &["CanvasItem", "Node", "Object"], Vec::new()),
        class(
            "CharacterBody2D",
            &["Node2D", "CanvasItem", "Node", "Object"],
            body.into(),
        ),
        class("RefCounted", &["Object"], Vec::new()),
        Owner {
            required: Vec::from([
                asked("_get_height", true),
                asked("_get_width", true),
                asked("_redraw", false),
            ]),
            ..class("Texture2D", &["RefCounted", "Object"], texture.into())
        },
        Owner {
            sort: NativeSort::Singleton,
            required: Vec::new(),
            creatable: false,
            ..class(
                "Input",
                &["Object"],
                Vec::from([entry(
                    "is_action_pressed",
                    reading(
                        Vec::from([pin("action", plain(NAME))]),
                        plain(DataType::Boolean),
                    ),
                )]),
            )
        },
        Owner {
            sort: NativeSort::Builtin,
            ..class(
                "Vector2",
                &[],
                Vec::from([
                    entry("length", reading(Vec::new(), plain(DataType::Float))),
                    entry("ONE", Form::Constant(vector(1.0, 1.0))),
                ]),
            )
        },
        Owner {
            sort: NativeSort::Utility,
            required: Vec::new(),
            creatable: false,
            ..class(
                GLOBAL,
                &[],
                Vec::from([entry(
                    "lerpf",
                    reading(
                        Vec::from([
                            pin("from", plain(DataType::Float)),
                            pin("to", plain(DataType::Float)),
                            pin("weight", plain(DataType::Float)),
                        ]),
                        plain(DataType::Float),
                    ),
                )]),
            )
        },
    ])
}

pub fn vector(x: f64, y: f64) -> Literal {
    let parts = [x, y].into_iter().filter_map(Float::new).collect();
    Literal::Builtin(Builtin::Vector2, Parts::Reals(parts))
}

pub fn domains() -> Vec<Domain> {
    Vec::from([Domain {
        name: "Node.ProcessMode".into(),
        cases: Vec::from([
            ("PROCESS_MODE_INHERIT".into(), 0),
            ("PROCESS_MODE_DISABLED".into(), 4),
            ("PROCESS_MODE_LOWEST".into(), -9_007_199_254_740_993),
        ]),
    }])
}

pub fn catalog() -> Option<Catalog> {
    Catalog::new("Engine 4.8", owners(), domains())
}

/// What can be used of the member `name` that `owner` has or inherits.
pub fn offered(catalog: &Catalog, owner: &str, name: &str) -> Made<Offer> {
    let found = catalog.member(owner, name, |_| true);
    let (owner, entry) = found.ok_or("no such member")?;
    Ok(catalog.offer(owner, entry).ok_or("it cannot be used")?)
}
