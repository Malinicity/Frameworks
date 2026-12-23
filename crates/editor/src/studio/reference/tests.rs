use super::{Msg, Shared};
use crate::studio::declare::{Act, NewSymbol};
use crate::studio::{Message, Studio, WireAct, wires::Place};
use iced::Point;
use std::error::Error;
use visual::catalog::{Availability, Catalog, Entry, Form, Owner, Parameter, Slot, Type};
use visual::graph::{DataType, Endpoint, Kind, Pin, Position};
use visual::semantic::{Holding, NativeSort, Passing, Receiver};

type Outcome = Result<(), Box<dyn Error>>;

pub(in crate::studio) const fn plain(ty: DataType) -> Slot {
    Slot {
        ty: Type::Plain(ty),
        passing: Passing::Natural,
    }
}

fn node() -> Slot {
    Slot {
        ty: Type::Object("Node".into()),
        passing: Passing::Natural,
    }
}

pub(in crate::studio) fn method(
    inputs: Vec<(&str, Slot)>,
    output: Option<Slot>,
    overridable: bool,
) -> Form {
    let inputs = inputs.into_iter().map(|(name, slot)| Parameter {
        name: name.into(),
        slot,
        default: None,
    });
    Form::Method {
        receiver: Receiver::Instance,
        overridable,
        dynamic: false,
        reads: false,
        inputs: inputs.collect(),
        output,
    }
}

pub(in crate::studio) fn entry(name: &str, form: Form) -> Entry {
    Entry {
        name: name.into(),
        revision: 1,
        form,
        availability: Availability::Available,
        help: "What it does.".into(),
    }
}

pub(in crate::studio) fn class(name: &str, lineage: &[&str], members: Vec<Entry>) -> Owner {
    Owner {
        name: name.into(),
        sort: NativeSort::Class,
        holding: Holding::Identity,
        lineage: lineage.iter().map(|name| Box::from(*name)).collect(),
        required: Vec::new(),
        creatable: true,
        availability: Availability::Available,
        help: Box::default(),
        members,
    }
}

pub(in crate::studio) fn shared() -> Result<Shared, Box<dyn Error>> {
    Ok(Shared::new(engine()?, true, super::Reading::Alone))
}

fn engine() -> Result<Catalog, Box<dyn Error>> {
    let delta = Vec::from([("delta", plain(DataType::Float))]);
    let moves = method(Vec::new(), Some(plain(DataType::Boolean)), false);
    let lost = Entry {
        availability: Availability::Unavailable(visual::catalog::Unavailable::Address),
        ..entry("move_raw", method(Vec::new(), None, false))
    };
    let owners = Vec::from([
        class(
            "Node",
            &[],
            Vec::from([
                entry("_process", method(delta, None, true)),
                entry(
                    "add_child",
                    method(Vec::from([("node", node())]), None, false),
                ),
                entry("get_parent", method(Vec::new(), Some(node()), false)),
            ]),
        ),
        class(
            "Body",
            &["Node"],
            Vec::from([entry("move_along", moves), lost]),
        ),
    ]);
    Ok(Catalog::new("engine", owners, Vec::new()).ok_or("not well formed")?)
}

/// An empty document in front of an editor that knows the engine.
fn editor() -> Result<Studio, Box<dyn Error>> {
    let mut studio = Studio::new().map_err(|error| error.message())?;
    studio.workspace.create().map_err(|error| error.message())?;
    studio.select(None);
    studio.reference.held = Some(shared()?);
    Ok(studio)
}

fn search(studio: &mut Studio, text: &str) -> Vec<String> {
    drop(studio.update(Message::Search(String::from(text))));
    let picks = studio.reference.picks.iter();
    picks.map(|pick| pick.label.clone()).collect()
}

fn pick(studio: &mut Studio, label: &str) -> Outcome {
    let at = studio
        .reference
        .picks
        .iter()
        .position(|pick| pick.label == label);
    let at = at.ok_or("it is not offered")?;
    drop(studio.update(Message::Reference(Msg::Pick(at))));
    Ok(())
}

fn kinds(studio: &Studio) -> Vec<Kind> {
    let nodes = studio.session().graph().nodes();
    nodes.map(|node| node.kind()).collect()
}

