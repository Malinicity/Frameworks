use super::layers::Text;
use super::trace;
use super::{GraphView, Scene};
use crate::studio::GraphTab;
use crate::theme;
use iced::{Point, Rectangle, Size, Vector};
use std::cell::Cell;
use visual::graph::{
    Edit, Endpoint, FrameRect, GraphError, Kind, Node, NodeId, Pin, Position, Properties, Session,
};

fn view<'a>(session: &'a Session, selected: &'a [NodeId], zoom: &'a Cell<u16>) -> GraphView<'a> {
    GraphView {
        graph: session.graph(),
        tab: GraphTab::default(),
        zoom,
        snap: false,
        revision: session.revision(),
        selected,
        selected_frame: None,
        camera: Default::default(),
        minimap: true,
        popup_open: false,
        pointed: None,
        read_only: false,
        flags: Vec::new(),
        related: None,
        carried: false,
        values: Vec::new(),
        lit: None,
        symbols: None,
        declared: 0,
    }
}

fn sync(scene: &mut Scene, session: &Session, selected: &[NodeId]) -> Result<(), GraphError> {
    scene.sync(&view(session, selected, &Cell::new(100)))
}

fn add(session: &mut Session, kind: Kind, x: i32, y: i32) -> Result<NodeId, GraphError> {
    session
        .apply(session.revision(), Edit::Add(kind, Position::new(x, y)))?
        .ok_or(GraphError::MissingNode)
}

fn drawn(scene: &Scene, session: &Session) -> Vec<NodeId> {
    scene.order.nodes(session.graph()).map(Node::id).collect()
}

#[test]
fn stacked_nodes_and_wires_reappear_after_translation() -> Result<(), GraphError> {
    let mut session = Session::new(8, 16)?;
    let mut sources = Vec::new();
    for _ in 0..2 {
        let source = add(&mut session, Kind::Health, 0, 0)?;
        sources.push(source);
        let sink = add(&mut session, Kind::Subtract, 250, 0)?;
        session.apply(
            session.revision(),
            Edit::Connect(
                Endpoint {
                    node: source,
                    pin: Pin::Value,
                },
                Endpoint {
                    node: sink,
                    pin: Pin::Left,
                },
            ),
        )?;
    }
    let lower = sources.first().copied().ok_or(GraphError::MissingNode)?;
    let top = sources.last().copied().ok_or(GraphError::MissingNode)?;
    let mut scene = Scene::default();
    let mut check = |s: &Session, nodes, wires| -> Result<(), GraphError> {
        sync(&mut scene, s, &[])?;
        assert_eq!(scene.order.nodes(s.graph()).count(), nodes);
        assert_eq!(scene.order.wires(&scene.wires).count(), wires);
        assert_eq!(s.graph().nodes().count(), 4);
        assert_eq!(s.graph().edges().count(), 2);
        assert!(scene.order.nodes(s.graph()).any(|node| node.id() == top));
        assert!(!scene.order.is_selected(top, &[]));
        assert!(scene.order.is_selected(top, &[top]));
        assert_eq!(scene.order.is_selected(top, &[lower]), nodes == 2);
        Ok(())
    };
    check(&session, 2, 1)?;
    session.apply(session.revision(), Edit::Move(top, Position::new(20, 0)))?;
    check(&session, 3, 2)?;
    session.undo(session.revision())?;
    check(&session, 2, 1)?;
    session.apply(
        session.revision(),
        Edit::Rename(top, "Changed title with greater width".into()),
    )?;
    check(&session, 3, 2)?;
    Ok(())
}

