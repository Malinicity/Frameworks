//! What a Debug run records: waits, costs and what changed since the build.

use super::super::sites::Sites;
use super::super::traced::Traced;
use super::super::{DebugView, Msg, Scope, Standing};
use crate::storage::tests::Scratch;
use crate::studio::build::{Documents, Target};
use crate::studio::draft::{Draft, Made};
use crate::studio::menu::Command;
use crate::studio::{DockTab, Studio};
use compiler::{Input, Origin, compile};
use debugger::{Cost, FunctionCost, NodeCost, Profile, WaitEvent, WaitKind, Waiting};
use std::path::Path;
use std::sync::Arc;
use visual::authoring::Refactor;
use visual::document::GraphId;
use visual::graph::{Edit, Kind, NodeId, Pin, Position};

struct Held {
    studio: Studio,
    graph: GraphId,
    delay: NodeId,
    print: NodeId,
    generated: Arc<compiler::Generated>,
}

/// A handler that prints, waits and prints again, compiled and open in an
/// editor as the document a run was built from.
fn held() -> Made<Held> {
    let mut draft = Draft::new(9)?;
    let class = draft.commit(&Refactor::CreateClass)?;
    let class = class.symbol.ok_or("no class")?;
    let owner = Some(class);
    let signal = draft.commit(&Refactor::CreateSignal { owner })?;
    let signal = signal.symbol.ok_or("no signal")?;
    let (id, graph, _) = draft.function("stage")?;
    draft.commit(&Refactor::SetOwner { id, owner })?;
    let handler = draft.place(graph, Kind::Handler(signal))?;
    let print = draft.place(graph, Kind::Print)?;
    let delay = draft.place(graph, Kind::Delay)?;
    let after = draft.place(graph, Kind::Print)?;
    draft.connect(graph, (handler, Pin::Next), (print, Pin::Enter))?;
    draft.connect(graph, (print, Pin::Next), (delay, Pin::Enter))?;
    draft.connect(graph, (delay, Pin::Completed), (after, Pin::Enter))?;
    let generated = Arc::new(compile(&Input::capture(&draft.authoring, |_| None)?)?);
    let mut studio = Studio::new().map_err(|error| error.message())?;
    let data = draft.authoring.snapshot();
    let data = data.map_err(|_| "it did not save")?;
    studio
        .workspace
        .adopt(&data, String::from("waits"), None)
        .map_err(|_| "it was not opened")?;
    studio.run.sites = Arc::new(Sites::new(&generated, Path::new(r"C:\Work\crate")));
    studio.run.generated = Some(Arc::clone(&generated));
    let keys: Vec<u64> = studio
        .workspace
        .documents()
        .iter()
        .map(|held| held.key())
        .collect();
    studio
        .run
        .since
        .capture(&studio.workspace, keys.into_iter(), std::iter::empty());
    studio.run.traced = Traced::new(7, true);
    Ok(Held {
        studio,
        graph,
        delay,
        print,
        generated,
    })
}

impl Held {
    fn site(&self, node: NodeId) -> Made<u32> {
        let mut sites = self.generated.map.sites.iter();
        let found = sites.find(|(_, origin)| {
            matches!(origin, Origin::Node { node: held, pin: None, .. } if *held == node)
        });
        Ok(found.ok_or("the node has no site")?.0.number())
    }

    fn entry_site(&self) -> Made<u32> {
        let mut sites = self.generated.map.sites.iter();
        let found = sites.find(|(_, origin)| matches!(origin, Origin::Node { .. }));
        Ok(found.ok_or("no node site")?.0.number())
    }

    fn selected(&self) -> Option<NodeId> {
        self.studio.selected()
    }
}

fn event(number: u64, kind: WaitKind, site: u32, token: u64, cause: u64) -> WaitEvent {
    WaitEvent {
        number,
        kind,
        site,
        instance: 4,
        token,
        cause,
        at_ns: number * 1_000_000,
    }
}

