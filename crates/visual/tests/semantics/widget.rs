//! Widget trees: edits as history steps, references and persistence.

use super::support::{Fixture, Made, Outcome};
use visual::authoring::{Code, Refactor, Role};
use visual::document::{MergeError, Proposal, Reason, Subject, decode, encode};
use visual::graph::{Float, SymbolId};
use visual::semantic::{
    ContentError, Edges, FocusMode, Held, MouseFilter, PartId, SizeFlags, Sizing, TextAlign,
    TextValign, TextureFile, ThemeFile, ValueRange, Widget, WidgetClass, WidgetEdit, WidgetError,
    WidgetFault, WidgetProperty, WidgetSide, WidgetSignal,
};

fn widget(fixture: &Fixture, id: SymbolId) -> Made<Widget> {
    let held = fixture.authoring.symbols().content(id);
    let held = held.and_then(|held| held.widget());
    Ok(held.ok_or("no widget")?.clone())
}

fn edit(fixture: &mut Fixture, id: SymbolId, edit: WidgetEdit) -> Made<Option<PartId>> {
    let outcome = fixture.plan_commit(&Refactor::EditWidget { id, edit })?;
    Ok(outcome.part)
}

fn add(fixture: &mut Fixture, id: SymbolId, parent: PartId, class: WidgetClass) -> Made<PartId> {
    let what = WidgetEdit::Add {
        parent,
        at: None,
        class,
    };
    Ok(edit(fixture, id, what)?.ok_or("nothing was added")?)
}

fn set(fixture: &mut Fixture, id: SymbolId, node: PartId, property: WidgetProperty) -> Outcome {
    edit(fixture, id, WidgetEdit::Set { node, property })?;
    Ok(())
}

fn refused(fixture: &Fixture, id: SymbolId, edit: WidgetEdit) -> Option<&'static str> {
    let planned = fixture.authoring.plan(&Refactor::EditWidget { id, edit });
    planned.err().map(|error| error.message())
}

fn names(held: &Widget) -> Vec<(&str, usize)> {
    let nodes = held.nodes.iter();
    nodes
        .map(|node| (&*node.name, held.depth(node.id)))
        .collect()
}

fn written(fixture: &Fixture) -> Made<String> {
    let data = fixture.snapshot()?;
    let text = encode(&data).map_err(|error| error.problem.message())?;
    let back = decode(&text).map_err(|error| error.problem.message())?;
    assert_eq!(back, data);
    let again = encode(&back).map_err(|error| error.problem.message())?;
    assert_eq!(again, text, "a repeat serialization is byte for byte");
    Ok(text)
}

fn real(value: f64) -> Made<Float> {
    Ok(Float::new(value).ok_or("not finite")?)
}

/// A widget with a box of two buttons and a label beside it.
fn menu(fixture: &mut Fixture) -> Made<(SymbolId, [PartId; 5])> {
    let id = fixture.declare(&Refactor::CreateWidget)?;
    let root = widget(fixture, id)?.nodes.first().ok_or("no root")?.id;
    let list = add(fixture, id, root, WidgetClass::VBox)?;
    let play = add(fixture, id, list, WidgetClass::Button)?;
    let quit = add(fixture, id, list, WidgetClass::Button)?;
    let title = add(fixture, id, root, WidgetClass::Label)?;
    Ok((id, [root, list, play, quit, title]))
}

#[test]
fn a_widget_is_a_class_the_project_registers() -> Outcome {
    let mut fixture = Fixture::new()?;
    let (id, _) = menu(&mut fixture)?;
    fixture.declare(&Refactor::CreateClass)?;
    let symbols = fixture.authoring.symbols();
    let held = symbols.content(id).ok_or("no widget")?;
    let class = symbols.classes.first().ok_or("no class")?;
    let registered: Vec<&str> = symbols.registered().collect();
    // What a sync of the catalog must not take for classes of the engine.
    for name in [&*held.name, &*class.name, symbols.settings.library()] {
        assert!(registered.contains(&name), "{name} in {registered:?}");
    }
    Ok(())
}