#[test]
fn collapsed_stacks_keep_identities_through_group_edits_and_history() -> Result<(), GraphError> {
    let mut session = Session::new(32, 128)?;
    for _ in 0..6 {
        let source = add(&mut session, Kind::Health, 0, 0)?;
        let sink = add(&mut session, Kind::Subtract, 250, 0)?;
        let endpoint = |node, pin| Endpoint { node, pin };
        session.apply(
            session.revision(),
            Edit::Connect(endpoint(source, Pin::Value), endpoint(sink, Pin::Left)),
        )?;
    }
    let ids: Vec<_> = session.graph().nodes().map(Node::id).collect();
    let links: Vec<_> = session.graph().edges().collect();
    let mut scene = Scene::default();
    let mut shown = |s: &Session| -> Result<(Vec<NodeId>, usize), GraphError> {
        sync(&mut scene, s, &[])?;
        Ok((drawn(&scene, s), scene.order.wires(&scene.wires).count()))
    };
    let tops: Vec<_> = ids.iter().rev().take(2).rev().copied().collect();
    assert_eq!(shown(&session)?, (tops.clone(), 1));

    let moves = ids
        .iter()
        .map(|id| {
            let node = session.graph().node(*id).ok_or(GraphError::MissingNode)?;
            let p = node.position();
            Ok((*id, Position::new(p.x() + 40, p.y() + 60)))
        })
        .collect::<Result<Vec<_>, GraphError>>()?;
    session.move_nodes(session.revision(), moves)?;
    assert_eq!(shown(&session)?, (tops.clone(), 1));
    assert!(session.graph().edges().eq(links.iter().copied()));
    session.undo(session.revision())?;
    assert!(session.graph().nodes().all(|node| node.position().y() == 0));

    let top = *ids.last().ok_or(GraphError::MissingNode)?;
    session.apply(session.revision(), Edit::Delete(top))?;
    let (visible, _) = shown(&session)?;
    assert!(!visible.contains(&top));
    assert_eq!(session.graph().nodes().count(), ids.len() - 1);
    session.undo(session.revision())?;
    assert_eq!(shown(&session)?, (tops.clone(), 1));

    session.delete_nodes(session.revision(), &ids)?;
    assert_eq!(shown(&session)?, (Vec::new(), 0));
    session.undo(session.revision())?;
    assert_eq!(shown(&session)?, (tops, 1));
    assert!(
        session
            .graph()
            .nodes()
            .map(Node::id)
            .eq(ids.iter().copied())
    );
    assert!(session.graph().edges().eq(links.iter().copied()));
    Ok(())
}

#[test]
fn only_a_covering_silhouette_leaves_a_node_out() -> Result<(), GraphError> {
    let mut session = Session::new(16, 64)?;
    let bottom = add(&mut session, Kind::Health, 0, 0)?;
    let between = add(&mut session, Kind::Print, 60, 20)?;
    let top = add(&mut session, Kind::Health, 0, 0)?;
    let mut scene = Scene::default();
    sync(&mut scene, &session, &[])?;
    // A distinct node between both copies does not matter: the top copy
    // overdraws the bottom one either way, and keeps both shadows.
    assert_eq!(drawn(&scene, &session), [between, top]);
    assert_eq!(scene.nodes.get(&top).map(|paint| paint.shadows), Some(2));

    let properties = |enabled, breakpoint| Properties {
        enabled,
        breakpoint,
        ..Properties::default()
    };
    session.apply(
        session.revision(),
        Edit::Properties(top, properties(false, false)),
    )?;
    sync(&mut scene, &session, &[])?;
    assert_eq!(drawn(&scene, &session), [bottom, between, top]);
    assert_eq!(scene.nodes.get(&top).map(|paint| paint.shadows), Some(1));

    session.undo(session.revision())?;
    session.apply(
        session.revision(),
        Edit::Properties(bottom, properties(true, true)),
    )?;
    sync(&mut scene, &session, &[])?;
    assert_eq!(drawn(&scene, &session), [bottom, between, top]);

    session.undo(session.revision())?;
    session.apply(
        session.revision(),
        Edit::Properties(bottom, properties(false, false)),
    )?;
    sync(&mut scene, &session, &[])?;
    assert_eq!(drawn(&scene, &session), [between, top]);
    Ok(())
}

#[test]
fn the_plan_follows_revision_and_selection_but_not_the_camera() -> Result<(), GraphError> {
    let mut session = Session::new(128, 512)?;
    let mut ids = Vec::new();
    for step in 0..90 {
        ids.push(add(&mut session, Kind::Print, step * 40, 0)?);
    }
    let mut scene = Scene::default();
    sync(&mut scene, &session, &[])?;
    let levels = |scene: &Scene| -> Vec<(NodeId, u32)> {
        scene
            .plan
            .placed()
            .iter()
            .map(|item| (item.id, item.level))
            .collect()
    };
    let chain: Vec<_> = ids.iter().copied().zip(0..).collect();
    assert_eq!(levels(&scene), chain);
    assert!(
        scene
            .plan
            .placed()
            .iter()
            .all(|item| item.text == Text::Shown)
    );

    let reserved = scene.plan.capacities();
    for zoom in [20, 75, 250] {
        scene.sync(&view(&session, &[], &Cell::new(zoom)))?;
        assert_eq!(levels(&scene), chain);
    }
    let first = *ids.first().ok_or(GraphError::MissingNode)?;
    sync(&mut scene, &session, &[first])?;
    assert_eq!(scene.outlined, [first]);
    assert_eq!(scene.plan.capacities(), reserved);

    session.apply(
        session.revision(),
        Edit::Move(first, Position::new(0, 4000)),
    )?;
    sync(&mut scene, &session, &[first])?;
    assert_eq!(
        levels(&scene).into_iter().find(|(id, _)| *id == first),
        Some((first, 0))
    );
    Ok(())
}