fn cost(calls: u64, total_ns: u64) -> Cost {
    Cost {
        calls,
        total_ns,
        max_ns: total_ns,
        // Every run was timed, and took under a nanosecond as far as buckets
        // go.
        buckets: vec![calls],
        ..Cost::default()
    }
}

#[test]
fn a_step_over_a_wait_is_told_where_its_continuation_goes_on() -> Made<()> {
    let held = held()?;
    let links = held.studio.run.sites.links();
    let [link] = links.as_slice() else {
        return Err("one wait has one link".into());
    };
    assert_eq!(link.site, held.site(held.delay)?);
    assert!(link.wait.file.ends_with("functions.rs"), "{link:?}");
    assert!(link.wait.file.starts_with(r"C:\Work\crate"), "{link:?}");
    assert_ne!(link.wait.line, link.resume.line);
    Ok(())
}

#[test]
fn the_trace_keeps_causality_counts_what_was_dropped_and_leads_to_the_node() -> Made<()> {
    let mut held = held()?;
    let site = held.site(held.delay)?;
    let mut found = Waiting {
        events: vec![
            event(0, WaitKind::Armed, site, 1, 0),
            event(1, WaitKind::Resumed, site, 1, 0),
            event(2, WaitKind::Armed, site, 2, 1),
            event(3, WaitKind::Cancelled, site, 2, 1),
        ],
        dropped: 3,
    };
    assert!(held.studio.run.traced.feed.waited(&mut found));
    assert!(found.events.is_empty() && found.dropped == 0, "taken whole");
    drop(held.studio.run_message(Msg::Traced(7)));
    let traced = &held.studio.run.traced;
    assert_eq!((traced.events.len(), traced.dropped), (4, 3));
    assert_eq!(traced.site_of(1), Some(site));
    assert_eq!(traced.site_of(9), None);

    drop(held.studio.run_message(Msg::Follow(1)));
    assert_eq!(held.studio.run.traced.chosen, Some(1));
    assert_eq!(held.selected(), Some(held.delay));

    // A notice of an earlier run takes nothing.
    let mut late = Waiting {
        events: vec![event(4, WaitKind::Finished, site, 2, 1)],
        dropped: 0,
    };
    assert!(held.studio.run.traced.feed.waited(&mut late));
    drop(held.studio.run_message(Msg::Traced(6)));
    assert_eq!(held.studio.run.traced.events.len(), 4);
    Ok(())
}

#[test]
fn the_trace_is_bounded_and_what_leaves_it_is_counted() -> Made<()> {
    let mut held = held()?;
    let site = held.site(held.delay)?;
    let many = u64::try_from(super::super::traced::KEPT)? + 5;
    let mut found = Waiting {
        events: (0..many)
            .map(|at| event(at, WaitKind::Armed, site, at + 1, 0))
            .collect(),
        dropped: 0,
    };
    assert!(held.studio.run.traced.feed.waited(&mut found));
    drop(held.studio.run_message(Msg::Traced(7)));
    let traced = &held.studio.run.traced;
    assert_eq!(traced.events.len(), super::super::traced::KEPT);
    assert_eq!(traced.dropped, 5);
    // What is no longer listed leads nowhere.
    assert_eq!(traced.site_of(1), None);
    assert_eq!(traced.site_of(many), Some(site));
    Ok(())
}