#[test]
fn a_member_found_by_its_name_is_placed_and_selected() -> Outcome {
    let mut studio = editor()?;
    assert!(studio.reference.picks.is_empty(), "nothing was typed");
    let found = search(&mut studio, "move");
    assert_eq!(found, ["Call move_along", "move_raw"]);
    pick(&mut studio, "Call move_along")?;
    let symbols = studio.authoring().ok_or("no document")?.symbols();
    let native = symbols.native_named("Body").ok_or("not kept")?;
    let member = native.members.first().ok_or("no member")?.id;
    assert_eq!(kinds(&studio), [Kind::Call(member)]);
    assert!(studio.selected().is_some());

    let before = kinds(&studio);
    pick(&mut studio, "move_raw")?;
    assert_eq!(kinds(&studio), before);
    assert_eq!(
        studio.status,
        "It works with raw memory, which graphs do not"
    );
    Ok(())
}

#[test]
fn a_class_extends_one_of_the_engine_and_has_a_function_of_its_own() -> Outcome {
    let mut studio = editor()?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::Class))));
    search(&mut studio, "body");
    pick(&mut studio, "Extend Body")?;
    let symbols = studio.authoring().ok_or("no document")?.symbols();
    let class = symbols.classes.first().ok_or("no class")?.id;
    assert_eq!(symbols.engine_lineage(class), ["Body", "Node"]);

    assert_eq!(search(&mut studio, "process"), ["Override _process"]);
    pick(&mut studio, "Override _process")?;
    let symbols = studio.authoring().ok_or("no document")?.symbols();
    let own = symbols
        .functions
        .iter()
        .find(|held| held.overrides.is_some());
    let own = own.ok_or("no function")?;
    assert_eq!(own.owner, Some(class));
    assert_eq!(studio.workspace.active.graph(), own.graph, "it is in front");
    Ok(())
}

#[test]
fn what_the_palette_shows_follows_the_class_that_is_looked_at() -> Outcome {
    let mut studio = editor()?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::Class))));
    search(&mut studio, "body");
    pick(&mut studio, "Extend Body")?;
    let symbols = studio.authoring().ok_or("no document")?.symbols();
    let class = symbols.classes.first().ok_or("no class")?.id;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::Signal(None)))));
    assert!(!search(&mut studio, "process").contains(&String::from("Override _process")));

    drop(studio.update(Message::Declare(Act::Select(class))));
    let labels: Vec<&str> = studio
        .reference
        .picks
        .iter()
        .map(|p| p.label.as_str())
        .collect();
    assert_eq!(labels, ["Override _process"], "nothing was typed again");
    Ok(())
}

#[test]
fn a_wire_of_an_object_offers_what_that_object_has() -> Outcome {
    let mut studio = editor()?;
    search(&mut studio, "parent");
    pick(&mut studio, "Call get_parent")?;
    let node = studio.selected().ok_or("no node")?;
    let placed = studio.session().graph().node(node).ok_or("no node")?;
    let result = placed.outputs().last().ok_or("no result")?.pin;
    let endpoint = Endpoint { node, pin: result };
    let released = WireAct::Released {
        tab: studio.workspace.active,
        revision: studio.session().revision(),
        endpoint,
        output: true,
        place: Place {
            position: Position::new(600, 0),
            screen: Point::ORIGIN,
        },
    };
    drop(studio.update(Message::Wire(released)));
    drop(studio.update(Message::Reference(Msg::Seek(String::from("add_child")))));
    let offer = studio.offer.as_ref().ok_or("nothing is offered")?;
    let labels: Vec<&str> = offer.choices.iter().map(|held| &*held.label).collect();
    assert_eq!(labels, ["Call add_child"]);
    drop(studio.update(Message::Wire(WireAct::Choose(0))));
    let graph = studio.session().graph();
    let links: Vec<Endpoint> = graph.edges().map(|link| link.from).collect();
    assert_eq!(links, [endpoint]);
    assert!(graph.edges().all(|link| link.to.pin == Pin::Target));
    Ok(())
}

/// An editor whose engine has a class with a method and a property alike.
fn mover() -> Result<Studio, Box<dyn Error>> {
    let mut studio = editor()?;
    let aim = Form::Property {
        slot: plain(DataType::Float),
        setter: "set_aim".into(),
        getter: "get_aim".into(),
        index: None,
    };
    let set = method(vec![("aim", plain(DataType::Float))], None, false);
    let members = vec![entry("set_aim", set), entry("aim", aim)];
    let owners = vec![class("Node", &[], members)];
    let engine = Catalog::new("engine", owners, Vec::new()).ok_or("not well formed")?;
    studio.reference.held = Some(Shared::new(engine, true, super::Reading::Alone));
    Ok(studio)
}