#[test]
fn a_frame_covering_a_title_starts_a_new_layer() -> Result<(), GraphError> {
    let mut session = Session::new(16, 64)?;
    for (x, y) in [(0, 0), (900, 0), (100, 10), (0, 900)] {
        session.add_frame(
            session.revision(),
            "Comment",
            FrameRect::new(Position::new(x, y), 400, 300)?,
            &[],
        )?;
    }
    let mut scene = Scene::default();
    sync(&mut scene, &session, &[])?;
    let begins: Vec<_> = scene
        .frame_order
        .iter()
        .map(|(_, begins)| *begins)
        .collect();
    assert_eq!(begins, [false, false, true, false]);
    Ok(())
}

/// A body hides nearly all of what is behind it. The text it covers whole is
/// left out: behind a body this solid it would not read.
#[test]
fn covering_bodies_hide_most_of_what_is_behind() {
    assert!(theme::colors().node_body.a >= 0.9);
}

#[test]
fn a_clip_change_repaints_only_what_the_previous_clip_cut() -> Result<(), GraphError> {
    let mut session = Session::new(16, 64)?;
    add(&mut session, Kind::Health, 100, 100)?;
    add(&mut session, Kind::Health, 500, 380)?;
    add(&mut session, Kind::Health, 100, 4000)?;
    session.add_frame(
        session.revision(),
        "Comment",
        FrameRect::new(Position::new(600, 300), 300, 300)?,
        &[],
    )?;
    let mut scene = Scene::default();
    sync(&mut scene, &session, &[])?;
    let zoom = Cell::new(100);
    let view = view(&session, &[], &zoom);
    let area = |height| Rectangle {
        x: 0.0,
        y: 0.0,
        width: 1000.0,
        height,
    };
    assert_eq!(scene.reclip(&view, area(400.0), area(400.0)), 0);
    assert_eq!(scene.reclip(&view, area(400.0), area(400.0)), 0);
    // A pan under the same clip is the renderer's own invalidation.
    let panned = Rectangle {
        y: 40.0,
        ..area(400.0)
    };
    assert_eq!(scene.reclip(&view, area(400.0), panned), 0);
    assert_eq!(scene.reclip(&view, area(400.0), area(400.0)), 0);
    // The straddling node, the straddling frame and the node below the clip.
    assert_eq!(scene.reclip(&view, area(800.0), area(800.0)), 3);
    // Only the node far below was still cut by the larger clip.
    assert_eq!(scene.reclip(&view, area(900.0), area(900.0)), 1);
    Ok(())
}

#[test]
fn a_label_stays_inside_the_view() {
    let (size, room) = (Size::new(200.0, 40.0), Size::new(800.0, 600.0));
    let placed = |x, y| trace::beside(Point::new(x, y), size, room);
    // Past the pointer while there is room for it.
    assert_eq!(placed(10.0, 10.0), Vector::new(14.0, 18.0));
    // Near the right edge it moves left, and near the bottom it goes above.
    assert_eq!(placed(700.0, 590.0), Vector::new(-100.0, -48.0));
    // A label wider than the view starts at its left edge.
    let wide = Size::new(900.0, 40.0);
    assert_eq!(trace::beside(Point::new(300.0, 10.0), wide, room).x, -300.0);
}

/// The bands of a node are light fills: their words are inked dark.
#[test]
fn the_words_of_a_band_read_on_its_fill() {
    use builder::Level;
    let levels = [Level::Error, Level::Warning, Level::Note, Level::Help];
    for level in levels.map(Some).into_iter().chain([None]) {
        let (fill, ink) = super::overlay::band_colors(level);
        let (a, b) = (fill.relative_luminance(), ink.relative_luminance());
        let contrast = (a.max(b) + 0.05) / (a.min(b) + 0.05);
        assert!(contrast >= 4.5, "{level:?}: {contrast}");
    }
}
