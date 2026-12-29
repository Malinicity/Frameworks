//! What a document keeps of the engine, and nodes over it.

use crate::engine::{self, VECTOR, catalog, entry, method, offered, pin, plain};
use crate::merging::version;
use crate::support::{Fixture, Made, Outcome};
use visual::authoring::{Authoring, Code, Drift, Refactor, Usage, Use};
use visual::catalog::{Catalog, Dragged, Form, Found, Index, Type, Wanted, read, write};
use visual::document::{DocumentData, DocumentId, MergeError, Proposal, Reason, Subject};
use visual::graph::{
    Builtin, DataType, Float, Kind, Literal, NodeId, Pin, Position, Session, SymbolId,
};
use visual::semantic::{Holding, NativeSort, Purity, Scope};

fn known() -> Made<Catalog> {
    Ok(catalog().ok_or("the engine is not well formed")?)
}

struct Placed {
    member: SymbolId,
    node: NodeId,
}

impl Fixture {
    fn use_native(&mut self, owner: &str, name: &str, usage: Usage) -> Made<Placed> {
        let wanted = Use {
            offer: offered(&known()?, owner, name)?,
            usage,
            graph: self.main,
            position: Position::new(0, 0),
            wire: None,
        };
        let outcome = self.plan_commit(&Refactor::Use(Box::new(wanted)))?;
        Ok(Placed {
            member: outcome.symbol.ok_or("nothing was taken")?,
            node: outcome.node.ok_or("nothing was placed")?,
        })
    }

    fn labels(&self, node: NodeId) -> Made<Vec<String>> {
        let session = self.authoring.session(self.main);
        let node = session
            .and_then(|s| s.graph().node(node))
            .ok_or("no node")?;
        let pins = node.inputs().iter().chain(node.outputs());
        Ok(pins.map(|pin| pin.label().to_string()).collect())
    }

    fn has(&self, code: Code) -> bool {
        self.authoring.diagnostics().iter().any(|d| d.code == code)
    }
}

#[test]
fn a_chosen_member_is_kept_and_placed_in_one_step() -> Outcome {
    let mut fixture = Fixture::new()?;
    let placed = fixture.use_native("CharacterBody2D", "move_and_slide", Usage::Call)?;
    assert_eq!(fixture.nodes(), 1);
    assert_eq!(fixture.authoring.symbols().natives.len(), 1);
    assert_eq!(
        fixture.labels(placed.node)?,
        ["Exec", "Target", "Exec", "result"]
    );
    fixture.undo()?;
    assert_eq!(fixture.nodes(), 0);
    assert!(fixture.authoring.symbols().natives.is_empty());
    fixture.redo()?;
    assert_eq!(fixture.nodes(), 1);
    assert_eq!(fixture.reopened()?, fixture.snapshot()?);
    Ok(())
}

#[test]
fn a_base_that_stops_being_a_class_while_a_class_came_to_inherit_it_is_asked_about() -> Outcome {
    let mut fixture = Fixture::new()?;
    fixture.use_native("CharacterBody2D", "move_and_slide", Usage::Call)?;
    let symbols = fixture.authoring.symbols();
    let engine = symbols.natives.first().ok_or("nothing was taken")?.id;
    let class = fixture.declare(&Refactor::CreateClass)?;
    let base = fixture.snapshot()?;
    let mut restated = base.clone();
    for held in &mut restated.symbols.natives {
        held.sort = NativeSort::Singleton;
    }
    let inherited = version(&base, |f| {
        f.plan_commit(&Refactor::Reparent {
            class,
            base: Some(engine),
        })?;
        Ok(())
    })?;
    for (local, external) in [(&restated, &inherited), (&inherited, &restated)] {
        let proposal = Proposal::new(&base, local, external).map_err(MergeError::message)?;
        let [conflict] = proposal.conflicts() else {
            return Err("expected the change to be asked about".into());
        };
        assert_eq!(conflict.subject, Subject::Declaration(engine));
        assert_eq!(conflict.reason, Reason::DeletedAndUsed);
    }
    Ok(())
}