#[test]
fn every_edit_of_a_widget_is_one_step_of_history() -> Outcome {
    let mut fixture = Fixture::new()?;
    let (id, [_, list, play, ..]) = menu(&mut fixture)?;
    assert_eq!(
        names(&widget(&fixture, id)?),
        [
            ("Root", 1),
            ("VBoxContainer", 2),
            ("Button", 3),
            ("Button2", 3),
            ("Label", 2),
        ]
    );
    let before = widget(&fixture, id)?;
    set(&mut fixture, id, play, WidgetProperty::Text("Play".into()))?;
    let after = widget(&fixture, id)?;
    assert_eq!(after.node(play).map(|node| &*node.text), Some("Play"));
    fixture.undo()?;
    assert_eq!(widget(&fixture, id)?, before);
    fixture.redo()?;
    assert_eq!(widget(&fixture, id)?, after);

    edit(&mut fixture, id, WidgetEdit::Remove { node: list })?;
    assert_eq!(names(&widget(&fixture, id)?), [("Root", 1), ("Label", 2)]);
    fixture.undo()?;
    assert_eq!(widget(&fixture, id)?, after);

    let same = WidgetEdit::Set {
        node: play,
        property: WidgetProperty::Text("Play".into()),
    };
    assert!(refused(&fixture, id, same).is_some(), "nothing to change");
    Ok(())
}

#[test]
fn the_tree_keeps_identities_while_it_is_rearranged() -> Outcome {
    let mut fixture = Fixture::new()?;
    let (id, [root, list, play, quit, title]) = menu(&mut fixture)?;

    edit(&mut fixture, id, WidgetEdit::Reorder { node: quit, to: 0 })?;
    let held = widget(&fixture, id)?;
    let order: Vec<PartId> = held.children(list).map(|node| node.id).collect();
    assert_eq!(order, [quit, play]);

    let moved = WidgetEdit::Reparent {
        node: play,
        parent: root,
        at: Some(0),
    };
    edit(&mut fixture, id, moved)?;
    let held = widget(&fixture, id)?;
    let order: Vec<PartId> = held.children(root).map(|node| node.id).collect();
    assert_eq!(order, [play, list, title]);

    let rename = WidgetEdit::Rename {
        node: list,
        name: "Choices".into(),
    };
    edit(&mut fixture, id, rename)?;
    assert_eq!(
        widget(&fixture, id)?.node(list).map(|node| &*node.name),
        Some("Choices")
    );

    for (node, parent) in [(list, list), (list, quit)] {
        let cycle = WidgetEdit::Reparent {
            node,
            parent,
            at: None,
        };
        let why = refused(&fixture, id, cycle);
        assert_eq!(why, Some(WidgetError::Cycle.message()));
    }
    let taken = WidgetEdit::Rename {
        node: title,
        name: "Choices".into(),
    };
    let why = refused(&fixture, id, taken);
    assert_eq!(why, Some(WidgetError::RepeatedName.message()));
    for what in [
        WidgetEdit::Remove { node: root },
        WidgetEdit::Duplicate { node: root },
        WidgetEdit::Reparent {
            node: root,
            parent: list,
            at: None,
        },
    ] {
        assert_eq!(
            refused(&fixture, id, what),
            Some(WidgetError::Root.message())
        );
    }
    Ok(())
}

#[test]
fn a_duplicate_owns_new_identities_and_points_inside_itself() -> Outcome {
    let mut fixture = Fixture::new()?;
    let (id, [_, list, play, quit, title]) = menu(&mut fixture)?;
    let down = WidgetProperty::Focus(WidgetSide::Bottom, Some(quit));
    set(&mut fixture, id, play, down)?;
    let out = WidgetProperty::Focus(WidgetSide::Top, Some(title));
    set(&mut fixture, id, play, out)?;

    let copy = edit(&mut fixture, id, WidgetEdit::Duplicate { node: list })?;
    let copy = copy.ok_or("no copy")?;
    let held = widget(&fixture, id)?;
    assert_eq!(
        held.node(copy).map(|node| &*node.name),
        Some("VBoxContainer2")
    );
    let children: Vec<_> = held.children(copy).collect();
    let [first, second] = children.as_slice() else {
        return Err("the children were not copied".into());
    };
    assert!(![play, quit].contains(&first.id) && ![play, quit].contains(&second.id));
    assert_eq!(first.focus.bottom, Some(second.id), "inside the copy");
    assert_eq!(first.focus.top, Some(title), "outside of it");
    Ok(())
}

