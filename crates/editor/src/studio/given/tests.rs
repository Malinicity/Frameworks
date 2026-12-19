use super::*;
use crate::studio::declare::{Act, NewSymbol};
use crate::studio::reference::Msg as Reference;
use visual::graph::{Builtin, GraphError, Kind, NodeId, Parts, Pin};

fn placed(kind: Kind) -> Result<(Studio, NodeId), GraphError> {
    let mut studio = Studio::new()?;
    let _ = studio.update(Message::Add(kind));
    let id = studio.selection.first().copied();
    Ok((studio, id.ok_or(GraphError::MissingNode)?))
}

fn ask(studio: &mut Studio, node: NodeId) {
    let asked = Asked {
        tab: studio.workspace.active,
        revision: studio.session().revision(),
        slot: Slot::Input(Endpoint {
            node,
            pin: Pin::Left,
        }),
        area: None,
    };
    let _ = studio.update(Message::Given(Msg::Ask(asked)));
}

fn write(studio: &mut Studio, text: &str) {
    let _ = studio.update(Message::Given(Msg::Type(String::from(text))));
}

fn held(studio: &Studio, node: NodeId) -> Option<Literal> {
    studio
        .session()
        .graph()
        .node(node)?
        .given(Pin::Left)
        .cloned()
}

fn number(text: &str) -> Option<Literal> {
    Literal::parse(DataType::Float, text).ok()
}

#[test]
fn enter_writes_the_value_and_one_undo_takes_it_back() -> Result<(), GraphError> {
    let (mut studio, node) = placed(Kind::Subtract)?;
    ask(&mut studio, node);
    write(&mut studio, "2.5");
    let _ = studio.update(Message::Given(Msg::Commit));
    assert!(studio.given.is_none());
    assert_eq!(held(&studio, node), number("2.5"));
    let _ = studio.update(Message::Undo);
    assert_eq!(held(&studio, node), None);
    Ok(())
}

#[test]
fn going_elsewhere_writes_and_escape_does_not() -> Result<(), GraphError> {
    for (leave, written) in [
        (Message::Select(None), true),
        (Message::DismissPopup, true),
        (Message::Reference(Reference::Leave), false),
    ] {
        let (mut studio, node) = placed(Kind::Subtract)?;
        ask(&mut studio, node);
        write(&mut studio, "4");
        let _ = studio.update(leave);
        assert!(studio.given.is_none());
        assert_eq!(held(&studio, node).is_some(), written);
    }
    Ok(())
}

#[test]
fn what_is_not_a_value_stays_in_its_field_with_why() -> Result<(), GraphError> {
    let (mut studio, node) = placed(Kind::Subtract)?;
    ask(&mut studio, node);
    write(&mut studio, "fast");
    let _ = studio.update(Message::Given(Msg::Commit));
    assert!(studio.value_refused());
    assert_eq!(held(&studio, node), None);
    let _ = studio.update(Message::Select(None));
    assert!(studio.given.is_none());
    assert_ne!(studio.status, "Ready");
    Ok(())
}

#[test]
fn a_field_left_as_it_was_opened_changes_nothing() -> Result<(), GraphError> {
    let (mut studio, node) = placed(Kind::Subtract)?;
    let before = studio.session().revision();
    ask(&mut studio, node);
    let _ = studio.update(Message::DismissPopup);
    assert_eq!(studio.session().revision(), before);
    Ok(())
}

#[test]
fn reset_and_an_emptied_field_leave_the_input_to_its_default() -> Result<(), GraphError> {
    let (mut studio, node) = placed(Kind::Subtract)?;
    let input = Endpoint {
        node,
        pin: Pin::Left,
    };
    for reset in [true, false] {
        ask(&mut studio, node);
        write(&mut studio, "3");
        let _ = studio.update(Message::Given(Msg::Commit));
        if reset {
            let (tab, revision) = (studio.workspace.active, studio.session().revision());
            let _ = studio.update(Message::Given(Msg::Reset(tab, revision, input)));
        } else {
            ask(&mut studio, node);
            write(&mut studio, "");
            let _ = studio.update(Message::Given(Msg::Commit));
        }
        assert_eq!(held(&studio, node), None);
    }
    Ok(())
}

#[test]
fn a_value_asked_over_an_older_graph_is_refused() -> Result<(), GraphError> {
    let (mut studio, node) = placed(Kind::Subtract)?;
    let stale = Asked {
        tab: studio.workspace.active,
        revision: studio.session().revision(),
        slot: Slot::Input(Endpoint {
            node,
            pin: Pin::Left,
        }),
        area: None,
    };
    let _ = studio.update(Message::Declare(Act::Create(NewSymbol::Member)));
    let _ = studio.update(Message::Add(Kind::Branch));
    let _ = studio.update(Message::Given(Msg::Ask(stale)));
    assert!(studio.given.is_none());
    Ok(())
}

