//! The panel that composes a scene of the project: its hierarchy, what can be done with the
//! chosen node, and the staged edits with what the engine says they would change.

use crate::access::button;
use crate::studio::assets::NO_PROJECT;
use crate::studio::resource_tools::Msg as Tools;
use crate::studio::resource_tools::compose::{
    Field, Heir, Msg, Node, Origin, Pick, Space, Stage, State, parents,
};
use crate::studio::view::{action, proceed, proposed};
use crate::studio::{Message, Studio};
use crate::theme;
use crate::uniform::uniform;
use iced::widget::{Column, column, container, row, scrollable, space, text, text_input};
use iced::{Element, Fill};

mod commands;
mod outline;
mod properties;
#[cfg(test)]
mod tests;
mod words;

use properties::properties;
use words::described;

const INDENT: f32 = 16.0;
/// The height of an open list of choices.
const CHOICES: u32 = 96;

const fn say(message: Msg) -> Message {
    Message::ResourceTools(Tools::Compose(message))
}

fn muted<'a>(content: impl iced::widget::text::IntoFragment<'a>) -> Element<'a, Message> {
    text(content).size(11).color(theme::colors().muted).into()
}

fn heading<'a>(content: &'static str) -> Element<'a, Message> {
    crate::studio::view::frame::category(content)
}

/// The choices of an open list, each a button the keyboard reaches.
fn choices<'a>(offered: Vec<(String, Msg)>, none: &'static str) -> Element<'a, Message> {
    if offered.is_empty() {
        return muted(none);
    }
    let entries = offered.into_iter().map(|(name, take)| {
        button(text(name).size(12).center())
            .padding([3, 7])
            .style(theme::control)
            .on_press(say(take))
    });
    let list = uniform(entries).fill().spacing(4.0);
    container(scrollable(list).width(Fill))
        .max_height(CHOICES)
        .into()
}

fn input<'a>(
    (label, name): (&'static str, &'static str),
    shown: &str,
    field: Field,
    submit: Msg,
) -> Element<'a, Message> {
    let input = text_input(label, shown)
        .on_input(move |text| say(Msg::Type(field, text)))
        .on_submit(say(submit))
        .padding([4, 8])
        .size(12);
    column![muted(label), crate::access::field(name, input)]
        .spacing(2)
        .width(Fill)
        .into()
}

/// The button that opens or closes a list of choices.
fn opener<'a>(label: &'a str, list: Pick, open: bool, can: bool) -> Element<'a, Message> {
    let style = if open {
        theme::selected
    } else {
        theme::control
    };
    button(text(label).size(13).center())
        .padding([5, 8])
        .style(style)
        .on_press_maybe(can.then(|| say(Msg::Pick(list))))
        .into()
}

/// What can be typed about the chosen node.
fn fields<'a>(state: &State, at: usize, node: &Node) -> Column<'a, Message> {
    let typed = &state.typed;
    let mut held = column![].spacing(6).padding([4, 10]);
    let fixed = matches!(node.origin, Origin::Within | Origin::Inherited(_));
    if node.parent.is_some() && !fixed {
        held = held.push(
            row![
                input(
                    ("Name", "Name of the chosen node"),
                    &typed.rename,
                    Field::Rename,
                    Msg::Rename
                ),
                column![muted(" "), action("Rename", Some(say(Msg::Rename)))].spacing(2),
            ]
            .spacing(6),
        );
    }
    // Its values are overridden here; its structure is that of the instanced scene.
    let within = node.origin == Origin::Within;
    if within {
        held = held.push(muted(
            "This node is written in an instanced scene. Its values are overridden here; add, \
             move or remove nodes by composing that scene.",
        ));
    }
    let bake = match node.class.as_str() {
        "NavigationRegion3D" => Some("Bake NavigationMesh"),
        "NavigationRegion2D" => Some("Bake NavigationPolygon"),
        _ => None,
    };
    if let Some(bake) = bake {
        held = held
            .push(heading("Navigation"))
            .push(uniform([action(bake, Some(say(Msg::Bake)))]).fill());
    }
    if !within {
        held = commands::sections(held, state, node);
        held = adding(held, state);
    }
    placing(held, state, at)
}

/// A child of the chosen node: a new one or a scene.
fn adding<'a>(mut held: Column<'a, Message>, state: &State) -> Column<'a, Message> {
    let typed = &state.typed;
    let instance = state.picking == Some(Pick::Instance);
    held = held
        .push(heading("Add a child"))
        .push(
            row![
                input(
                    ("Class, such as Node2D", "Class of the new node"),
                    &typed.class,
                    Field::Class,
                    Msg::Add
                ),
                input(
                    ("Name (optional)", "Name of the new node"),
                    &typed.child,
                    Field::Child,
                    Msg::Add
                ),
            ]
            .spacing(6),
        )
        .push(
            uniform([
                action("Add node", Some(say(Msg::Add))).into(),
                opener("Instance a scene…", Pick::Instance, instance, true),
            ])
            .fill(),
        );
    if instance {
        let listing = state.listing.as_ref().and_then(|held| held.as_ref().ok());
        let scenes = listing.into_iter().flat_map(|held| held.instanced());
        let others = scenes
            .filter(|held| Some(held.path.as_str()) != state.scene.as_deref())
            .map(|held| {
                let path = held.path.clone();
                (path.clone(), Msg::Instance(path))
            });
        held = held.push(choices(others.collect(), "The project has no other scene"));
    }
    held
}