#[test]
fn what_names_something_gone_is_told_and_kept() -> Outcome {
    let mut fixture = Fixture::new()?;
    let (id, [_, _, play, quit, _]) = menu(&mut fixture)?;
    let function = fixture.declare(&Refactor::CreateFunction)?;
    let handled = WidgetProperty::Handler(WidgetSignal::Pressed, Some(function));
    set(&mut fixture, id, play, handled)?;
    let down = WidgetProperty::Focus(WidgetSide::Bottom, Some(quit));
    set(&mut fixture, id, play, down)?;

    let users = fixture.authoring.references(function);
    let used = users.iter().any(|held| held.role == Role::Type);
    assert!(used, "the widget uses the function: {users:?}");
    let unknown = WidgetEdit::Set {
        node: play,
        property: WidgetProperty::Handler(WidgetSignal::Toggled, Some(SymbolId::new(999))),
    };
    assert!(refused(&fixture, id, unknown).is_some());
    let nobody = WidgetEdit::Set {
        node: play,
        property: WidgetProperty::Focus(WidgetSide::Left, Some(PartId(999))),
    };
    let why = refused(&fixture, id, nobody);
    assert_eq!(why, Some(WidgetError::MissingNode.message()));

    edit(&mut fixture, id, WidgetEdit::Remove { node: quit })?;
    fixture.plan_commit(&Refactor::DeleteFunction(function))?;
    let held = widget(&fixture, id)?;
    let faults = held.faults(|held| fixture.authoring.symbols().function(held).is_some());
    assert_eq!(
        faults,
        [
            WidgetFault::Focus {
                node: play,
                side: WidgetSide::Bottom,
            },
            WidgetFault::Handler {
                node: play,
                signal: WidgetSignal::Pressed,
            },
        ]
    );
    let found = fixture.authoring.diagnostics();
    for code in [Code::MissingFocusTarget, Code::MissingHandler] {
        assert!(
            found
                .iter()
                .any(|held| held.code == code && held.symbol == Some(id)),
            "{code:?}"
        );
    }
    let text = written(&fixture)?;
    assert!(text.contains("\non pressed "), "{text}");
    assert!(text.contains("\nfocus bottom "), "{text}");
    Ok(())
}

#[test]
fn a_property_that_the_class_or_the_bounds_refuse_changes_nothing() -> Outcome {
    let mut fixture = Fixture::new()?;
    let (id, [_, list, play, ..]) = menu(&mut fixture)?;
    let far = Edges {
        left: real(2e9)?,
        ..Edges::default()
    };
    let cases = [
        (list, WidgetProperty::Text("no".into())),
        (list, WidgetProperty::Handler(WidgetSignal::Pressed, None)),
        (play, WidgetProperty::Offsets(far)),
        (play, WidgetProperty::MinimumSize(real(-1.0)?, real(0.0)?)),
        (play, WidgetProperty::Text("x".repeat(4097).into())),
        (play, WidgetProperty::Variation("a\nb".into())),
    ];
    let before = widget(&fixture, id)?;
    for (node, property) in cases {
        let what = WidgetEdit::Set { node, property };
        assert!(refused(&fixture, id, what.clone()).is_some(), "{what:?}");
    }
    for name in ["", "a/b", "a.b"] {
        let what = WidgetEdit::Rename {
            node: play,
            name: name.into(),
        };
        assert_eq!(
            refused(&fixture, id, what),
            Some(WidgetError::Name.message())
        );
    }
    assert_eq!(widget(&fixture, id)?, before);

    let mut full = before;
    let root = full.nodes.first().ok_or("no root")?.id;
    let mut added = Ok(None);
    while added.is_ok() {
        added = full.apply(&WidgetEdit::Add {
            parent: root,
            at: None,
            class: WidgetClass::Panel,
        });
    }
    assert_eq!(added, Err(ContentError::Widget(WidgetError::Size)));
    assert_eq!(full.nodes.len(), visual::semantic::MAX_WIDGET_NODES);
    let what = Box::new(Held::Widget(full));
    assert!(fixture.plan(&Refactor::SetContent { id, what }).is_ok());
    Ok(())
}

