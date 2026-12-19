//! Wire operations as the studio performs them, from the message the canvas
//! or a menu sends to the graph that results.

use super::{Place, WireAct};
use crate::studio::{Message, Studio};
use iced::Point;
use visual::graph::{
    DataType, Edit, Endpoint, GraphError, Kind, Link, NodeId, Operation, Pin, Position, Revision,
};

type Outcome = Result<(), GraphError>;

fn empty() -> Result<Studio, GraphError> {
    let mut studio = Studio::new()?;
    studio.workspace.create()?;
    studio.select(None);
    Ok(studio)
}

fn add(studio: &mut Studio, kind: Kind) -> Result<NodeId, GraphError> {
    let id = studio.workspace.place(kind, Position::new(0, 0))?;
    id.ok_or(GraphError::MissingNode)
}

const fn end(node: NodeId, pin: Pin) -> Endpoint {
    Endpoint { node, pin }
}

fn connect(studio: &mut Studio, from: Endpoint, to: Endpoint) -> Outcome {
    let revision = studio.session().revision();
    let editing = studio.workspace.edit()?;
    editing.apply(revision, Edit::Connect(from, to))?;
    Ok(())
}

fn act(studio: &mut Studio, act: WireAct) {
    drop(studio.update(Message::Wire(act)));
}

fn here() -> Place {
    Place {
        position: Position::new(400, 100),
        screen: Point::ORIGIN,
    }
}

fn now(studio: &Studio) -> (crate::studio::GraphTab, Revision) {
    (studio.workspace.active, studio.session().revision())
}

fn counts(studio: &Studio) -> (usize, usize) {
    let graph = studio.session().graph();
    (graph.nodes().count(), graph.edges().count())
}

fn offered(studio: &Studio) -> Vec<Kind> {
    let offer = studio.offer.as_ref();
    let choices = offer.map(|offer| offer.choices.as_slice());
    let choices = choices.into_iter().flatten();
    choices.filter_map(|choice| choice.kind).collect()
}

fn choose(studio: &mut Studio, kind: Kind) -> Outcome {
    let index = offered(studio).iter().position(|held| *held == kind);
    act(
        studio,
        WireAct::Choose(index.ok_or(GraphError::MissingNode)?),
    );
    Ok(())
}

fn released(studio: &mut Studio, endpoint: Endpoint, output: bool) {
    let (tab, revision) = now(studio);
    let place = here();
    act(
        studio,
        WireAct::Released {
            tab,
            revision,
            endpoint,
            output,
            place,
        },
    );
}

fn first_link(studio: &Studio) -> Result<Link, GraphError> {
    let link = studio.session().graph().edges().next();
    link.ok_or(GraphError::MissingNode)
}

#[test]
fn releasing_on_empty_canvas_offers_only_what_the_wire_fits() -> Outcome {
    let mut studio = empty()?;
    let flag = add(&mut studio, Kind::Boolean)?;
    released(&mut studio, end(flag, Pin::Value), true);
    let kinds = offered(&studio);
    assert!(kinds.contains(&Kind::Branch));
    assert!(!kinds.contains(&Kind::Add));
    Ok(())
}

#[test]
fn a_wire_dragged_from_an_input_offers_producers() -> Outcome {
    let mut studio = empty()?;
    let sum = add(&mut studio, Kind::Add)?;
    released(&mut studio, end(sum, Pin::Left), false);
    let kinds = offered(&studio);
    assert!(kinds.contains(&Kind::Literal(DataType::Float)));
    assert!(!kinds.contains(&Kind::Print));
    Ok(())
}

#[test]
fn choosing_places_and_connects_in_one_undoable_step() -> Outcome {
    let mut studio = empty()?;
    let flag = add(&mut studio, Kind::Boolean)?;
    released(&mut studio, end(flag, Pin::Value), true);
    choose(&mut studio, Kind::Branch)?;
    assert_eq!(counts(&studio), (2, 1));
    assert!(studio.offer.is_none());
    drop(studio.update(Message::Undo));
    assert_eq!(counts(&studio), (1, 0));
    Ok(())
}