#[test]
fn the_value_of_a_literal_is_written_on_its_node() -> Result<(), GraphError> {
    let (mut studio, node) = placed(Kind::Literal(DataType::Float))?;
    let asked = Asked {
        tab: studio.workspace.active,
        revision: studio.session().revision(),
        slot: Slot::Literal(node),
        area: None,
    };
    let _ = studio.update(Message::Given(Msg::Ask(asked)));
    write(&mut studio, "4");
    let _ = studio.update(Message::Given(Msg::Commit));
    assert!(studio.given.is_none());
    let literal = |studio: &Studio| studio.session().graph().node(node)?.literal().cloned();
    assert_eq!(literal(&studio), number("4"));
    let _ = studio.update(Message::Undo);
    assert_eq!(literal(&studio), number("0"));
    Ok(())
}

fn literal(studio: &mut Studio, node: NodeId, text: &str) {
    let asked = Asked {
        tab: studio.workspace.active,
        revision: studio.session().revision(),
        slot: Slot::Literal(node),
        area: None,
    };
    let _ = studio.update(Message::Given(Msg::Ask(asked)));
    write(studio, text);
}

fn stored(studio: &Studio, node: NodeId) -> Option<Literal> {
    studio.session().graph().node(node)?.literal().cloned()
}

#[test]
fn a_literal_text_can_be_emptied_and_a_number_cannot() -> Result<(), GraphError> {
    for builtin in [Builtin::NodePath, Builtin::StringName] {
        let ty = DataType::Builtin(builtin);
        let (mut studio, node) = placed(Kind::Literal(ty))?;
        let held = |text: &str| Some(Literal::Builtin(builtin, Parts::Text(text.into())));
        for text in ["Body/Head", ""] {
            literal(&mut studio, node, text);
            let _ = studio.update(Message::Given(Msg::Commit));
            assert!(studio.given.is_none(), "{text:?}");
            assert_eq!(stored(&studio, node), held(text));
        }
        // Writing what it holds is no step of history.
        let revision = studio.session().revision();
        literal(&mut studio, node, "");
        let _ = studio.update(Message::Given(Msg::Commit));
        assert_eq!(studio.session().revision(), revision);
        let _ = studio.update(Message::Undo);
        assert_eq!(stored(&studio, node), held("Body/Head"));
        let _ = studio.update(Message::Redo);
        assert_eq!(stored(&studio, node), held(""));
    }
    let (mut studio, node) = placed(Kind::Literal(DataType::Float))?;
    literal(&mut studio, node, "  ");
    let _ = studio.update(Message::Given(Msg::Commit));
    assert!(studio.value_refused());
    assert_eq!(stored(&studio, node), number("0"));
    Ok(())
}

#[test]
fn a_refused_value_holds_back_what_would_leave_it_out() -> Result<(), GraphError> {
    let entered = |studio: &mut Studio| drop(studio.update(Message::Given(Msg::Commit)));
    let left = |_: &mut Studio| {};
    for enter in [entered, left] as [fn(&mut Studio); 2] {
        let (mut studio, node) = placed(Kind::Literal(DataType::Float))?;
        literal(&mut studio, node, "fast");
        enter(&mut studio);
        for act in [
            Message::DismissPopup,
            Message::Run(crate::studio::run::Msg::Start),
            Message::Menu(crate::studio::Menu::Build),
            Message::Build(crate::studio::build::Msg::Compile),
            Message::Run(crate::studio::run::Msg::Start),
        ] {
            let _ = studio.update(act.clone());
            assert!(studio.value_refused(), "{act:?}");
        }
        assert_eq!(stored(&studio, node), number("0"));
        let _ = studio.update(Message::Escape);
        assert!(studio.given.is_none());
        assert!(!studio.value_refused());
    }
    Ok(())
}

#[test]
fn a_refused_value_of_the_inspector_holds_back_a_build_until_escape() -> Result<(), GraphError> {
    let (mut studio, node) = placed(Kind::Literal(DataType::Float))?;
    let _ = studio.update(Message::Declare(Act::NodeValue(String::from("fast"))));
    let _ = studio.update(Message::Declare(Act::CommitNodeValue));
    let refused = studio.status;
    for _ in 0..2 {
        let _ = studio.update(Message::Build(crate::studio::build::Msg::Compile));
        assert_eq!(studio.status, refused);
    }
    let _ = studio.update(Message::Escape);
    let _ = studio.update(Message::Build(crate::studio::build::Msg::Compile));
    assert_ne!(studio.status, refused);
    assert_eq!(stored(&studio, node), number("0"));
    Ok(())
}