#[test]
fn every_form_of_member_survives_being_written() -> Outcome {
    let mut fixture = Fixture::new()?;
    fixture.use_native("CharacterBody2D", "velocity", Usage::Set)?;
    fixture.use_native("CharacterBody2D", "add_child", Usage::Call)?;
    fixture.use_native("Node", "process_mode", Usage::Get)?;
    fixture.use_native("Input", "is_action_pressed", Usage::Call)?;
    fixture.use_native("Vector2", "length", Usage::Call)?;
    fixture.use_native("Vector2", "ONE", Usage::Get)?;
    fixture.use_native("@GlobalScope", "lerpf", Usage::Call)?;
    fixture.use_native("Object", "set_meta", Usage::Call)?;
    assert_eq!(fixture.reopened()?, fixture.snapshot()?);
    Ok(())
}

#[test]
fn what_the_engine_states_decides_the_pins() -> Outcome {
    let mut fixture = Fixture::new()?;
    let reading = fixture.use_native("Input", "is_action_pressed", Usage::Call)?;
    assert_eq!(fixture.labels(reading.node)?, ["action", "result"]);
    let symbols = fixture.authoring.symbols();
    assert_eq!(symbols.purity(reading.member), Some(Purity::Pure));
    let length = fixture.use_native("Vector2", "length", Usage::Call)?;
    assert_eq!(fixture.labels(length.node)?, ["Target", "result"]);
    let one = fixture.use_native("Vector2", "ONE", Usage::Get)?;
    fixture.connect((one.node, Pin::Value), (length.node, Pin::Target))?;
    Ok(())
}

#[test]
fn what_the_engine_has_a_value_for_need_not_be_given() -> Outcome {
    let mut fixture = Fixture::new()?;
    let added = fixture.use_native("Node", "add_child", Usage::Call)?;
    let symbols = fixture.authoring.symbols();
    let (_, shape) = symbols.shape(added.member).ok_or("not kept")?;
    let optional: Vec<bool> = shape.ports().map(|port| port.optional).collect();
    assert_eq!(optional, [false, true, true]);
    let ports: Vec<_> = shape.ports().collect();
    let last = ports.last().ok_or("no ports")?;
    assert!(matches!(last.port.default, Literal::Case { .. }));
    Ok(())
}

#[test]
fn a_member_the_binding_lacks_is_not_offered() -> Outcome {
    let catalog = known()?;
    let found = catalog.member("Node", "get_node", |_| true);
    let (owner, entry) = found.ok_or("it is still listed")?;
    assert!(catalog.offer(owner, entry).is_none());
    Ok(())
}

#[test]
fn a_class_knows_the_engine_classes_it_comes_from() -> Outcome {
    let catalog = known()?;
    let mut fixture = Fixture::new()?;
    let body = catalog.offer_class("CharacterBody2D").ok_or("no class")?;
    let body = fixture.declare(&Refactor::Take(Box::new(body)))?;
    let node = catalog.offer_class("Node").ok_or("no class")?;
    let node = fixture.declare(&Refactor::Take(Box::new(node)))?;
    let texture = catalog.offer_class("Texture2D").ok_or("no class")?;
    let texture = fixture.declare(&Refactor::Take(Box::new(texture)))?;
    let hero = fixture.declare(&Refactor::CreateClass)?;
    let symbols = fixture.authoring.symbols();
    assert!(symbols.inherits(hero, node), "a class is a node by default");
    assert!(symbols.inherits(body, node));
    assert!(!symbols.inherits(body, texture));
    assert_eq!(symbols.holding(texture), Holding::Counted);
    assert_eq!(symbols.holding(hero), Holding::Identity);
    let base = Some(texture);
    fixture.plan_commit(&Refactor::Reparent { class: hero, base })?;
    let symbols = fixture.authoring.symbols();
    assert_eq!(symbols.holding(hero), Holding::Counted);
    assert!(!symbols.inherits(hero, node));
    assert_eq!(fixture.reopened()?, fixture.snapshot()?);
    Ok(())
}

/// The engine after `velocity` became three numbers and `move_and_slide` took
/// a speed, or went away.
fn later(slides: bool) -> Made<Catalog> {
    let mut owners = engine::owners();
    for owner in owners.iter_mut().filter(|o| &*o.name == "CharacterBody2D") {
        owner.members.retain(|held| &*held.name != "move_and_slide");
        if slides {
            let speed = pin("speed", plain(DataType::Float));
            let changed = method(Vec::from([speed]), Some(plain(DataType::Integer)));
            let mut changed = entry("move_and_slide", changed);
            changed.revision = 2;
            owner.members.push(changed);
        }
    }
    Ok(Catalog::new("Engine 4.9", owners, engine::domains()).ok_or("not well formed")?)
}

