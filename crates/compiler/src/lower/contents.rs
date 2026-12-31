//! Reading tables, and playing and reading timelines.

use super::consts::{constant, unfound};
use super::doc::Doc;
use super::frames::FrameId;
use super::function::{At, Builder, Start};
use super::natives::Natives;
use crate::aid::Aid;
use crate::input::Input;
use crate::ir::{Atom, Declared, Moment, Program, Stmt, Table, Term, Timeline, Ty};
use crate::origin::{Origin, SiteId, Sites};
use crate::refusal::{Reason, Refusal, Unsupported};
use std::collections::BTreeSet;
use visual::graph::{Graph, Literal, Node, NodeId, Pin, SymbolId};
use visual::semantic::{Class, Command, FINISHED, FOUND, TrackSort, UPDATED};

const UNKNOWN: Refusal = Refusal::internal("a table or a timeline that is gone");

/// What begins at `node` of a timeline, each with the output it leaves by:
/// only the outputs something is connected to.
pub(super) fn moments(doc: &Doc<'_>, node: &Node, graph: &Graph) -> Vec<Start> {
    let held = node.kind().symbol();
    let held = held.and_then(|id| doc.symbols().content(id)?.timeline());
    let moment = |pin| match pin {
        UPDATED => Some(Moment::Updated),
        FINISHED => Some(Moment::Finished),
        _ => {
            let track = held.and_then(|held| held.track_at(pin));
            let track = track.filter(|track| track.sort == TrackSort::Event);
            track.map(|track| Moment::Event(track.id))
        }
    };
    let links = graph.edges().filter(|link| link.from.node == node.id());
    let mut pins: Vec<Pin> = links.map(|link| link.from.pin).collect();
    pins.sort_unstable();
    pins.dedup();
    let starts = pins.into_iter();
    let starts = starts.filter_map(|pin| Some(Start::Moment(node.id(), pin, moment(pin)?, 0)));
    starts.collect()
}