#[test]
fn dismissing_the_offer_changes_nothing() -> Outcome {
    let mut studio = empty()?;
    let flag = add(&mut studio, Kind::Boolean)?;
    let before = studio.session().revision();
    released(&mut studio, end(flag, Pin::Value), true);
    drop(studio.update(Message::DismissPopup));
    assert!(studio.offer.is_none());
    assert_eq!(studio.session().revision(), before);
    Ok(())
}

#[test]
fn an_integer_dropped_on_a_float_input_offers_the_converter() -> Outcome {
    let mut studio = empty()?;
    let whole = add(&mut studio, Kind::Literal(DataType::Integer))?;
    let sum = add(&mut studio, Kind::Add)?;
    let (tab, revision) = now(&studio);
    let (from, to) = (end(whole, Pin::Value), end(sum, Pin::Left));
    let place = here();
    act(
        &mut studio,
        WireAct::Refused {
            tab,
            revision,
            from,
            to,
            place,
        },
    );
    assert_eq!(offered(&studio), [Kind::ToFloat]);
    assert_eq!(counts(&studio), (2, 0));
    choose(&mut studio, Kind::ToFloat)?;
    assert_eq!(counts(&studio), (3, 2));
    drop(studio.update(Message::Undo));
    assert_eq!(counts(&studio), (2, 0));
    Ok(())
}

#[test]
fn a_float_dropped_on_an_integer_input_offers_each_way_to_make_it_whole() -> Outcome {
    let mut studio = empty()?;
    let real = add(&mut studio, Kind::Literal(DataType::Float))?;
    let sum = add(&mut studio, Kind::AddInteger)?;
    let (tab, revision) = now(&studio);
    let (from, to) = (end(real, Pin::Value), end(sum, Pin::Left));
    let place = here();
    act(
        &mut studio,
        WireAct::Refused {
            tab,
            revision,
            from,
            to,
            place,
        },
    );
    let kinds = [Kind::Truncate, Kind::Floor, Kind::Ceiling, Kind::Round];
    assert_eq!(offered(&studio), kinds);
    choose(&mut studio, Kind::Floor)?;
    assert_eq!(counts(&studio), (3, 2));
    Ok(())
}

#[test]
fn a_number_dropped_on_a_text_offers_to_write_it() -> Outcome {
    let mut studio = empty()?;
    let real = add(&mut studio, Kind::Literal(DataType::Float))?;
    let print = add(&mut studio, Kind::Print)?;
    let (tab, revision) = now(&studio);
    let (from, to) = (end(real, Pin::Value), end(print, Pin::Message));
    let place = here();
    act(
        &mut studio,
        WireAct::Refused {
            tab,
            revision,
            from,
            to,
            place,
        },
    );
    let show = Kind::Collection(Operation::Show, DataType::Float);
    assert_eq!(offered(&studio), [show]);
    choose(&mut studio, show)?;
    assert_eq!(counts(&studio), (3, 2));
    Ok(())
}

#[test]
fn types_with_no_registered_conversion_are_refused_in_words() -> Outcome {
    let mut studio = empty()?;
    let flag = add(&mut studio, Kind::Boolean)?;
    let sum = add(&mut studio, Kind::Add)?;
    let (tab, revision) = now(&studio);
    let (from, to) = (end(flag, Pin::Value), end(sum, Pin::Left));
    let place = here();
    act(
        &mut studio,
        WireAct::Refused {
            tab,
            revision,
            from,
            to,
            place,
        },
    );
    assert!(studio.offer.is_none());
    assert_eq!(studio.status, GraphError::IncompatibleType.message());
    Ok(())
}

#[test]
fn a_reroute_keeps_the_type_of_the_connection_it_splits() -> Outcome {
    let mut studio = empty()?;
    let value = add(&mut studio, Kind::Constant)?;
    let sum = add(&mut studio, Kind::Add)?;
    connect(&mut studio, end(value, Pin::Value), end(sum, Pin::Left))?;
    let link = first_link(&studio)?;
    let (tab, revision) = now(&studio);
    let place = here();
    act(
        &mut studio,
        WireAct::Reroute {
            tab,
            revision,
            link,
            place,
        },
    );
    assert_eq!(counts(&studio), (3, 2));
    let graph = studio.session().graph();
    let relay = Kind::Relay(Some(DataType::Float));
    assert!(graph.nodes().any(|node| node.kind() == relay));
    drop(studio.update(Message::Undo));
    assert_eq!(counts(&studio), (2, 1));
    Ok(())
}