#[test]
fn the_profile_is_told_per_node_function_and_graph_and_outlives_the_run() -> Made<()> {
    let mut held = held()?;
    let (print, delay) = (held.site(held.print)?, held.site(held.delay)?);
    let entry = held.entry_site()?;
    let profile = Profile {
        probe_ns: 20,
        probes: 10,
        lost: 2,
        held: 1,
        nodes: vec![
            NodeCost {
                site: print,
                cost: cost(1, 100),
            },
            NodeCost {
                site: delay,
                cost: cost(2, 900),
            },
        ],
        functions: vec![
            FunctionCost {
                number: 0,
                site: 0,
                entry,
                cost: cost(1, 1000),
            },
            FunctionCost {
                number: 1,
                site: 0,
                entry: print,
                cost: cost(1, 500),
            },
        ],
    };
    held.studio.run.standing = Standing::Running;
    held.studio.run.traced.feed.costed(profile);
    // The game ends before the notice of its last look arrives.
    held.studio.run.end();
    let traced = &held.studio.run.traced;
    let totals = |scope| -> Vec<(u64, u64)> {
        let rows = traced.rows(scope).iter();
        rows.map(|row| (row.cost.calls, row.cost.total_ns))
            .collect()
    };
    assert_eq!(totals(Scope::Nodes), [(2, 900), (1, 100)]);
    assert_eq!(totals(Scope::Functions), [(1, 1000), (1, 500)]);
    assert_eq!(totals(Scope::Graphs), [(2, 1500)]);
    // The functions of one class, whatever graph each is written in.
    assert_eq!(totals(Scope::Classes), [(2, 1500)]);
    let classes = traced.rows(Scope::Classes).iter();
    let classes: Vec<_> = classes.filter_map(|row| row.class.clone()).collect();
    assert_eq!(classes, [(String::from("Class"), 9)]);
    let first = traced.rows(Scope::Nodes).first();
    let node = first.and_then(|row| row.target);
    assert_eq!(
        node,
        Some(Target::Node {
            document: 9,
            graph: held.graph,
            node: held.delay
        })
    );

    let scratch = Scratch::named("profile-export")?;
    let file = scratch.path().join("profile.csv");
    held.studio.write_profile(&file);
    let text = std::fs::read_to_string(&file)?;
    assert!(text.starts_with("scope,site,entry,name,calls"), "{text}");
    assert!(
        text.contains(",rust_allocations,rust_allocated_bytes\n"),
        "{text}"
    );
    assert!(text.contains(",2,900,0,0,0,900,0,0\n"), "{text}");
    assert!(
        text.contains(",Await Timer · Class.stage · waits,"),
        "{text}"
    );
    assert!(text.contains("\nclass,,,Class · waits,2,1500,"), "{text}");
    assert!(text.contains("\nheld,,,,1,"), "{text}");
    assert!(
        text.contains("sampling,,,,10,200,20,20,20,20,,\n"),
        "{text}"
    );
    // An export is written over; a file of something else is not.
    held.studio.write_profile(&file);
    assert_eq!(held.studio.status, "Profile exported");
    std::fs::write(&file, "kept")?;
    held.studio.write_profile(&file);
    assert_eq!(std::fs::read_to_string(&file)?, "kept");
    Ok(())
}

#[test]
fn what_the_build_read_names_a_document_that_is_not_open_and_what_was_deleted() -> Made<()> {
    let mut held = held()?;
    let (graph, delay) = (held.graph, held.delay);
    let node = Some(Target::Node {
        document: 9,
        graph,
        node: delay,
    });
    let whole = Some(Target::Graph {
        document: 9,
        graph,
        at: None,
    });
    let open = held.studio.workspace.documents().iter();
    let mut open = open.filter(|open| open.id().number() == 9);
    let document = open.next().ok_or("not open")?;
    let key = document.key();
    let data = document.authoring().snapshot();
    let data = data.map_err(|_| "it did not save")?;
    let built = Documents::unopened(r"art\waits.fwdoc", &data).ok_or("not read")?;

    let mut closed = Studio::new().map_err(|error| error.message())?;
    closed.run.documents = built.clone();
    assert_eq!(
        closed.recorded_name(node),
        "Await Timer · Class.stage · waits"
    );
    assert_eq!(closed.recorded_name(whole), "Class.stage · waits");
    assert_eq!(closed.class_name("Class", 9), "Class · waits");
    assert_eq!(
        closed.node_title(node.ok_or("no node")?),
        Some("Await Timer")
    );

    held.studio.run.documents = built;
    held.studio.workspace.activate(key);
    drop(held.studio.goto(node.ok_or("no node")?));
    let revision = held.studio.session().revision();
    held.studio.commit(revision, Edit::Delete(delay));
    drop(held.studio.settle());
    assert_eq!(
        held.studio.recorded_name(node),
        "Await Timer · Class.stage · waits · removed"
    );
    Ok(())
}