#[test]
fn a_member_that_changed_is_reported_and_updated_by_identity() -> Outcome {
    let mut fixture = Fixture::new()?;
    let slide = fixture.use_native("CharacterBody2D", "move_and_slide", Usage::Call)?;
    let branch = fixture.place(Kind::Branch)?;
    fixture.connect((slide.node, Pin::Next), (branch, Pin::Enter))?;
    assert!(fixture.authoring.drifted(&known()?).is_empty());
    let gone = fixture.authoring.drifted(&later(false)?);
    assert_eq!(gone, [(slide.member, Drift::Gone)]);
    assert_eq!(fixture.links(), 1, "what is gone keeps its wires");
    let changed = fixture.authoring.drifted(&later(true)?);
    let [(id, Drift::Changed(offer))] = changed.as_slice() else {
        return Err("the change was not reported".into());
    };
    assert_eq!(*id, slide.member);
    let update = Refactor::UpdateNatives(Vec::from([(**offer).clone()]));
    fixture.plan_commit(&update)?;
    assert_eq!(fixture.links(), 1);
    assert_eq!(
        fixture.labels(slide.node)?,
        ["Exec", "speed", "Target", "Exec", "result"]
    );
    assert!(fixture.authoring.drifted(&later(true)?).is_empty());
    Ok(())
}

/// Whether a function changes nothing is not in its revision; a difference there is told too.
#[test]
fn a_function_that_stops_changing_nothing_is_reported_and_updated() -> Outcome {
    let mut fixture = Fixture::new()?;
    let slide = fixture.use_native("CharacterBody2D", "move_and_slide", Usage::Call)?;
    let mut owners = engine::owners();
    for owner in owners.iter_mut().filter(|o| &*o.name == "CharacterBody2D") {
        for member in &mut owner.members {
            if let Form::Method { reads, .. } = &mut member.form {
                *reads = !*reads;
            }
        }
    }
    let other = Catalog::new("Engine 4.8", owners, engine::domains()).ok_or("not well formed")?;
    let told = fixture.authoring.drifted(&other);
    let [(id, Drift::Changed(offer))] = told.as_slice() else {
        return Err("the difference was not reported".into());
    };
    assert_eq!(*id, slide.member);
    fixture.plan_commit(&Refactor::UpdateNatives(Vec::from([(**offer).clone()])))?;
    assert!(fixture.authoring.drifted(&other).is_empty());
    Ok(())
}

/// Execution goes on past calls that an update makes pure, as one step.
#[test]
fn updated_calls_that_become_pure_keep_their_chain_and_their_values() -> Outcome {
    let mut fixture = Fixture::new()?;
    let before = fixture.place(Kind::Branch)?;
    let first = fixture.use_native("CharacterBody2D", "move_and_slide", Usage::Call)?;
    let second = fixture.use_native("CharacterBody2D", "move_and_slide", Usage::Call)?;
    let after = fixture.place(Kind::Branch)?;
    fixture.connect((before, Pin::True), (first.node, Pin::Enter))?;
    fixture.connect((first.node, Pin::Next), (second.node, Pin::Enter))?;
    fixture.connect((second.node, Pin::Next), (after, Pin::Enter))?;
    let session = fixture.authoring.session(fixture.main);
    let node = session.and_then(|s| s.graph().node(first.node));
    let mut outputs = node.ok_or("no node")?.outputs().iter();
    let given = outputs.find(|spec| spec.label() == "result");
    let given = given.ok_or("no result")?.pin;
    fixture.connect((first.node, given), (after, Pin::Condition))?;
    let mut owners = engine::owners();
    for owner in owners.iter_mut().filter(|o| &*o.name == "CharacterBody2D") {
        for member in &mut owner.members {
            if let Form::Method { reads, .. } = &mut member.form {
                *reads = true;
            }
        }
    }
    let other = Catalog::new("Engine 4.8", owners, engine::domains()).ok_or("not well formed")?;
    let told = fixture.authoring.drifted(&other);
    let [(_, Drift::Changed(offer))] = told.as_slice() else {
        return Err("the difference was not reported".into());
    };
    fixture.plan_commit(&Refactor::UpdateNatives(Vec::from([(**offer).clone()])))?;
    for node in [first.node, second.node] {
        assert_eq!(fixture.labels(node)?, ["Target", "result"]);
    }
    let session = fixture.authoring.session(fixture.main);
    let graph = session.ok_or("no graph")?.graph();
    let mut links: Vec<_> = graph
        .edges()
        .map(|link| (link.from.node, link.from.pin, link.to.node, link.to.pin))
        .collect();
    links.sort_by_key(|(from, ..)| *from);
    assert_eq!(
        links,
        [
            (before, Pin::True, after, Pin::Enter),
            (first.node, given, after, Pin::Condition),
        ]
    );
    fixture.undo()?;
    assert_eq!(fixture.links(), 4);
    assert_eq!(
        fixture.labels(first.node)?,
        ["Exec", "Target", "Exec", "result"]
    );
    fixture.redo()?;
    assert_eq!(fixture.links(), 2);
    assert_eq!(fixture.reopened()?, fixture.snapshot()?);
    Ok(())
}