#[test]
fn a_widget_is_written_whole_and_only_under_its_schema() -> Outcome {
    let mut fixture = Fixture::new()?;
    let older = written(&fixture)?;
    assert!(
        !older.starts_with("frameworks-document 15\n"),
        "nothing new in it"
    );
    let (id, [_, list, play, _, title]) = menu(&mut fixture)?;
    let edges = Edges {
        left: real(0.5)?,
        top: real(-0.0)?,
        right: real(1.0)?,
        bottom: real(1.0)?,
    };
    let wide = SizeFlags {
        sizing: Sizing::ShrinkCenter,
        expand: true,
    };
    for property in [
        WidgetProperty::Anchors(edges),
        WidgetProperty::Offsets(edges),
        WidgetProperty::Horizontal(wide),
        WidgetProperty::Vertical(wide),
        WidgetProperty::MinimumSize(real(120.0)?, real(32.5)?),
        WidgetProperty::Visible(false),
        WidgetProperty::Variation("Heading".into()),
    ] {
        set(&mut fixture, id, list, property)?;
    }
    let said = WidgetProperty::Text("Say \"hello\"\n¿sí?".into());
    set(&mut fixture, id, title, said)?;
    let back = WidgetProperty::Focus(WidgetSide::Right, Some(title));
    set(&mut fixture, id, play, back)?;

    let text = written(&fixture)?;
    assert!(text.starts_with("frameworks-document 15\n"), "{text}");
    let reopened = fixture.reopened()?;
    let held = reopened.symbols.content(id);
    let held = held.and_then(|held| held.widget()).ok_or("no widget")?;
    assert_eq!(held, &widget(&fixture, id)?);

    let older = text.replacen("frameworks-document 15", "frameworks-document 14", 1);
    assert!(decode(&older).is_err(), "a widget under an older header");
    for (from, to) in [
        ("\nhidden\n", "\nhidden\nhidden\n"),
        ("\nminimum 120 32.5\n", "\nminimum NaN 32.5\n"),
        ("\nminimum 120 32.5\n", "\nminimum inf 32.5\n"),
        (
            "\nvariation \"Heading\"\n",
            "\nvariation \"Heading\"\nbogus 1\n",
        ),
    ] {
        assert!(text.contains(from), "{text}");
        assert!(decode(&text.replacen(from, to, 1)).is_err(), "{to}");
    }
    Ok(())
}