#[test]
fn the_verb_of_an_entry_finds_it_before_the_members_named_like_it() -> Outcome {
    let mut studio = mover()?;
    assert_eq!(search(&mut studio, "set aim"), ["Set aim", "Call set_aim"]);
    assert_eq!(
        search(&mut studio, "GET aim").first().map(|it| &**it),
        Some("Get aim")
    );
    // What is typed above the tree of the project is another search.
    drop(studio.update(Message::Seek(String::from("call"))));
    assert!(!studio.reference.picks.is_empty());
    Ok(())
}

#[test]
fn an_input_is_offered_only_what_gives_it_a_value() -> Outcome {
    let mut studio = mover()?;
    drop(studio.update(Message::Add(Kind::Multiply)));
    let node = studio.selected().ok_or("no node")?;
    let placed = studio.session().graph().node(node).ok_or("no node")?;
    let input = placed.inputs().first().ok_or("no input")?.pin;
    let released = WireAct::Released {
        tab: studio.workspace.active,
        revision: studio.session().revision(),
        endpoint: Endpoint { node, pin: input },
        output: false,
        place: Place {
            position: Position::new(0, 0),
            screen: Point::ORIGIN,
        },
    };
    drop(studio.update(Message::Wire(released)));
    assert!(studio.narrows());
    drop(studio.update(Message::Reference(Msg::Seek(String::from("aim")))));
    let offer = studio.offer.as_ref().ok_or("nothing is offered")?;
    let labels: Vec<&str> = offer.choices.iter().map(|held| &*held.label).collect();
    assert_eq!(labels, ["Get aim"]);
    Ok(())
}

#[test]
fn an_operator_is_found_by_what_is_typed_for_its_sign() {
    use crate::studio::view::panels::answers;
    for typed in ["vector2 *", "multiply", "× float", "times"] {
        assert!(answers("Vector2 × Float", "Math", typed), "{typed}");
    }
    assert!(!answers("Vector2 ÷ Float", "Math", "multiply"));
    assert!(answers("Multiply", "Math", "*"));
    assert!(answers("This Door", "Object", "self"));
    for (name, typed) in [("A ≤ B", "<="), ("A ≥ B", ">="), ("A ≠ B", "!=")] {
        assert!(answers(name, "Logic", typed), "{typed}");
    }
}

#[test]
fn the_answer_of_the_engine_is_kept_while_a_decision_is_pending() -> Outcome {
    let mut studio = Studio::new().map_err(|error| error.message())?;
    let (token, _) = studio.reference.begin();
    studio.files.dialog = Some(crate::studio::files::Dialog::Unsaved {
        key: 1,
        after: crate::studio::files::After::Stay,
    });
    let answer = Msg::Taken(token, Ok(Some(shared()?)));
    drop(studio.update(Message::Reference(answer)));
    assert!(studio.reference.held().is_some());
    assert!(studio.files.dialog.is_some());
    Ok(())
}

#[test]
fn only_the_answer_to_the_last_question_is_kept() -> Outcome {
    let mut studio = Studio::new().map_err(|error| error.message())?;
    studio.reference.asking = true;
    let (old, _) = studio.reference.begin();
    let (last, cancel) = studio.reference.begin();
    let answer = |token, held| Message::Reference(Msg::Taken(token, held));
    drop(studio.update(answer(old, Ok(Some(shared()?)))));
    assert!(studio.reference.held().is_none());
    assert!(studio.reference.busy());
    drop(studio.update(Message::Reference(Msg::Cancel)));
    assert!(cancel.load(std::sync::atomic::Ordering::Acquire));
    drop(studio.update(answer(last, Err(String::from("canceled")))));
    assert!(!studio.reference.busy());
    assert_eq!(studio.reference.failed, None);
    assert_eq!(studio.status, "The catalog sync was canceled");

    // A failure nobody asked for is told, until another project is chosen.
    studio.reference.asking = true;
    let (token, _) = studio.reference.begin();
    drop(studio.update(answer(token, Err(String::from("no engine")))));
    assert!(!studio.reference.busy());
    assert_eq!(studio.reference.failed.as_deref(), Some("no engine"));
    drop(studio.load_reference());
    assert_eq!(studio.reference.failed, None);
    Ok(())
}