/// Where the chosen node stands.
fn placing<'a>(mut held: Column<'a, Message>, state: &State, at: usize) -> Column<'a, Message> {
    let typed = &state.typed;
    let three = state.space() == Space::Three;
    let space_of = |label: &'static str, space: Space, on: bool| {
        let style = if on { theme::selected } else { theme::control };
        button(text(label).size(12).center())
            .padding([3, 7])
            .style(style)
            .on_press(say(Msg::Space(space)))
    };
    let spaces = uniform([
        space_of("2D", Space::Two, !three),
        space_of("3D", Space::Three, three),
    ]);
    held = held
        .push(heading("Transform"))
        .push(spaces.fill())
        .push(muted("empty stays as it is"));
    let (position, rotation, scale) = if three {
        (
            "Position x, y, z",
            "Rotation x, y, z (degrees)",
            "Scale x, y, z",
        )
    } else {
        ("Position x, y", "Rotation (degrees)", "Scale x, y")
    };
    // Two fields a line, each one half wide, so no name is cut short.
    let pair = |first, second| {
        row![first, second]
            .spacing(6)
            .align_y(iced::alignment::Vertical::Bottom)
    };
    let fourth = if three {
        space::horizontal().into()
    } else {
        input(
            ("Skew (degrees)", "Skew"),
            &typed.skew,
            Field::Skew,
            Msg::Transform,
        )
    };
    let what = state.tree.path(at);
    held.push(pair(
        input(
            (position, "Position"),
            &typed.position,
            Field::Position,
            Msg::Transform,
        ),
        input(
            (rotation, "Rotation"),
            &typed.rotation,
            Field::Rotation,
            Msg::Transform,
        ),
    ))
    .push(pair(
        input((scale, "Scale"), &typed.scale, Field::Scale, Msg::Transform),
        fourth,
    ))
    .push(uniform([action("Set transform", Some(say(Msg::Transform)))]).fill())
    .push(muted(what))
}