#[test]
fn a_toggle_a_texture_and_values_are_kept_and_only_by_their_class() -> Outcome {
    let mut fixture = Fixture::new()?;
    let (id, [root, _, play, ..]) = menu(&mut fixture)?;
    let face = add(&mut fixture, id, root, WidgetClass::TextureRect)?;
    let bar = add(&mut fixture, id, root, WidgetClass::ProgressBar)?;
    let texture = TextureFile {
        uid: "uid://c0ffee".into(),
        path: "res://art/face.png".into(),
    };
    let values = ValueRange {
        minimum: real(-10.0)?,
        maximum: real(250.0)?,
        value: real(62.5)?,
    };
    set(&mut fixture, id, play, WidgetProperty::Toggle(true))?;
    let shown = WidgetProperty::Texture(Some(texture.clone()));
    set(&mut fixture, id, face, shown)?;
    set(&mut fixture, id, bar, WidgetProperty::Values(values))?;

    let text = written(&fixture)?;
    for line in [
        "\ntoggle\n",
        "\ntexture \"uid://c0ffee\" \"res://art/face.png\"\n",
        "\nrange -10 250 62.5\n",
    ] {
        assert!(text.contains(line), "{text}");
    }
    let held = widget(&fixture, id)?;
    assert!(held.node(play).is_some_and(|node| node.toggle));
    assert_eq!(
        held.node(face).and_then(|node| node.texture.clone()),
        Some(texture.clone())
    );
    assert_eq!(held.node(bar).map(|node| node.values), Some(values));

    let of = |path: &str| {
        let uid = "".into();
        let path = path.into();
        WidgetProperty::Texture(Some(TextureFile { uid, path }))
    };
    let odd = TextureFile {
        uid: "c0ffee".into(),
        ..texture.clone()
    };
    let outside = ValueRange {
        value: real(300.0)?,
        ..values
    };
    let backwards = ValueRange {
        minimum: real(5.0)?,
        maximum: real(1.0)?,
        value: real(1.0)?,
    };
    for (node, property, why) in [
        (bar, WidgetProperty::Toggle(true), WidgetError::Toggle),
        (
            play,
            WidgetProperty::Texture(Some(texture)),
            WidgetError::Texture,
        ),
        (face, of("art/face.png"), WidgetError::Texture),
        (face, of("res://"), WidgetError::Texture),
        (face, of("res://../face.png"), WidgetError::Texture),
        (
            face,
            WidgetProperty::Texture(Some(odd)),
            WidgetError::Texture,
        ),
        (play, WidgetProperty::Values(values), WidgetError::Values),
        (bar, WidgetProperty::Values(outside), WidgetError::Values),
        (bar, WidgetProperty::Values(backwards), WidgetError::Values),
    ] {
        let what = WidgetEdit::Set { node, property };
        assert_eq!(
            refused(&fixture, id, what.clone()),
            Some(why.message()),
            "{what:?}"
        );
    }
    for (from, to) in [
        ("\ntoggle\n", "\ntoggle\ntoggle\n"),
        ("\nrange -10 250 62.5\n", "\nrange -10 250\n"),
        ("\nrange -10 250 62.5\n", "\nrange -10 250 251\n"),
        ("\"res://art/face.png\"\n", "\"face.png\"\n"),
    ] {
        assert!(decode(&text.replacen(from, to, 1)).is_err(), "{to}");
    }
    Ok(())
}

#[test]
fn any_control_keeps_a_theme_of_the_project() -> Outcome {
    let mut fixture = Fixture::new()?;
    let (id, [_, list, ..]) = menu(&mut fixture)?;
    let theme = |uid: &str, path: &str| ThemeFile {
        uid: uid.into(),
        path: path.into(),
    };
    let held = theme("uid://c0ffee", "res://ui/menu.tres");
    set(
        &mut fixture,
        id,
        list,
        WidgetProperty::Theme(Some(held.clone())),
    )?;
    let text = written(&fixture)?;
    assert!(
        text.contains("\ntheme \"uid://c0ffee\" \"res://ui/menu.tres\"\n"),
        "{text}"
    );
    assert!(text.starts_with("frameworks-document 17\n"), "{text}");
    let older = text.replacen("frameworks-document 17", "frameworks-document 16", 1);
    assert!(decode(&older).is_err(), "a theme under an older header");
    let node = widget(&fixture, id)?;
    assert_eq!(
        node.node(list).and_then(|node| node.theme.clone()),
        Some(held)
    );
    for wrong in [theme("", "ui/menu.tres"), theme("c0ffee", "res://a.tres")] {
        let what = WidgetEdit::Set {
            node: list,
            property: WidgetProperty::Theme(Some(wrong)),
        };
        let why = Some(WidgetError::Theme.message());
        assert_eq!(refused(&fixture, id, what), why);
    }
    set(&mut fixture, id, list, WidgetProperty::Theme(None))?;
    assert!(!written(&fixture)?.contains("\ntheme "));
    Ok(())
}