/// Every way into a call made pure goes on past it. One with nowhere to go, or
/// only back to where it left from, is let go; the reverse wires nothing.
#[test]
fn ways_into_calls_that_become_pure_go_on_or_are_let_go() -> Outcome {
    let mut fixture = Fixture::new()?;
    let fork = fixture.place(Kind::Branch)?;
    let after = fixture.place(Kind::Branch)?;
    let ends = fixture.place(Kind::Branch)?;
    let again = fixture.place(Kind::Branch)?;
    let mut calls = Vec::new();
    for _ in 0..3 {
        let call = fixture.use_native("CharacterBody2D", "move_and_slide", Usage::Call)?;
        calls.push(call.node);
    }
    let [shared, last, back] = calls[..] else {
        return Err("three calls".into());
    };
    fixture.connect((fork, Pin::True), (shared, Pin::Enter))?;
    fixture.connect((fork, Pin::False), (shared, Pin::Enter))?;
    fixture.connect((shared, Pin::Next), (after, Pin::Enter))?;
    fixture.connect((ends, Pin::True), (last, Pin::Enter))?;
    fixture.connect((again, Pin::True), (back, Pin::Enter))?;
    fixture.connect((back, Pin::Next), (again, Pin::Enter))?;
    let mut owners = engine::owners();
    for owner in owners.iter_mut().filter(|o| &*o.name == "CharacterBody2D") {
        for member in &mut owner.members {
            if let Form::Method { reads, .. } = &mut member.form {
                *reads = true;
            }
        }
    }
    let pure = Catalog::new("Engine 4.8", owners, engine::domains()).ok_or("not well formed")?;
    for (catalog, labels) in [
        (pure, &["Target", "result"][..]),
        (known()?, &["Exec", "Target", "Exec", "result"][..]),
    ] {
        let told = fixture.authoring.drifted(&catalog);
        let [(_, Drift::Changed(offer))] = told.as_slice() else {
            return Err("the difference was not reported".into());
        };
        fixture.plan_commit(&Refactor::UpdateNatives(Vec::from([(**offer).clone()])))?;
        assert_eq!(fixture.labels(shared)?, labels);
        let session = fixture.authoring.session(fixture.main);
        let graph = session.ok_or("no graph")?.graph();
        let links: Vec<_> = graph
            .edges()
            .map(|link| (link.from.node, link.from.pin, link.to.node))
            .collect();
        assert_eq!(links.len(), 2);
        assert!(links.contains(&(fork, Pin::True, after)));
        assert!(links.contains(&(fork, Pin::False, after)));
    }
    fixture.undo()?;
    fixture.undo()?;
    assert_eq!(fixture.links(), 6);
    Ok(())
}

#[test]
fn a_copy_means_the_same_in_another_document() -> Outcome {
    let mut from = Fixture::new()?;
    let one = from.use_native("Vector2", "ONE", Usage::Get)?;
    let set = from.use_native("CharacterBody2D", "velocity", Usage::Set)?;
    let child = from.use_native("Node", "add_child", Usage::Call)?;
    from.connect((one.node, Pin::Value), (set.node, Pin::Value))?;
    from.connect((set.node, Pin::Next), (child.node, Pin::Enter))?;
    let ids = [one.node, set.node, child.node];
    let copied = from.authoring.copy(from.main, &ids);
    let copied = copied.map_err(|error| error.message())?;
    let session = Session::new(256, 256).map_err(|error| error.message())?;
    let authoring = Authoring::new(DocumentId::new(99), [(Box::from("Main"), session)]);
    let mut to = Fixture {
        authoring: authoring.map_err(|error| error.message())?,
        main: from.main,
    };
    to.declare(&Refactor::CreateClass)?;
    to.use_native("Vector2", "ONE", Usage::Get)?;
    for copies in 1..=2 {
        let at = Position::new(400 * copies, 0);
        let pasted = to.authoring.paste_copied(to.main, &copied, at);
        assert_eq!(pasted.map_err(|error| error.message())?.len(), 3);
    }
    assert_eq!((to.nodes(), to.links()), (7, 4));
    let natives = &to.authoring.symbols().natives;
    let members = natives
        .iter()
        .map(|native| native.members.len())
        .sum::<usize>();
    assert_eq!((natives.len(), members), (3, 3), "each is kept once");
    assert_eq!(to.reopened()?, to.snapshot()?);
    to.undo()?;
    assert_eq!((to.nodes(), to.links()), (4, 2));
    Ok(())
}

