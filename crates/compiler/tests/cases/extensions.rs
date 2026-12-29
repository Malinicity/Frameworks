//! What a document takes of the classes of the project's extensions, held to
//! what was last read of them.

use super::support::{Fixture, Made, Outcome, port};
use compiler::{Input, Origin, compile};
use visual::authoring::{Refactor, Usage, Use};
use visual::catalog::{Availability, Catalog, Entry, Form, Owner, Parameter, Slot, Type};
use visual::graph::{DataType, Kind, Literal, Pin, Position, Service};
use visual::semantic::{Holding, NativeSort, Passing, Receiver};

fn class(name: &str, sort: NativeSort, lineage: &[&str]) -> Owner {
    Owner {
        name: name.into(),
        sort,
        holding: Holding::Identity,
        lineage: lineage.iter().map(|held| Box::from(*held)).collect(),
        required: Vec::new(),
        creatable: true,
        availability: Availability::Available,
        help: "".into(),
        members: Vec::new(),
    }
}

/// The engine's `Node`, and an extension's `Enemy` above which are `lineage`.
fn read(lineage: Option<&[&str]>) -> Option<Catalog> {
    let node = class("Node", NativeSort::Class, &[]);
    let enemy = lineage.map(|lineage| {
        let sort = NativeSort::Script {
            uid: "".into(),
            path: "".into(),
            engine: "Node".into(),
        };
        class("Enemy", sort, lineage)
    });
    let owners = std::iter::once(node).chain(enemy).collect();
    Catalog::new("4.8", owners, Vec::new())
}

#[test]
fn an_extension_class_only_taken_as_a_type_is_held_to_the_last_read() -> Outcome {
    let catalog = read(Some(&["Node"])).ok_or("not well formed")?;
    let mut fixture = Fixture::new(79)?;
    let offer = catalog.offer_class("Enemy").ok_or("it cannot be used")?;
    let taken = fixture.declare(&Refactor::Take(Box::new(offer)))?;
    let work = fixture.function("work", Vec::new(), Vec::new())?;
    fixture.variable(work.id, "held", DataType::Object(taken))?;
    let at = Some(Origin::declaration(fixture.authoring.id(), taken));
    let told = |catalog: &Catalog, extensions| -> Result<_, compiler::Refusals> {
        let input = Input::capture(&fixture.authoring, |_| None)?;
        let refused = input.agreeing(catalog, extensions).err();
        Ok(refused.and_then(|told| {
            let first = told.all().first()?;
            Some((first.reason.id(), first.origin.clone()))
        }))
    };
    assert_eq!(told(&catalog, true)?, None);
    let moved = read(Some(&["Node3D", "Node"])).ok_or("not well formed")?;
    assert_eq!(told(&moved, true)?, Some(("FC0030", at.clone())));
    let gone = read(None).ok_or("not well formed")?;
    assert_eq!(told(&gone, true)?, Some(("FC0031", at)));
    // A catalog of the engine alone says nothing of the project.
    assert_eq!(told(&gone, false)?, None);
    Ok(())
}

/// A member of the extension class `Enemy`, taking one integer.
fn member(name: &str, receiver: Receiver, dynamic: bool) -> Entry {
    let amount = Parameter {
        name: "amount".into(),
        slot: Slot {
            ty: Type::Plain(DataType::Integer),
            passing: Passing::Natural,
        },
        default: None,
    };
    Entry {
        name: name.into(),
        revision: 1,
        form: Form::Method {
            receiver,
            overridable: false,
            dynamic,
            reads: false,
            inputs: Vec::from([amount]),
            output: None,
        },
        availability: Availability::Available,
        help: "".into(),
    }
}