#[test]
fn where_a_control_draws_its_text_is_kept_under_a_newer_header() -> Outcome {
    let mut fixture = Fixture::new()?;
    let (id, [root, ..]) = menu(&mut fixture)?;
    let title = add(&mut fixture, id, root, WidgetClass::Label)?;
    for property in [
        WidgetProperty::TextAlign(Some(TextAlign::Center)),
        WidgetProperty::TextValign(Some(TextValign::Fill)),
    ] {
        set(&mut fixture, id, title, property)?;
    }
    let text = written(&fixture)?;
    assert!(
        text.contains("\ntext_align center\ntext_valign fill\n"),
        "{text}"
    );
    assert!(text.starts_with("frameworks-document 26\n"), "{text}");
    assert!(decode(&text).is_ok(), "{text}");
    assert!(decode(&text.replacen("document 26", "document 25", 1)).is_err());
    assert!(decode(&text.replacen("text_valign fill", "text_valign left", 1)).is_err());
    Ok(())
}

#[test]
fn a_root_that_follows_an_actor_is_kept_under_a_newer_header() -> Outcome {
    let mut fixture = Fixture::new()?;
    let (id, [root, list, ..]) = menu(&mut fixture)?;
    let real = |value| visual::graph::Float::new(value).ok_or("not finite");
    let follow = WidgetProperty::Follow(Some(visual::semantic::Follow {
        offset: [real(0.0)?, real(2.5)?, real(0.0)?],
        pivot: [real(0.5)?, real(1.0)?],
    }));
    let below = WidgetEdit::Set {
        node: list,
        property: follow.clone(),
    };
    let why = Some(WidgetError::Follow.message());
    assert_eq!(refused(&fixture, id, below), why);
    set(&mut fixture, id, root, follow)?;
    let text = written(&fixture)?;
    assert!(text.contains("\nfollow 0 2.5 0 0.5 1\n"), "{text}");
    assert!(text.starts_with("frameworks-document 28\n"), "{text}");
    assert!(decode(&text).is_ok(), "{text}");
    assert!(decode(&text.replacen("document 28", "document 27", 1)).is_err());
    Ok(())
}

#[test]
fn any_control_keeps_its_clipping_tooltip_and_input() -> Outcome {
    let mut fixture = Fixture::new()?;
    let (id, [_, list, ..]) = menu(&mut fixture)?;
    for property in [
        WidgetProperty::Clip(true),
        WidgetProperty::Tooltip("Two\nlines".into()),
        WidgetProperty::Mouse(Some(MouseFilter::Pass)),
        WidgetProperty::FocusMode(Some(FocusMode::Never)),
    ] {
        set(&mut fixture, id, list, property)?;
    }
    let text = written(&fixture)?;
    for line in [
        "\nclip\n",
        "\ntooltip ",
        "\nmouse pass\n",
        "\nfocus_mode none\n",
    ] {
        assert!(text.contains(line), "{line:?} not in {text}");
    }
    assert!(text.starts_with("frameworks-document 17\n"), "{text}");
    let older = text.replacen("frameworks-document 17", "frameworks-document 16", 1);
    assert!(decode(&older).is_err(), "new words under an older header");
    for (from, to) in [
        ("mouse pass", "mouse away"),
        ("focus_mode none", "focus_mode none\nfocus_mode all"),
    ] {
        assert!(decode(&text.replacen(from, to, 1)).is_err(), "{to}");
    }
    let what = WidgetEdit::Set {
        node: list,
        property: WidgetProperty::Tooltip("x".repeat(4097).into()),
    };
    let why = Some(WidgetError::Tooltip.message());
    assert_eq!(refused(&fixture, id, what), why);
    Ok(())
}

#[test]
fn a_tree_is_no_deeper_than_its_bound() -> Outcome {
    let mut held = Widget::default();
    let mut parent = held.nodes.first().ok_or("no root")?.id;
    for level in 2..=visual::semantic::MAX_WIDGET_DEPTH + 1 {
        let what = WidgetEdit::Add {
            parent,
            at: None,
            class: WidgetClass::Margin,
        };
        let added = held.apply(&what);
        if level > visual::semantic::MAX_WIDGET_DEPTH {
            assert_eq!(added, Err(ContentError::Widget(WidgetError::Size)));
        } else {
            parent = added.map_err(ContentError::message)?.ok_or("no node")?;
        }
    }
    Ok(())
}