#[test]
fn two_sides_that_use_the_same_class_agree_on_it() -> Outcome {
    let mut start = Fixture::new()?;
    start.use_native("Node", "ready", Usage::Emit)?;
    let base = start.snapshot()?;
    let side = |members: &[(&str, &str, Usage)]| -> Made<DocumentData> {
        let mut side = Fixture::new()?;
        let restored = Authoring::restore(&base);
        side.authoring = restored.map_err(|error| error.message())?;
        for (owner, name, usage) in members {
            side.use_native(owner, name, *usage)?;
        }
        side.snapshot()
    };
    let slide = ("CharacterBody2D", "move_and_slide", Usage::Call);
    let ours = side(&[
        ("Node", "process_mode", Usage::Get),
        ("Input", "is_action_pressed", Usage::Call),
        slide,
    ])?;
    let theirs = side(&[
        slide,
        ("CharacterBody2D", "velocity", Usage::Get),
        ("Node", "process_mode", Usage::Get),
        ("Node", "get_parent", Usage::Call),
    ])?;
    let proposal = Proposal::new(&base, &ours, &theirs).map_err(MergeError::message)?;
    assert!(proposal.conflicts().is_empty());
    let merged = proposal.resolve(&[]).map_err(MergeError::message)?;
    let names = |data: &DocumentData| -> Vec<(String, usize)> {
        let natives = data.symbols.natives.iter();
        let mut names: Vec<_> = natives
            .map(|native| (native.name.to_string(), native.members.len()))
            .collect();
        names.sort();
        names
    };
    let expected = [("CharacterBody2D", 2), ("Input", 1), ("Node", 3)];
    let expected = expected.map(|(name, count)| (String::from(name), count));
    assert_eq!(names(&merged), expected);
    let nodes = merged.graphs.first().map(|graph| graph.data.nodes.len());
    assert_eq!(nodes, Some(8));
    let restored = Authoring::restore(&merged).map_err(|error| error.message())?;
    assert!(restored.drifted(&known()?).is_empty());
    Ok(())
}

#[test]
fn a_node_is_connected_to_the_pin_it_was_asked_from() -> Outcome {
    let mut fixture = Fixture::new()?;
    let one = fixture.use_native("Vector2", "ONE", Usage::Get)?;
    let wanted = Use {
        offer: offered(&known()?, "CharacterBody2D", "velocity")?,
        usage: Usage::Set,
        graph: fixture.main,
        position: Position::new(0, 0),
        wire: Some((fixture.endpoint(one.node, Pin::Value), true)),
    };
    fixture.plan_commit(&Refactor::Use(Box::new(wanted)))?;
    assert_eq!(fixture.links(), 1);
    fixture.undo()?;
    assert_eq!((fixture.links(), fixture.nodes()), (0, 1));
    Ok(())
}