#[test]
fn a_wire_of_an_object_of_a_script_offers_its_members_first() -> Outcome {
    let hit = method(Vec::new(), Some(node()), false);
    let script = Owner {
        sort: NativeSort::Script {
            uid: Box::default(),
            path: "res://foe.gd".into(),
            engine: "Node".into(),
        },
        creatable: false,
        ..class("Foe", &["Node"], Vec::from([entry("hit", hit)]))
    };
    let own = Catalog::new("scripts", Vec::from([script]), Vec::new());
    let own = own.ok_or("the script is not well formed")?;
    let mut studio = editor()?;
    let whole = engine()?.joined(&own);
    studio.reference.held = Some(Shared::new(whole, true, super::Reading::Kept));
    let found = search(&mut studio, "foe");
    let all = ["Use as a type: Foe", "Call hit"];
    assert_eq!(found, all, "a script is not extended");
    search(&mut studio, "hit");
    let help = studio.reference.picks.first().map(|pick| pick.help.clone());
    assert!(help.is_some_and(|help| help.contains("It is found by its name")));
    pick(&mut studio, "Call hit")?;
    let symbols = studio.authoring().ok_or("no document")?.symbols();
    let foe = symbols.native_named("Foe").ok_or("not kept")?.id;
    let seen = super::Seen {
        symbols,
        writing: None,
        inspected: None,
        wire: Some((DataType::Object(foe).value(), true)),
    };
    let held = studio.reference.held.as_ref().ok_or("no catalog")?;
    let offered = super::picks(&held.0, &seen, "");
    let first = offered.first().ok_or("nothing is offered")?;
    assert_eq!((&*first.label, &*first.owner), ("Call hit", "Foe"));
    assert!(offered.iter().any(|pick| pick.owner == "Node"));
    Ok(())
}

#[test]
fn a_favorite_of_the_palette_is_there_without_searching() -> Outcome {
    let mut studio = editor()?;
    assert!(search(&mut studio, "").is_empty());
    let found = search(&mut studio, "add_child");
    let label = found.first().cloned().ok_or("nothing found")?;
    let at = studio.reference.picks.first().ok_or("no pick")?;
    let favorite = at.favorite();
    drop(studio.update(Message::Reference(Msg::Favorite(favorite.clone()))));
    assert!(studio.prefs.favorites.contains(&favorite));
    assert_eq!(search(&mut studio, ""), [label]);
    drop(studio.update(Message::Reference(Msg::Favorite(favorite))));
    assert!(studio.prefs.favorites.is_empty());
    assert!(search(&mut studio, "").is_empty());
    Ok(())
}

#[test]
fn a_sync_whose_grant_is_gone_reads_nothing_of_the_project() -> Outcome {
    let scratch = crate::storage::tests::Scratch::new()?;
    std::fs::write(scratch.file("project.godot"), "config_version=5\n")?;
    let mut studio = Studio::new().map_err(|error| error.message())?;
    studio.choose_project(Some(scratch.path().to_path_buf()));
    studio.allow_project()?;
    let warrant = studio.admitted().ok_or("not allowed")?;
    let folder = studio.project_folder().ok_or("no folder")?;
    // Withdrawn while the engine was describing itself.
    std::fs::remove_file(studio.preferences.clone().ok_or("no preferences")?)?;
    let catalog = Catalog::new("engine", Vec::new(), Vec::new()).ok_or("not well formed")?;
    let asked = (Some(&warrant), &folder, super::scripts::Ours::default());
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let read = super::fetch::of_project((scratch.path(), None), asked, catalog, &cancel);
    assert_eq!(read.err().as_deref(), Some(crate::studio::trust::SAFE_MODE));
    Ok(())
}

#[test]
fn opening_reads_the_stored_catalog_and_starts_no_engine() -> Outcome {
    use crate::studio::welcome::document::tests::{ENGINE, keep};
    let scratch = crate::storage::tests::Scratch::new()?;
    let store = scratch.file("builds");
    // Asking for the engine in use would take the newest snapshot of any
    // version once no engine answers; a passive read takes only a 4.8.
    keep(&store, "0a", ENGINE, 100)?;
    keep(&store, "0b", "Godot Engine v4.9.stable.test", 0)?;
    let settings = "config_version=5\n\n[input]\n\njump={\n\"events\": []\n}\n";
    std::fs::write(scratch.file("project.godot"), settings)?;
    let folder = crate::studio::build::project::Folder::of(scratch.path()).ok_or("no folder")?;
    let idle = std::sync::atomic::AtomicBool::new(false);
    let held = super::fetch::passive(&store, Some(&folder), &idle).ok_or("nothing was read")?;
    assert_eq!(held.catalog().engine(), ENGINE);
    assert!(held.exact().is_none(), "no engine vouched for it");
    assert!(!held.holds_classes());
    assert_eq!(held.0.reading, super::Reading::Alone);
    assert!(held.0.actions.iter().any(|action| action == "jump"));
    Ok(())
}