#[test]
fn deleting_a_function_another_side_connects_is_a_conflict() -> Outcome {
    let mut fixture = Fixture::new()?;
    let (id, [_, _, play, ..]) = menu(&mut fixture)?;
    let function = fixture.declare(&Refactor::CreateFunction)?;
    let base = fixture.snapshot()?;
    let handled = WidgetProperty::Handler(WidgetSignal::Pressed, Some(function));
    set(&mut fixture, id, play, handled)?;
    let local = fixture.snapshot()?;
    fixture.undo()?;
    fixture.plan_commit(&Refactor::DeleteFunction(function))?;
    let external = fixture.snapshot()?;

    let proposal = Proposal::new(&base, &local, &external);
    let proposal = proposal.map_err(MergeError::message)?;
    let found = proposal.conflicts().iter().any(|conflict| {
        conflict.subject == Subject::Declaration(function)
            && conflict.reason == Reason::DeletedAndUsed
    });
    assert!(found, "{:?}", proposal.conflicts());
    Ok(())
}

#[test]
fn a_duplicated_widget_keeps_its_own_tree() -> Outcome {
    let mut fixture = Fixture::new()?;
    let (id, _) = menu(&mut fixture)?;
    let copy = fixture.declare(&Refactor::Duplicate(id))?;
    assert_eq!(widget(&fixture, copy)?, widget(&fixture, id)?);
    fixture.plan_commit(&Refactor::Delete(copy))?;
    assert!(widget(&fixture, copy).is_err());
    Ok(())
}

#[test]
fn an_instance_of_a_widget_is_kept_holds_nothing_and_cannot_go_round() -> Outcome {
    let mut fixture = Fixture::new()?;
    let (id, [root, _, play, ..]) = menu(&mut fixture)?;
    let card = fixture.declare(&Refactor::CreateWidget)?;
    let nest = |parent, widget| WidgetEdit::Nest {
        parent,
        at: None,
        widget,
        name: "Card".into(),
        anchors: Edges::default(),
        offsets: Edges::default(),
    };
    let held = edit(&mut fixture, id, nest(root, card))?.ok_or("nothing was added")?;
    let node = widget(&fixture, id)?.node(held).cloned().ok_or("no node")?;
    assert_eq!(
        (node.widget, node.class),
        (Some(card), WidgetClass::Control)
    );
    // It is written in the schema that holds the other marks of a control.
    assert!(written(&fixture)?.contains("instance "));
    let used = fixture.authoring.references(card);
    assert!(used.iter().any(|held| held.role == Role::Type), "{used:?}");

    // It holds no controls of its own, and the root is none.
    let child = WidgetEdit::Add {
        parent: held,
        at: None,
        class: WidgetClass::Label,
    };
    let only = Some(WidgetError::Instance.message());
    assert_eq!(refused(&fixture, id, child), only);
    let into = WidgetEdit::Reparent {
        node: play,
        parent: held,
        at: None,
    };
    assert_eq!(refused(&fixture, id, into), only);
    // Neither itself nor what holds it goes into a widget.
    let round = Some(WidgetError::Round.message());
    let other = widget(&fixture, card)?.nodes.first().ok_or("no root")?.id;
    assert_eq!(refused(&fixture, card, nest(other, card)), round);
    assert_eq!(refused(&fixture, card, nest(other, id)), round);

    // Deleting the widget is told and the instance kept.
    fixture.plan_commit(&Refactor::Delete(card))?;
    assert_eq!(
        widget(&fixture, id)?
            .node(held)
            .and_then(|held| held.widget),
        Some(card)
    );
    let told = fixture.authoring.diagnostics();
    let gone = |found: &visual::authoring::Diagnostic| {
        found.code == Code::MissingWidget && found.symbol == Some(id)
    };
    assert!(told.iter().any(gone), "{told:?}");
    Ok(())
}
