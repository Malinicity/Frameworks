//! Methods of the value types of the engine, which are called as the binding
//! types them: a call by name would put every value in one of any type.

use super::support::{Fixture, Made, Outcome, port};
use compiler::{Input, compile};
use visual::authoring::{Usage, Use};
use visual::catalog::{Availability, Catalog, Default, Entry, Form, Owner, Parameter, Slot, Type};
use visual::graph::{Builtin, DataType, Literal, Pin, Position};
use visual::semantic::{Holding, NativeSort, Passing, Receiver};

fn slot(of: DataType) -> Slot {
    Slot {
        ty: Type::Plain(of),
        passing: Passing::Natural,
    }
}

/// The source of a function that calls `name` once on a value of `of`, taking
/// `takes` and giving a value of `of`. Those past the first have a default.
fn calls(of: Builtin, name: &str, takes: &[(&str, DataType)]) -> Made<String> {
    let inputs = takes.iter().enumerate().map(|(at, (name, ty))| Parameter {
        name: (*name).into(),
        slot: slot(*ty),
        default: (at > 0).then(|| Default {
            text: "".into(),
            value: Some(Literal::default_of(*ty)),
        }),
    });
    let method = Entry {
        name: name.into(),
        revision: 1,
        form: Form::Method {
            receiver: Receiver::Instance,
            overridable: false,
            dynamic: false,
            reads: false,
            inputs: inputs.collect(),
            output: Some(slot(DataType::Builtin(of))),
        },
        availability: Availability::Available,
        help: "".into(),
    };
    let owner = Owner {
        name: of.label().into(),
        sort: NativeSort::Builtin,
        holding: Holding::Identity,
        lineage: Vec::new(),
        required: Vec::new(),
        creatable: false,
        availability: Availability::Available,
        help: "".into(),
        members: Vec::from([method]),
    };
    let catalog = Catalog::new("4.8", Vec::from([owner]), Vec::new());
    let catalog = catalog.ok_or("not well formed")?;
    let found = catalog.member(of.label(), name, |_| true);
    let (owner, entry) = found.ok_or("no member")?;
    let offer = catalog.offer(owner, entry).ok_or("it cannot be used")?;
    let mut fixture = Fixture::new(85)?;
    let value = Literal::default_of(DataType::Builtin(of));
    let work = fixture.function(
        "work",
        Vec::from([port("target", value.clone())]),
        Vec::from([port("out", value)]),
    )?;
    fixture.commit(&visual::authoring::Refactor::Use(Box::new(Use {
        offer,
        usage: Usage::Call,
        graph: work.graph,
        position: Position::new(0, 0),
        wire: None,
    })))?;
    let session = fixture.authoring.session(work.graph).ok_or("no body")?;
    let mut nodes = session.graph().nodes().map(|node| node.id());
    let call = nodes.find(|id| *id != work.entry);
    drop(nodes);
    let call = call.ok_or("no call")?;
    let mut work = work;
    let ret = fixture.returns(&mut work)?;
    let session = fixture.authoring.session(work.graph).ok_or("no body")?;
    let node = session.graph().node(call).ok_or("no node")?;
    let mut pins = node.outputs().iter().map(|spec| spec.pin);
    let given = pins
        .find(|pin| matches!(pin, Pin::Port(_)))
        .ok_or("no result")?;
    let target = fixture.port_of(work.id, true, 0)?;
    let out = fixture.port_of(work.id, false, 0)?;
    fixture.connect_in(work.graph, (work.entry, Pin::Next), (call, Pin::Enter))?;
    fixture.connect_in(work.graph, (call, Pin::Next), (ret, Pin::Enter))?;
    fixture.connect_in(work.graph, (work.entry, target), (call, Pin::Target))?;
    fixture.connect_in(work.graph, (call, given), (ret, out))?;
    let generated = compile(&Input::capture(&fixture.authoring, |_| None)?)?;
    let mut files = generated.files.iter();
    let functions = files.find(|file| file.path == "src/functions.rs");
    Ok(functions.ok_or("no functions")?.text.clone())
}

#[test]
fn a_method_of_a_value_type_is_called_as_the_binding_types_it() -> Outcome {
    let offset = [("offset", DataType::Builtin(Builtin::Vector2))];
    let text = calls(Builtin::Transform2D, "translated", &offset)?;
    let call = "godot::builtin::inner::InnerTransform2D::from_outer(&";
    assert!(text.contains(call), "{text}");
    assert!(text.contains(").translated("), "{text}");
    assert!(!text.contains("to_variant"), "{text}");
    Ok(())
}

/// The binding has this one on the type itself, with a builder for what the
/// engine has a value for.
#[test]
fn a_method_the_binding_has_on_the_type_takes_its_builder() -> Outcome {
    let takes = [
        ("target", DataType::Builtin(Builtin::Vector3)),
        ("up", DataType::Builtin(Builtin::Vector3)),
        ("use_model_front", DataType::Boolean),
    ];
    let text = calls(Builtin::Transform3D, "looking_at", &takes)?;
    assert!(text.contains(".looking_at_ex("), "{text}");
    assert!(text.contains(").up("), "{text}");
    assert!(text.contains(").done()"), "{text}");
    assert!(!text.contains("InnerTransform3D"), "{text}");
    Ok(())
}
