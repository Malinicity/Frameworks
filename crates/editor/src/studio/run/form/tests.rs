//! The list of breakpoints and the fields that write one.

use super::*;
use crate::studio::run::points::Standing;
use visual::graph::{Edit, GraphError, Kind, NodeId, Pin, Position, Properties};

type Outcome = Result<(), Box<dyn std::error::Error>>;

/// A studio on a graph with a marked print and a whole number to read.
fn marked() -> Result<(Studio, Target, NodeId), Box<dyn std::error::Error>> {
    let mut studio = Studio::new().map_err(|error| error.message())?;
    let graph = studio.workspace.active.graph();
    let document = studio.workspace.document().ok_or("no document")?;
    let number = document.id().number();
    let node = place(&mut studio, Kind::Print, 0)?;
    let other = place(&mut studio, Kind::Literal(DataType::Integer), 200)?;
    let target = Target::Node {
        document: number,
        graph,
        node,
    };
    let properties = Properties {
        breakpoint: true,
        ..Properties::default()
    };
    let marked = studio.edit_at(number, graph, Edit::Properties(node, properties));
    marked.map_err(GraphError::message)?;
    Ok((studio, target, other))
}

fn place(studio: &mut Studio, kind: Kind, x: i32) -> Result<NodeId, &'static str> {
    let add = Edit::Add(kind, Position::new(x, 0));
    apply(studio, add)?.ok_or("no node")
}

fn apply(studio: &mut Studio, edit: Edit) -> Result<Option<NodeId>, &'static str> {
    let revision = studio.workspace.session().revision();
    let editing = studio.workspace.edit().map_err(GraphError::message)?;
    let made = editing.apply(revision, edit);
    made.map_err(GraphError::message)
}

fn standing(studio: &Studio, target: Target) -> Option<Standing> {
    let points = studio.points();
    let found = points.iter().find(|point| point.target == target);
    found.map(|point| point.standing)
}

fn write(studio: &mut Studio, messages: impl IntoIterator<Item = Msg>) {
    for message in messages {
        drop(studio.points_message(message));
    }
}

fn kept(studio: &Studio, target: Target) -> Option<Trigger> {
    let Target::Node {
        document,
        graph,
        node,
    } = target
    else {
        return None;
    };
    let held = studio.node_at(document, graph, node);
    held.map(|held| held.trigger().clone())
}

#[test]
fn a_breakpoint_is_listed_switched_and_removed_and_each_is_one_step() -> Outcome {
    let (mut studio, target, _) = marked()?;
    assert_eq!(standing(&studio, target), Some(Standing::Unchecked));
    write(&mut studio, [Msg::Switch(target, false)]);
    assert_eq!(standing(&studio, target), Some(Standing::Off));
    write(&mut studio, [Msg::All(true)]);
    assert_eq!(standing(&studio, target), Some(Standing::Unchecked));
    write(&mut studio, [Msg::All(false)]);
    assert_eq!(standing(&studio, target), Some(Standing::Off));
    write(&mut studio, [Msg::Step(true)]);
    assert_eq!(studio.run.visited, Some(target));
    write(&mut studio, [Msg::Remove(target)]);
    assert!(studio.points().is_empty());
    let revision = studio.workspace.session().revision();
    let undone = studio.workspace.undo(revision);
    undone.map_err(GraphError::message)?;
    assert_eq!(standing(&studio, target), Some(Standing::Off));
    write(&mut studio, [Msg::RemoveAll]);
    assert!(studio.points().is_empty());
    Ok(())
}

#[test]
fn the_fields_write_a_condition_hits_and_a_message_and_refuse_what_cannot_be() -> Outcome {
    let (mut studio, target, other) = marked()?;
    let index = Watched::Output {
        node: other.number(),
        pin: Pin::Value,
    };
    let names = studio.choices(target);
    assert!(names.iter().any(|held| held.watched == Some(index)));
    write(
        &mut studio,
        [
            Msg::Open(target),
            Msg::Value(Some(index)),
            Msg::Compare(Compare::Greater),
            Msg::Against(String::from("2.5")),
            Msg::Apply,
        ],
    );
    let problem = studio.run.form.as_ref().and_then(|form| form.problem);
    assert_eq!(problem, Some("Compare it with a whole number"));
    assert_eq!(kept(&studio, target), Some(Trigger::default()));
    write(
        &mut studio,
        [
            Msg::Against(String::from("2")),
            Msg::Hits(HitRule::Every),
            Msg::Count(String::from("0")),
            Msg::Apply,
        ],
    );
    let problem = studio.run.form.as_ref().and_then(|form| form.problem);
    assert_eq!(problem, Some("Write how many hits, one or more"));
    write(
        &mut studio,
        [
            Msg::Count(String::from("3")),
            Msg::Logs(true),
            Msg::Text(String::from("turn")),
            Msg::Shows(index),
            Msg::Apply,
        ],
    );
    assert!(studio.run.form.is_none());
    let trigger = kept(&studio, target).ok_or("no node")?;
    assert_eq!(trigger.hits, Some(Hits::Every(3)));
    assert_eq!(trigger.condition.map(|held| held.value), Some(index));
    let log = trigger.log.as_ref().ok_or("no message")?;
    assert_eq!((&*log.text, log.values.as_slice()), ("turn", &[index][..]));
    let does = studio.points().first().map(|point| point.does.clone());
    let does = does.ok_or("not listed")?;
    assert!(does.contains("> 2 · every 3 hits"), "{does}");
    // The node it reads goes: it is told, and not silently ignored.
    apply(&mut studio, Edit::Delete(other))?;
    assert_eq!(
        standing(&studio, target),
        Some(Standing::Invalid("it reads a value that is gone"))
    );
    Ok(())
}