#[test]
fn only_the_nodes_edited_since_the_build_are_stale() -> Made<()> {
    let mut held = held()?;
    let (graph, print, delay) = (held.graph, held.print, held.delay);
    let at = |node| Target::Node {
        document: 9,
        graph,
        node,
    };
    let edit = |studio: &mut Studio, edit: Edit| {
        let revision = studio.session().revision();
        studio.commit(revision, edit);
        drop(studio.settle());
    };
    let key = held
        .studio
        .workspace
        .documents()
        .iter()
        .find(|open| open.id().number() == 9)
        .map(|open| open.key())
        .ok_or("not open")?;
    held.studio.workspace.activate(key);
    drop(held.studio.goto(at(delay)));
    held.studio.run.standing = Standing::Running;

    edit(&mut held.studio, Edit::Move(print, Position::new(5, 900)));
    let node = held.studio.session().graph().node(print).ok_or("gone")?;
    let mut marked = node.properties();
    marked.breakpoint = true;
    edit(&mut held.studio, Edit::Properties(print, marked));
    assert!(!held.studio.run.since.stale(at(print)));
    assert!(held.studio.flags().is_empty());

    marked.enabled = false;
    edit(&mut held.studio, Edit::Properties(print, marked));
    assert!(held.studio.run.since.stale(at(print)));
    assert!(!held.studio.run.since.stale(at(delay)));
    let flagged: Vec<_> = held.studio.flags().iter().map(|flag| flag.node).collect();
    assert_eq!(flagged, [print]);

    drop(held.studio.update(crate::studio::Message::Undo));
    drop(held.studio.settle());
    assert!(!held.studio.run.since.stale(at(print)));
    assert!(held.studio.flags().is_empty());
    Ok(())
}

#[test]
fn the_ability_systems_are_asked_for_only_while_they_are_shown() -> Made<()> {
    let mut held = held()?;
    let studio = &mut held.studio;
    drop(studio.settle());
    assert_eq!(studio.run.traced.feed.asked.asked(), (false, 0));
    let run = |studio: &mut Studio, message| {
        drop(studio.update(crate::studio::Message::Run(message)));
        drop(studio.settle());
        studio.run.traced.feed.asked.asked()
    };
    assert_eq!(run(studio, Msg::View(DebugView::Abilities)), (true, 0));
    let _ = studio.debugger_view();
    // The selected instance is followed, unless a system is chosen.
    assert_eq!(run(studio, Msg::Instance(Some(5))), (true, 5));
    assert_eq!(run(studio, Msg::Inspect(Some(9))), (true, 9));

    let mut found = debugger::Inspection::default();
    found.shown = 9;
    found.systems.push(debugger::AbilitySystem {
        node: 9,
        name: String::from("Hero"),
    });
    studio.run.traced.feed.inspected(found.clone());
    drop(studio.run_message(Msg::Traced(7)));
    assert_eq!(studio.run.traced.inspection, Some(found));
    let _ = studio.debugger_view();

    assert!(!run(studio, Msg::View(DebugView::Execution)).0);
    assert!(run(studio, Msg::View(DebugView::Abilities)).0);
    studio.dock = DockTab::Output;
    drop(studio.settle());
    assert!(!studio.run.traced.feed.asked.asked().0, "another tab is up");
    Ok(())
}

#[test]
fn the_profiler_and_the_trace_open_from_their_commands() -> Made<()> {
    let mut held = held()?;
    for view in [DebugView::Profiler, DebugView::Trace, DebugView::Execution] {
        held.studio.dock = DockTab::Output;
        held.studio.diagnostics = false;
        let message = Command::Debugger(view).message(&held.studio);
        drop(held.studio.update(message.ok_or("it does nothing")?));
        assert_eq!(held.studio.dock, DockTab::Debugger);
        assert!(held.studio.diagnostics);
        assert_eq!(held.studio.run.view, view);
        // What it shows is drawn with nothing recorded and with something.
        let _ = held.studio.debugger_view();
    }
    Ok(())
}
