//! What a breakpoint does: kept while it is off, taken with the breakpoint,
//! undone, saved, and never carried to nodes it does not name.

use std::error::Error;
use visual::authoring::{Authoring, Refactor};
use visual::document::{DocumentId, GraphId, decode, encode};
use visual::graph::{
    Compare, Condition, Constant, DataType, Edit, Float, Fragment, GraphError, Hits, Kind, Literal,
    Message, NodeId, Pin, Position, Properties, Session, Trigger, Watched,
};
use visual::semantic::Scope;

type Made<T> = Result<T, Box<dyn Error>>;
type Outcome = Made<()>;

struct Held {
    authoring: Authoring,
    graph: GraphId,
    number: NodeId,
    print: NodeId,
}

fn failed(error: GraphError) -> Box<dyn Error> {
    error.message().into()
}

/// A whole number and, beside it, a node that has a breakpoint.
fn held() -> Made<Held> {
    let session = Session::new(16, 64).map_err(failed)?;
    let graphs = [(Box::from("Main"), session)];
    let authoring = Authoring::new(DocumentId::new(5), graphs);
    let mut authoring = authoring.map_err(|error| error.message())?;
    let (graph, _) = authoring.graphs().next().ok_or("no graph")?;
    let mut place = |kind, at| -> Made<NodeId> {
        let placed = authoring.place(graph, kind, Position::new(at, 0));
        Ok(placed.map_err(failed)?.ok_or("nothing was placed")?)
    };
    let number = place(Kind::Literal(DataType::Integer), 0)?;
    let print = place(Kind::Print, 300)?;
    let mut held = Held {
        authoring,
        graph,
        number,
        print,
    };
    held.mark(print)?;
    Ok(held)
}

impl Held {
    fn edit(&mut self, edit: Edit) -> Result<Option<NodeId>, GraphError> {
        let session = self.authoring.session(self.graph);
        let revision = session.ok_or(GraphError::StaleRevision)?.revision();
        self.authoring.edit(self.graph).apply(revision, edit)
    }

    fn mark(&mut self, node: NodeId) -> Outcome {
        let properties = Properties {
            breakpoint: true,
            ..Properties::default()
        };
        self.edit(Edit::Properties(node, properties))
            .map_err(failed)?;
        Ok(())
    }

    fn trigger(&self, node: NodeId) -> Made<Trigger> {
        let session = self.authoring.session(self.graph).ok_or("no graph")?;
        let node = session.graph().node(node).ok_or("no node")?;
        Ok(node.trigger().clone())
    }

    /// A condition on the number, a hit count and a message that writes it.
    fn everything(&self) -> Trigger {
        let value = Watched::Output {
            node: self.number.number(),
            pin: Pin::Value,
        };
        Trigger {
            off: false,
            condition: Some(Condition {
                value,
                compare: Compare::AtLeast,
                against: Constant::Integer(-3),
            }),
            hits: Some(Hits::Every(4)),
            log: Some(Message {
                text: "saw \"it\"\n".into(),
                values: vec![value],
            }),
        }
    }

    fn set(&mut self, trigger: Trigger) -> Result<(), GraphError> {
        self.edit(Edit::Trigger(self.print, Box::new(trigger)))
            .map(drop)
    }
}

#[test]
fn off_keeps_what_it_did_and_taking_it_out_lets_go_of_it() -> Outcome {
    let mut held = held()?;
    let asked = held.everything();
    held.set(asked.clone()).map_err(failed)?;
    let meant = held.authoring.build_identity();
    held.edit(Edit::SwitchBreakpoints(false)).map_err(failed)?;
    let off = Trigger {
        off: true,
        ..asked.clone()
    };
    assert_eq!(held.trigger(held.print)?, off);
    let again = held.edit(Edit::SwitchBreakpoints(false));
    assert_eq!(again, Err(GraphError::NoChange));
    held.edit(Edit::SwitchBreakpoints(true)).map_err(failed)?;
    assert_eq!(held.trigger(held.print)?, asked);
    // Debugging is no part of what the program means.
    assert!(held.authoring.build_identity() == meant);

    held.edit(Edit::ClearBreakpoints).map_err(failed)?;
    assert_eq!(held.trigger(held.print)?, Trigger::default());
    held.authoring.undo().map_err(failed)?;
    assert_eq!(held.trigger(held.print)?, asked);

    held.edit(Edit::Properties(held.print, Properties::default()))
        .map_err(failed)?;
    assert_eq!(held.trigger(held.print)?, Trigger::default());
    held.authoring.undo().map_err(failed)?;
    assert_eq!(held.trigger(held.print)?, asked);
    Ok(())
}

#[test]
fn what_cannot_be_read_or_asked_is_refused() -> Outcome {
    let mut held = held()?;
    let text = held
        .authoring
        .place(
            held.graph,
            Kind::Literal(DataType::Text),
            Position::new(9, 9),
        )
        .map_err(failed)?
        .ok_or("nothing was placed")?;
    let asked = |node: NodeId, against| Trigger {
        condition: Some(Condition {
            value: Watched::Output {
                node: node.number(),
                pin: Pin::Value,
            },
            compare: Compare::Equal,
            against,
        }),
        ..Trigger::default()
    };
    // Text is not read, and a whole number is not compared with a decimal.
    let refused = Err(GraphError::InvalidBreakpoint);
    assert_eq!(held.set(asked(text, Constant::Integer(1))), refused);
    let decimal = Constant::Float(Float::ONE);
    assert_eq!(held.set(asked(held.number, decimal)), refused);
    let mut ordered = asked(held.number, Constant::Boolean(true));
    ordered.condition = ordered.condition.map(|condition| Condition {
        compare: Compare::Less,
        ..condition
    });
    assert_eq!(held.set(ordered), refused);
    let never = Trigger {
        hits: Some(Hits::From(0)),
        ..Trigger::default()
    };
    assert_eq!(held.set(never), refused);
    // Only a node with a breakpoint has one to speak of.
    let edit = Edit::Trigger(held.number, Box::new(held.everything()));
    assert_eq!(held.edit(edit), Err(GraphError::InvalidBreakpoint));
    assert_eq!(held.trigger(held.print)?, Trigger::default());
    Ok(())
}