#[test]
fn a_node_inserted_into_a_wire_is_chosen_among_those_that_fit_both_ends() -> Outcome {
    let mut studio = empty()?;
    let event = add(&mut studio, Kind::Damage)?;
    let last = add(&mut studio, Kind::Death)?;
    connect(&mut studio, end(event, Pin::Next), end(last, Pin::Enter))?;
    let link = first_link(&studio)?;
    let (tab, revision) = now(&studio);
    let place = here();
    act(
        &mut studio,
        WireAct::Insert {
            tab,
            revision,
            link,
            place,
        },
    );
    let kinds = offered(&studio);
    assert!(kinds.contains(&Kind::Print));
    assert!(!kinds.contains(&Kind::Damage));
    choose(&mut studio, Kind::Print)?;
    assert_eq!(counts(&studio), (3, 2));
    Ok(())
}

#[test]
fn transferring_moves_every_connection_of_the_pin() -> Outcome {
    let mut studio = empty()?;
    let old = add(&mut studio, Kind::Constant)?;
    let new = add(&mut studio, Kind::Constant)?;
    let sum = add(&mut studio, Kind::Add)?;
    connect(&mut studio, end(old, Pin::Value), end(sum, Pin::Left))?;
    connect(&mut studio, end(old, Pin::Value), end(sum, Pin::Right))?;
    let (tab, revision) = now(&studio);
    let (from, to) = (end(old, Pin::Value), end(new, Pin::Value));
    let output = true;
    act(
        &mut studio,
        WireAct::Transfer {
            tab,
            revision,
            from,
            output,
            to,
        },
    );
    let graph = studio.session().graph();
    assert!(graph.edges().all(|link| link.from == to));
    assert_eq!(graph.edges().count(), 2);
    Ok(())
}

#[test]
fn an_answer_to_an_older_graph_is_refused() -> Outcome {
    let mut studio = empty()?;
    let flag = add(&mut studio, Kind::Boolean)?;
    let (tab, revision) = now(&studio);
    add(&mut studio, Kind::Boolean)?;
    let endpoint = end(flag, Pin::Value);
    let (output, place) = (true, here());
    act(
        &mut studio,
        WireAct::Released {
            tab,
            revision,
            endpoint,
            output,
            place,
        },
    );
    assert!(studio.offer.is_none());
    assert_eq!(studio.status, GraphError::StaleRevision.message());
    Ok(())
}

#[test]
fn delete_and_reconnect_shows_the_route_before_doing_it() -> Outcome {
    let mut studio = empty()?;
    let event = add(&mut studio, Kind::Damage)?;
    let middle = add(&mut studio, Kind::Death)?;
    let last = add(&mut studio, Kind::Death)?;
    connect(&mut studio, end(event, Pin::Next), end(middle, Pin::Enter))?;
    connect(&mut studio, end(middle, Pin::Next), end(last, Pin::Enter))?;
    act(&mut studio, WireAct::Bridge(middle, here()));
    let label = studio
        .offer
        .as_ref()
        .and_then(|offer| offer.choices.first());
    let label = label.map(|choice| choice.label.as_str());
    assert_eq!(label, Some("Connect On Damage Received → Handle Death"));
    assert_eq!(counts(&studio), (3, 2));
    act(&mut studio, WireAct::Choose(0));
    assert_eq!(counts(&studio), (2, 1));
    Ok(())
}

#[test]
fn delete_and_reconnect_is_refused_where_the_route_is_ambiguous() -> Outcome {
    let mut studio = empty()?;
    let lonely = add(&mut studio, Kind::Branch)?;
    act(&mut studio, WireAct::Bridge(lonely, here()));
    assert!(studio.offer.is_none());
    assert_eq!(counts(&studio), (1, 0));
    Ok(())
}
