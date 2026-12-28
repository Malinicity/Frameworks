use super::notes;
use crate::storage::tests::Scratch;
use crate::studio::build::compile::part;
use crate::studio::build::place::placed;
use crate::studio::build::project::Folder;
use crate::studio::reference::tests::{class, entry, method, plain};
use crate::studio::{Message, Studio};
use std::error::Error;
use std::fs;
use std::sync::atomic::AtomicBool;
use visual::authoring::{Asset, Placing, Refactor, Usage, Use, Whose};
use visual::catalog::Catalog;
use visual::graph::{Builtin, DataType, Edit, Endpoint, Kind, Literal, Parts, Pin, Position};
use visual::semantic::{
    Held, PartId, Row, Table, TextureFile, ThemeFile, WidgetClass, WidgetEdit, WidgetProperty,
};

#[test]
fn a_missing_texture_or_theme_of_a_widget_is_warned_of() -> Result<(), Box<dyn Error>> {
    let scratch = Scratch::new()?;
    fs::write(scratch.file("project.godot"), "config_version=5\n")?;
    fs::write(scratch.file("there.svg"), "<svg/>")?;
    let folder = Folder::of(scratch.path()).ok_or("not a project")?;
    let mut studio = Studio::new().map_err(|error| error.message())?;
    studio.workspace.create().map_err(|error| error.message())?;
    let id = studio.refactor(&Refactor::CreateWidget, "");
    let id = id.ok_or("no widget")?;
    for path in ["res://there.svg", "res://gone.png"] {
        let add = WidgetEdit::Add {
            parent: PartId(1),
            at: None,
            class: WidgetClass::TextureRect,
        };
        studio.refactor(&Refactor::EditWidget { id, edit: add }, "");
        let symbols = studio.authoring().ok_or("no document")?.symbols();
        let widget = symbols.content(id).and_then(|held| held.widget());
        let node = widget.and_then(|held| held.nodes.last()).ok_or("none")?;
        let texture = TextureFile {
            uid: "".into(),
            path: path.into(),
        };
        let set = WidgetEdit::Set {
            node: node.id,
            property: WidgetProperty::Texture(Some(texture)),
        };
        studio.refactor(&Refactor::EditWidget { id, edit: set }, "");
    }
    // The second control takes a theme that is not there either.
    let symbols = studio.authoring().ok_or("no document")?.symbols();
    let widget = symbols.content(id).and_then(|held| held.widget());
    let node = widget.and_then(|held| held.nodes.last()).ok_or("none")?;
    let theme = ThemeFile {
        uid: "".into(),
        path: "res://gone.theme".into(),
    };
    let set = WidgetEdit::Set {
        node: node.id,
        property: WidgetProperty::Theme(Some(theme)),
    };
    studio.refactor(&Refactor::EditWidget { id, edit: set }, "");
    let held = studio.authoring().into_iter();
    let mut lines = notes(&folder, held, &AtomicBool::new(false));
    let data = studio.authoring().ok_or("no document")?.snapshot();
    let data = data.map_err(|_| "it did not save")?;
    let document = part(None, String::from("menu.fwdoc"), &data);
    placed(&[document.map_err(|_| "not restored")?], &mut lines);
    let said: Vec<_> = lines.iter().map(|line| line.text.as_str()).collect();
    let missing = ["gone.png", "gone.theme"].map(|name| {
        [
            "Control TextureRect2: The project has no res://",
            name,
            " · menu.fwdoc · Widget",
        ]
        .concat()
    });
    assert_eq!(said, missing);
    Ok(())
}