/// The timelines `declared` gives its objects.
pub(super) fn timelines(
    (doc, declared): (&Doc<'_>, &Class),
    sites: &mut Sites,
) -> Result<Vec<Timeline>, Refusal> {
    let mut found = Vec::new();
    let symbols = doc.symbols();
    for content in &symbols.contents {
        let Some(held) = content.timeline().filter(|held| held.owner == declared.id) else {
            continue;
        };
        let origin = Origin::declaration(doc.authoring.id(), content.id);
        // Only a node has a step of its own.
        if !symbols.engine_lineage(declared.id).contains(&"Node") {
            let why = Reason::Unsupported(Unsupported::TimelineOutsideNode);
            return Err(Refusal::at(why, origin));
        }
        found.push(Timeline {
            id: doc.qual(content.id),
            held: held.clone(),
            site: sites.intern(origin),
        });
    }
    Ok(found)
}

impl Builder<'_, '_> {
    /// The row of a table that has the name, and whether there is one.
    pub(super) fn row(
        &mut self,
        (frame, node): (FrameId, NodeId),
        table: SymbolId,
        out: Pin,
        site: SiteId,
    ) -> Result<Atom, Refusal> {
        let name = self.demand(frame, node, Pin::Value)?;
        let symbols = self.doc.symbols();
        let held = symbols.content(table).and_then(|held| held.table());
        let of = self.doc.qual(held.ok_or(UNKNOWN)?.of);
        let (found, value) = (self.temp(Ty::Bool)?, self.temp(Ty::Struct(of))?);
        let key = |pin| (frame, node, pin);
        self.memo.insert(key(FOUND), Atom::Local(found));
        self.memo.insert(key(Pin::Result), Atom::Local(value));
        self.show(frame, node, FOUND, found)?;
        self.show(frame, node, Pin::Result, value)?;
        self.emit(Stmt::Serve {
            dsts: Vec::from([Some(found), Some(value)]),
            what: Aid::Row,
            class: Some(self.doc.qual(table)),
            args: Vec::from([name]),
            site,
        })?;
        Ok(Atom::Local(if out == FOUND { found } else { value }))
    }

    /// The names of the rows, in their order.
    pub(super) fn rows(&mut self, table: SymbolId, site: SiteId) -> Result<Atom, Refusal> {
        let names = self.temp(Ty::List(Box::new(Ty::Text)))?;
        self.emit(Stmt::Serve {
            dsts: Vec::from([Some(names)]),
            what: Aid::Rows,
            class: Some(self.doc.qual(table)),
            args: Vec::new(),
            site,
        })?;
        Ok(Atom::Local(names))
    }

    /// The object whose timelines the body sees.
    fn player(&self) -> Result<Atom, Refusal> {
        let local = self.receiver_local.map(Atom::Local);
        local.ok_or(Refusal::internal("a timeline without an object"))
    }

    /// What a track is at now, or how far the timeline is.
    pub(super) fn sample(
        &mut self,
        timeline: SymbolId,
        out: Pin,
        site: SiteId,
    ) -> Result<Atom, Refusal> {
        let symbols = self.doc.symbols();
        let held = symbols.content(timeline).and_then(|held| held.timeline());
        let held = held.ok_or(UNKNOWN)?;
        let what = match held.track_at(out) {
            Some(track) => Aid::Sample(track.sort, track.id),
            None if out == Pin::Value => Aid::Time,
            None => return Err(UNKNOWN),
        };
        let gives = what.gives().into_iter().next().flatten();
        let value = self.temp(gives.ok_or(UNKNOWN)?)?;
        let args = Vec::from([self.player()?]);
        self.emit(Stmt::Serve {
            dsts: Vec::from([Some(value)]),
            what,
            class: Some(self.doc.qual(timeline)),
            args,
            site,
        })?;
        Ok(Atom::Local(value))
    }

    /// Tell a timeline what to do. What it does then begins by itself.
    pub(super) fn steer(
        &mut self,
        at: At,
        timeline: SymbolId,
        site: SiteId,
    ) -> Result<Term, Refusal> {
        let pin = at.entry.ok_or(UNKNOWN)?;
        let Some(command) = Command::of(pin) else {
            // An output is entered where what happens in the timeline begins.
            return self.begin(at, pin, site);
        };
        let mut args = Vec::from([self.player()?]);
        if let Some(pin) = command.takes() {
            args.push(self.demand(at.frame, at.node, pin)?);
        }
        self.emit(Stmt::Serve {
            dsts: Vec::new(),
            what: Aid::Steer(command),
            class: Some(self.doc.qual(timeline)),
            args,
            site,
        })?;
        Ok(Term::Goto(self.finish()?))
    }
}

/// Every table of the documents, for the handwritten Rust of the game. One
/// that cannot be written stops only a game that has such modules.
pub(super) fn declared(input: &Input<'_>, natives: &Natives, program: &mut Program) {
    for document in input.documents() {
        let doc = Doc::new(document, natives);
        for content in &doc.symbols().contents {
            let Some(held) = content.table().filter(|held| held.source.is_here()) else {
                continue;
            };
            let rows = held.rows.iter();
            let rows = rows.map(|row| Ok((String::from(&*row.name), constant(&doc, &row.value)?)));
            match rows.collect::<Result<Vec<_>, Refusal>>() {
                Ok(rows) => program.declared.push(Declared {
                    name: String::from(&*content.name),
                    of: doc.qual(held.of),
                    rows,
                    origin: Origin::declaration(doc.authoring.id(), content.id),
                }),
                Err(refusal) => {
                    let why = ["table '", &content.name, "': ", &refusal.to_string()].concat();
                    program.unreadable.get_or_insert(why);
                }
            }
        }
    }
}

/// The tables some node reads, with their rows.
pub(super) fn gather(
    input: &Input<'_>,
    natives: &Natives,
    program: &mut Program,
) -> Result<(), Refusal> {
    let mut wanted = BTreeSet::new();
    let blocks = program.functions.iter().flat_map(|held| &held.blocks);
    for stmt in blocks.flat_map(|block| &block.stmts) {
        if let Stmt::Serve {
            what: Aid::Row | Aid::Rows,
            class: Some(of),
            ..
        } = stmt
        {
            wanted.insert(*of);
        }
    }
    for id in wanted {
        let mut documents = input.documents();
        let document = documents.find(|held| held.id().number() == id.document);
        let doc = Doc::new(document.ok_or(UNKNOWN)?, natives);
        let content = doc.symbols().content(id.id).ok_or(UNKNOWN)?;
        let held = content.table().ok_or(UNKNOWN)?;
        let empty = Literal::Record {
            of: held.of,
            fields: Box::default(),
        };
        let start = unfound(&doc, &empty);
        if !doc.symbols().is_complete(&start) {
            let origin = Origin::declaration(doc.authoring.id(), id.id);
            let why = Reason::Unsupported(Unsupported::ValuelessConstant);
            return Err(Refusal::at(why, origin));
        }
        let mut rows = Vec::new();
        for row in &held.rows {
            rows.push((String::from(&*row.name), constant(&doc, &row.value)?));
        }
        program.tables.push(Table {
            id,
            of: doc.qual(held.of),
            rows,
            start: constant(&doc, &start)?,
        });
    }
    Ok(())
}