#[test]
fn the_engine_types_are_values_like_any_other() -> Outcome {
    let mut fixture = Fixture::new()?;
    for of in Builtin::ALL {
        let scope = Scope::Member;
        let ty = DataType::Builtin(of);
        let id = fixture.declare(&Refactor::CreateVariable { scope, ty })?;
        let variable = fixture.authoring.symbols().variable(id).ok_or("gone")?;
        let text = fixture.authoring.symbols().value_text(&variable.default);
        assert!(variable.default.brief() == text, "the same on its node");
        let read = fixture.authoring.symbols().parse_value(ty, &text);
        assert_eq!(read, Ok(variable.default.clone()), "{}", of.label());
    }
    let ty = VECTOR;
    let id = fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Member,
        ty,
    })?;
    let value = fixture.authoring.symbols().parse_value(ty, "(1.5, -2)");
    let value = value.map_err(|error| error.message())?;
    assert_eq!(value, engine::vector(1.5, -2.0));
    fixture.plan_commit(&Refactor::SetDefault { id, value })?;
    assert!(fixture.authoring.symbols().parse_value(ty, "(1)").is_err());
    let large = Float::new(1e300).ok_or("finite")?;
    assert!(!large.is_single());
    assert!(
        fixture
            .authoring
            .symbols()
            .parse_value(ty, "(1e300, 0)")
            .is_err()
    );
    assert_eq!(fixture.reopened()?, fixture.snapshot()?);
    assert!(!fixture.has(Code::MissingValue));
    Ok(())
}

#[test]
fn a_catalog_is_read_back_as_it_was_written_or_not_at_all() -> Outcome {
    let catalog = known()?;
    let text = write(&catalog);
    assert_eq!(read(&text), Ok(catalog.clone()));
    assert_eq!(text, write(&known()?), "two extractions are identical");
    for (cut, _) in text.trim_end().match_indices('\n') {
        let cut = text.get(..cut).ok_or("not a boundary")?;
        assert!(read(cut).is_err());
    }
    let altered = text.replacen("natural", "unnatural", 1);
    assert!(read(&altered).is_err());
    Ok(())
}

#[test]
fn a_search_puts_first_what_fits_the_pin() -> Outcome {
    let catalog = known()?;
    let index = Index::of(&catalog);
    let names = |wanted: &Wanted<'_>| -> Vec<String> {
        let found = index.search(&catalog, wanted).into_iter();
        let name = |found: Found<'_>| match found.entry {
            Some(entry) => entry.name.to_string(),
            None => found.owner.name.to_string(),
        };
        found.map(name).collect()
    };
    let typed = names(&Wanted {
        text: "move slide",
        ..Wanted::default()
    });
    assert_eq!(typed, ["move_and_slide"]);
    let class = names(&Wanted {
        text: "texture 2d",
        ..Wanted::default()
    });
    assert_eq!(class.first().map(String::as_str), Some("Texture2D"));
    let gives = names(&Wanted {
        pin: Some(Dragged::Object(&["Object"])),
        gives: true,
        ..Wanted::default()
    });
    assert_eq!(gives, ["get_parent", "get_node"], "a node is an object");
    let lineage = ["CharacterBody2D", "Node2D", "CanvasItem", "Node", "Object"];
    let body = names(&Wanted {
        pin: Some(Dragged::Object(&lineage)),
        ..Wanted::default()
    });
    assert_eq!(body.first().map(String::as_str), Some("move_and_slide"));
    assert!(!body.contains(&String::from("lerpf")));
    let vector = names(&Wanted {
        pin: Some(Dragged::Value(VECTOR)),
        ..Wanted::default()
    });
    assert_eq!(vector, ["ONE", "length", "velocity"]);
    let open = catalog
        .member("Object", "set_meta", |_| true)
        .ok_or("gone")?;
    assert!(open.1.form.slots().any(|slot| slot.ty == Type::Any));
    Ok(())
}

#[test]
fn a_class_typed_in_full_comes_before_the_members_of_what_is_written() -> Outcome {
    let catalog = known()?;
    let index = Index::of(&catalog);
    let lineage = ["Node2D", "CanvasItem", "Node"];
    let written = Wanted {
        text: "node",
        context: &lineage,
        ..Wanted::default()
    };
    let found = index.search(&catalog, &written);
    let first = found.first().ok_or("nothing")?;
    assert!(first.entry.is_none(), "the class, not a member of it");
    assert_eq!(&*first.owner.name, "Node");
    let classes = index.search(
        &catalog,
        &Wanted {
            classes: true,
            ..written
        },
    );
    assert!(!classes.is_empty());
    assert!(classes.iter().all(|held| held.entry.is_none()));
    Ok(())
}

#[test]
fn joined_catalogs_keep_the_enumerations_of_both() -> Outcome {
    let bare = Catalog::new("Engine 4.8", Vec::new(), Vec::new()).ok_or("not well formed")?;
    let joined = bare.joined(&known()?);
    assert_eq!(joined.domains(), known()?.domains());
    assert_eq!(joined.owners(), known()?.owners());
    Ok(())
}