impl Studio {
    pub(in crate::studio) fn scene_view(&self) -> Element<'_, Message> {
        crate::access::reachable(|| self.scene_panel())
    }

    fn scene_panel(&self) -> Element<'_, Message> {
        if self.project_path().is_none() {
            return container(text(NO_PROJECT).size(12)).padding(14).into();
        }
        let read = self.composition().and_then(|state| {
            let listing = state.listing.as_ref()?;
            Some((state, listing))
        });
        let message = |content: String| {
            column![
                text(content).size(12),
                action("Read the scenes", Some(say(Msg::Refresh))),
            ]
            .spacing(8)
            .padding(14)
            .into()
        };
        let Some((state, listing)) = read else {
            return message(String::from("The scenes of the project are not read yet."));
        };
        let listing = match listing {
            Ok(listing) => listing,
            Err(why) => return message(why.clone()),
        };
        let scene = state.scene.as_deref();
        let face = ["Scene: ", scene.map_or("choose one", |held| held), "  ▾"].concat();
        let picking = state.picking == Some(Pick::Scene);
        let style = if picking {
            theme::selected
        } else {
            theme::control
        };
        // What is staged is of one scene; it is applied or discarded first.
        let face = button(text(face).size(13))
            .padding([5, 8])
            .style(style)
            .on_press_maybe(state.staged.is_empty().then(|| say(Msg::Pick(Pick::Scene))));
        let chosen = state.chosen().and_then(|at| {
            let node = state.tree.node(at)?;
            Some((at, node))
        });
        let blocked = self.composition_blocked();
        let tools = self.scene_tools(state, Element::from(face), chosen, blocked);
        let mut body = column![tools];
        if let Some(form) = &state.heir {
            body = body.push(commands::inherited(state, form, blocked));
        }
        if picking {
            let scenes = listing.scenes.iter().map(|held| {
                let path = held.path.clone();
                (path.clone(), Msg::Scene(path))
            });
            let list = choices(scenes.collect(), "The project has no scene of text (.tscn)");
            body = body.push(container(list).padding([0, 10]));
            for (path, why) in &listing.broken {
                let line = [path, " cannot be read: ", why].concat();
                body = body.push(container(muted(line)).padding([0, 10]));
            }
        }
        if let (Some(Pick::Parent), Some((at, _))) = (state.picking, chosen) {
            let offered = parents(&state.tree, at).into_iter().map(|parent| {
                let path = state.tree.path(parent);
                let name = if path == "." {
                    String::from("Scene root")
                } else {
                    path.clone()
                };
                (name, Msg::Reparent(path))
            });
            let list = choices(offered.collect(), "There is no other node to move it under");
            body = body.push(container(list).padding([0, 10]));
        }
        let Some((at, node)) = chosen else {
            let hint = text("Choose a scene to see and compose its nodes.").size(12);
            return body.push(container(hint).padding(14)).into();
        };
        let middle = fields(state, at, node).push(properties(state, blocked.is_none()));
        body.push(row![
            scrollable(self.outline(state, at)).height(Fill).width(Fill),
            scrollable(middle).height(Fill).width(Fill),
            scrollable(staged(state, blocked)).height(Fill).width(Fill),
        ])
        .into()
    }

    fn scene_tools<'a>(
        &self,
        state: &State,
        scene: Element<'a, Message>,
        chosen: Option<(usize, &Node)>,
        blocked: Option<&'static str>,
    ) -> Element<'a, Message> {
        let movable = chosen.filter(|(_, node)| {
            let fixed = matches!(node.origin, Origin::Within | Origin::Inherited(_));
            node.parent.is_some() && !fixed
        });
        let movable = movable.map(|(at, _)| at);
        let standing = movable.and_then(|at| state.tree.standing(at));
        let up = standing.is_some_and(|(index, _)| index > 0);
        let down = standing.is_some_and(|(index, count)| index.saturating_add(1) < count);
        let when = |is: bool, message: Msg| is.then(|| say(message));
        let can_move = movable.is_some_and(|at| !parents(&state.tree, at).is_empty());
        let moving = state.picking == Some(Pick::Parent);
        // Undo and redo write the project, as applying does.
        let history = |can: bool, message: Tools| {
            (blocked.is_none() && can).then_some(Message::ResourceTools(message))
        };
        row![
            scene,
            uniform([
                action("Refresh", Some(say(Msg::Refresh))).into(),
                action("Delete node", when(movable.is_some(), Msg::Remove)).into(),
                action("Move up", when(up, Msg::Shift(true))).into(),
                action("Move down", when(down, Msg::Shift(false))).into(),
                opener("Move under…", Pick::Parent, moving, can_move),
                action(
                    "New inherited scene…",
                    when(
                        state.scene.is_some() && state.staged.is_empty(),
                        Msg::Heir(Heir::Open),
                    ),
                )
                .into(),
                action("Undo", history(self.resources.can_undo(), Tools::Undo)).into(),
                action("Redo", history(self.resources.can_redo(), Tools::Redo)).into(),
            ]),
        ]
        .spacing(6)
        .padding([4, 10])
        .align_y(iced::alignment::Vertical::Center)
        .into()
    }
}

/// The staged edits, what they would change, and applying them.
fn staged<'a>(state: &'a State, blocked: Option<&'static str>) -> Element<'a, Message> {
    let colors = theme::colors();
    let mut held = column![heading("Staged edits")].spacing(4).padding([4, 10]);
    if state.staged.is_empty() {
        held = held.push(muted("None. The scene is written only when you apply."));
    }
    for (place, edit) in state.staged.iter().enumerate() {
        let line = [&place.saturating_add(1).to_string(), ". ", &described(edit)].concat();
        held = held.push(text(line).size(12));
    }
    if !state.staged.is_empty() {
        held = held.push(muted("Apply or discard these to choose another scene."));
    }
    let idle = matches!(state.stage, Stage::Idle | Stage::Proposed(..));
    let any = !state.staged.is_empty() && !matches!(state.stage, Stage::Applying(_));
    held = held.push(
        uniform([
            action("Unstage last", any.then(|| say(Msg::Unstage))),
            action("Discard all", any.then(|| say(Msg::Discard))),
        ])
        .fill(),
    );
    match &state.stage {
        Stage::Running(_) => held = held.push(muted("Godot is making the edits on a copy…")),
        Stage::Applying(_) => held = held.push(muted("Applying…")),
        Stage::Reading(_) => held = held.push(muted("Godot is reading a node…")),
        Stage::Proposed(proposal, _) => held = held.push(proposed(proposal)),
        Stage::Idle => {}
    }
    if let Some(why) = blocked.filter(|_| !state.staged.is_empty()) {
        held = held.push(text(why).size(12).color(colors.red));
    }
    if let Some(note) = &state.note {
        let note = text(note.as_str()).size(12).color(colors.accent);
        held = held.push(crate::access::status(note));
    }
    let can_preview = blocked.is_none() && idle && !state.staged.is_empty();
    let can_apply =
        blocked.is_none() && matches!(&state.stage, Stage::Proposed(made, _) if !made.is_empty());
    let run = if matches!(state.stage, Stage::Running(_)) {
        action("Stop", Some(say(Msg::Stop)))
    } else {
        action("Preview", can_preview.then(|| say(Msg::Preview)))
    };
    let apply = proceed("Apply", can_apply.then(|| say(Msg::Apply)));
    held.push(uniform([run, apply]).fill()).into()
}