#[test]
fn an_unknown_action_and_a_reference_to_two_files_are_warned_of() -> Result<(), Box<dyn Error>> {
    let scratch = Scratch::new()?;
    let project = "config_version=5\n\n[input]\n\njump={\n\"events\": []\n}\n";
    fs::write(scratch.file("project.godot"), project)?;
    let scene = "[gd_scene format=3 uid=\"uid://a1\"]\n\n[node name=\"A\" type=\"Node\"]\n";
    fs::write(scratch.file("a.tscn"), scene)?;
    let folder = Folder::of(scratch.path()).ok_or("not a project")?;

    let name = DataType::Builtin(Builtin::StringName);
    let asks = method(
        Vec::from([("action", plain(name))]),
        Some(plain(DataType::Boolean)),
        false,
    );
    let asks = Vec::from([entry("is_action_pressed", asks)]);
    let owners = Vec::from([class("Node", &[], Vec::new()), class("Input", &[], asks)]);
    let catalog = Catalog::new("engine", owners, Vec::new()).ok_or("not well formed")?;
    let owner = catalog.owner("Input").ok_or("no Input")?;
    let asks = owner.named("is_action_pressed").next().ok_or("no entry")?;
    let offer = catalog.offer(owner, asks).ok_or("no offer")?;

    let mut studio = Studio::new().map_err(|error| error.message())?;
    studio.workspace.create().map_err(|error| error.message())?;
    let graph = studio.workspace.active.graph();
    let position = Position::new(0, 0);
    let wanted = Refactor::Use(Box::new(Use {
        offer,
        usage: Usage::Call,
        graph,
        position,
        wire: None,
    }));
    studio.refactor(&wanted, "").ok_or("not placed")?;
    let held = studio.session().graph().nodes().last().ok_or("no node")?;
    let mut pins = held.inputs().iter().map(|pin| pin.pin);
    let port = pins.rfind(|pin| matches!(pin, Pin::Port(_)));
    let to = Endpoint {
        node: held.id(),
        pin: port.ok_or("no port")?,
    };
    let edit = |studio: &mut Studio, edit: Edit| {
        let revision = studio.session().revision();
        studio.commit(revision, edit);
    };
    drop(studio.update(Message::Add(Kind::Literal(name))));
    let constant = studio
        .session()
        .graph()
        .nodes()
        .last()
        .ok_or("no node")?
        .id();
    let from = Endpoint {
        node: constant,
        pin: Pin::Value,
    };
    edit(&mut studio, Edit::Connect(from, to));
    let told = |studio: &Studio| {
        let held = studio.authoring().into_iter();
        let lines = notes(&folder, held, &AtomicBool::new(false));
        lines.into_iter().map(|line| line.text).collect::<Vec<_>>()
    };
    for (word, wrong) in [("jump", false), ("ui_accept", false), ("jmp", true)] {
        let value = Literal::Builtin(Builtin::StringName, Parts::Text(word.into()));
        edit(&mut studio, Edit::Literal(constant, value));
        assert!(
            studio
                .authoring()
                .is_some_and(|held| held.names_action(graph, constant))
        );
        assert_eq!(told(&studio).len(), usize::from(wrong), "{word}");
    }

    let node = catalog.offer_class("Node").ok_or("no Node")?;
    for (uid, path, wrong) in [
        ("uid://a1", "res://a.tscn", None),
        ("uid://a1", "res://b.tscn", Some("names two files")),
        ("uid://zz", "res://a.tscn", None),
        ("uid://zz", "res://b.tscn", Some("has no res://b.tscn")),
        ("uid://zz", "", Some("has no uid://zz")),
    ] {
        let before = told(&studio).len();
        let wanted = Refactor::Place(Box::new(Placing {
            asset: Asset::Stored {
                uid: uid.into(),
                path: path.into(),
            },
            class: Whose::Engine(Box::new(node.clone())),
            graph,
            position,
        }));
        assert!(studio.refactor(&wanted, "").is_none());
        let now = told(&studio);
        assert_eq!(
            now.len(),
            before + usize::from(wrong.is_some()),
            "{uid} {path}"
        );
        if let Some(wrong) = wrong {
            assert!(now.iter().any(|line| line.contains(wrong)), "{now:?}");
        }
    }

    // The rows of a table name files too, and say which row does.
    let before = told(&studio).len();
    let symbols = studio.authoring().ok_or("no document")?.symbols();
    let of = symbols.native_named("Node").ok_or("no class")?.id;
    let ghost = Literal::Stored {
        of,
        uid: "uid://zz".into(),
        path: Box::default(),
    };
    let make = Refactor::CreateStructure;
    let item = studio.refactor(&make, "").ok_or("no structure")?;
    let field = visual::authoring::PortDraft {
        id: None,
        name: "scene".into(),
        default: Literal::default_of(DataType::Stored(of)),
    };
    let fields = Vec::from([field]);
    let set = Refactor::SetFields { id: item, fields };
    studio.refactor(&set, "").ok_or("no field")?;
    let table = studio.refactor(&Refactor::CreateTable(item), "");
    let id = table.ok_or("no table")?;
    let symbols = studio.authoring().ok_or("no document")?.symbols();
    let fields = &symbols.structure(item).ok_or("no structure")?.fields;
    let field = fields.first().ok_or("no field")?.id;
    let row = Row {
        name: "ghost".into(),
        value: Literal::Record {
            of: item,
            fields: Box::new([(field, ghost)]),
        },
    };
    let rows = Vec::from([row]);
    let what = Box::new(Held::Table(Table {
        of: item,
        rows,
        source: Default::default(),
    }));
    studio.refactor(&Refactor::SetContent { id, what }, "");
    let now = told(&studio);
    assert_eq!(now.len(), before + 1, "{now:?}");
    assert!(
        now.iter()
            .any(|line| line.starts_with("Row ghost of Table: ")),
        "{now:?}"
    );
    Ok(())
}