/// The source of a function that calls `member` of `Enemy` once.
fn calls(member: Entry) -> Made<String> {
    let instance = matches!(
        member.form,
        Form::Method {
            receiver: Receiver::Instance,
            ..
        }
    );
    let node = class("Node", NativeSort::Class, &[]);
    let sort = NativeSort::Script {
        uid: "".into(),
        path: "".into(),
        engine: "Node".into(),
    };
    let mut enemy = class("Enemy", sort, &["Node"]);
    let name = member.name.clone();
    enemy.members.push(member);
    let catalog = Catalog::new("4.8", Vec::from([node, enemy]), Vec::new());
    let catalog = catalog.ok_or("not well formed")?;
    let found = catalog.member("Enemy", &name, |_| true);
    let (owner, entry) = found.ok_or("no member")?;
    let offer = catalog.offer(owner, entry).ok_or("it cannot be used")?;
    let mut fixture = Fixture::new(81)?;
    let work = fixture.function("work", Vec::new(), Vec::new())?;
    fixture.commit(&Refactor::Use(Box::new(Use {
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
    fixture.connect_in(work.graph, (work.entry, Pin::Next), (call, Pin::Enter))?;
    if instance {
        let natives = &fixture.authoring.symbols().natives;
        let held = natives.first().ok_or("no class")?.id;
        let ty = Literal::default_of(DataType::Object(held));
        fixture.commit(&Refactor::SetSignature {
            id: work.id,
            inputs: Vec::from([port("target", ty)]),
            outputs: Vec::new(),
        })?;
        let target = fixture.port_of(work.id, true, 0)?;
        fixture.connect_in(work.graph, (work.entry, target), (call, Pin::Target))?;
    }
    let generated = compile(&Input::capture(&fixture.authoring, |_| None)?)?;
    let mut files = generated.files.iter();
    let functions = files.find(|file| file.path == "src/functions.rs");
    Ok(functions.ok_or("no functions")?.text.clone())
}

#[test]
fn a_static_function_of_an_extension_class_is_called_on_its_class() -> Outcome {
    for dynamic in [false, true] {
        let text = calls(member("shared", Receiver::Static, dynamic))?;
        let call = "support::invoke_static(\"Enemy\", \"shared\", &[";
        assert!(text.contains(call), "{text}");
    }
    Ok(())
}

/// Only the values it declares are sent, as for those of the engine.
#[test]
fn a_function_of_any_number_of_arguments_of_an_extension_class_is_called() -> Outcome {
    let text = calls(member("gather", Receiver::Instance, true))?;
    assert!(text.contains("support::invoke("), "{text}");
    assert!(text.contains("\"gather\", &["), "{text}");
    Ok(())
}

/// The binding has no type for a class of an extension, so the engine is asked
/// for one by name, and nothing of the sort runs while the editor constructs.
#[test]
fn an_object_of_an_extension_class_is_asked_of_the_engine_by_its_name() -> Outcome {
    let catalog = read(Some(&["Node"])).ok_or("not well formed")?;
    for name in ["work", "Construction"] {
        let mut fixture = Fixture::new(83)?;
        let offer = catalog.offer_class("Enemy").ok_or("it cannot be used")?;
        let enemy = fixture.declare(&Refactor::Take(Box::new(offer)))?;
        let offer = catalog.offer_class("Node").ok_or("no class")?;
        let node = fixture.declare(&Refactor::Take(Box::new(offer)))?;
        let class = fixture.class("Maker")?;
        fixture.commit(&Refactor::Reparent {
            class,
            base: Some(node),
        })?;
        let work = fixture.method(class, name, Vec::new(), Vec::new())?;
        let made = Kind::Service(Service::Create, Some(enemy));
        let made = fixture.place_in(work.graph, made)?;
        fixture.connect_in(work.graph, (work.entry, Pin::Next), (made, Pin::Enter))?;
        let compiled = compile(&Input::capture(&fixture.authoring, |_| None)?);
        if name == "Construction" {
            let told = compiled.err().ok_or("the construction was admitted")?;
            let first = told.all().first().ok_or("no refusal")?;
            assert_eq!(first.reason.id(), "FC0025", "{told}");
            continue;
        }
        let files = compiled?.files;
        let asked = "support::made::<godot::classes::Node>(\"Enemy\", ";
        assert!(files.iter().any(|file| file.text.contains(asked)));
    }
    Ok(())
}