#[test]
fn a_condition_reads_a_local_of_the_function_the_node_is_in() -> Outcome {
    let mut held = held()?;
    let plan = held.authoring.plan(&Refactor::CreateFunction);
    let plan = plan.map_err(|_| "no function")?;
    let made = held.authoring.commit(plan).map_err(|_| "not committed")?;
    let function = made.symbol.ok_or("no function")?;
    let body = made.graph.ok_or("no body")?;
    let plan = held.authoring.plan(&Refactor::CreateVariable {
        scope: Scope::Local(function),
        ty: DataType::Integer,
    });
    let plan = plan.map_err(|_| "no local")?;
    let made = held.authoring.commit(plan).map_err(|_| "not committed")?;
    let local = made.symbol.ok_or("no local")?;
    let asked = Trigger {
        condition: Some(Condition {
            value: Watched::Variable(local),
            compare: Compare::Equal,
            against: Constant::Integer(1),
        }),
        ..Trigger::default()
    };
    // The graph that is not the function's does not hold it.
    let refused = Err(GraphError::InvalidBreakpoint);
    assert_eq!(held.set(asked.clone()), refused);
    held.graph = body;
    let placed = held
        .authoring
        .place(body, Kind::Print, Position::new(400, 0));
    held.print = placed.map_err(failed)?.ok_or("nothing was placed")?;
    held.mark(held.print)?;
    held.set(asked.clone()).map_err(failed)?;
    let data = held.authoring.snapshot().map_err(failed)?;
    let text = encode(&data).map_err(|_| "it was not written")?;
    assert!(text.contains(" when variable "), "{text}");
    assert_eq!(decode(&text), Ok(data));
    Ok(())
}

#[test]
fn it_is_saved_with_the_document_and_read_back() -> Outcome {
    let mut held = held()?;
    let asked = Trigger {
        off: true,
        ..held.everything()
    };
    held.set(asked.clone()).map_err(failed)?;
    let data = held.authoring.snapshot().map_err(failed)?;
    let text = encode(&data).map_err(|_| "it was not written")?;
    assert!(
        text.contains(" breakpoint off when output 0 value >= integer -3 hits every 4 log "),
        "{text}"
    );
    let read = decode(&text);
    assert_eq!(read, Ok(data.clone()), "{text}");
    // Said of a node without a breakpoint it is not a document.
    let wrong = text.replace(" breakpoint off", " off");
    assert!(decode(&wrong).is_err());
    let reopened = Authoring::restore(&data).map_err(|_| "it was not opened")?;
    let session = reopened.session(held.graph).ok_or("no graph")?;
    let node = session.graph().node(held.print).ok_or("no node")?;
    assert_eq!(node.trigger(), &asked);
    Ok(())
}

#[test]
fn a_copy_does_not_read_the_nodes_of_the_original_and_is_turned_off() -> Outcome {
    let mut held = held()?;
    let asked = held.everything();
    held.set(asked).map_err(failed)?;
    let session = held.authoring.session(held.graph).ok_or("no graph")?;
    let fragment = Fragment::capture(session.graph(), &[held.print]).map_err(failed)?;
    let pasted = held
        .authoring
        .paste(
            held.graph,
            DocumentId::new(5),
            &fragment,
            Position::new(0, 500),
        )
        .map_err(failed)?;
    let copy = *pasted.first().ok_or("nothing was pasted")?;
    let kept = held.trigger(copy)?;
    assert!(kept.off && kept.condition.is_none());
    assert_eq!(kept.hits, Some(Hits::Every(4)));
    assert!(kept.log.is_some_and(|log| log.values.is_empty()));
    Ok(())
}

#[test]
fn a_condition_and_a_hit_count_answer_as_they_say() {
    let asked = |compare, against| Condition {
        value: Watched::Variable(visual::graph::SymbolId::new(1)),
        compare,
        against,
    };
    let five = Constant::Integer(5);
    assert_eq!(
        asked(Compare::Less, five).holds(Constant::Integer(4)),
        Some(true)
    );
    assert_eq!(
        asked(Compare::AtMost, five).holds(Constant::Integer(6)),
        Some(false)
    );
    assert_eq!(
        asked(Compare::Equal, five).holds(Constant::Boolean(true)),
        None
    );
    let text = |ty, held| Constant::parse(ty, held);
    assert_eq!(
        text(DataType::Boolean, "true"),
        Some(Constant::Boolean(true))
    );
    assert_eq!(text(DataType::Float, "nan"), None);
    assert_eq!(text(DataType::Text, "a"), None);
    let counted = |hits: Hits| (1..=6).filter(|n| hits.admits(*n)).collect::<Vec<u64>>();
    assert_eq!(counted(Hits::Exactly(2)), [2]);
    assert_eq!(counted(Hits::From(5)), [5, 6]);
    assert_eq!(counted(Hits::Every(3)), [3, 6]);
    let value = Literal::Integer(0);
    assert_eq!(value.data_type(), DataType::Integer);
}
