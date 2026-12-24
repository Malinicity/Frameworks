//! The panel that composes a scene of the project: its hierarchy, what can be done with the
//! chosen node, and the staged edits with what the engine says they would change.

use crate::access::button;
use crate::studio::assets::NO_PROJECT;
use crate::studio::resource_tools::Msg as Tools;
use crate::studio::resource_tools::compose::{
    Field, Msg, Node, Origin, Pick, Space, Stage, State, Tree, parents,
};
use crate::studio::view::{action, proposed};
use crate::studio::{Message, Studio};
use crate::theme;
use iced::widget::{Column, column, container, row, scrollable, space, text, text_input};
use iced::{Element, Fill};

mod properties;
#[cfg(test)]
mod tests;
mod words;

use properties::properties;
use words::{described, node_label};

const OUTLINE: u32 = 280;
const STAGED: u32 = 340;
const INDENT: u32 = 16;
/// The height of an open list of choices.
const CHOICES: u32 = 96;

const fn say(message: Msg) -> Message {
    Message::ResourceTools(Tools::Compose(message))
}

fn muted<'a>(content: impl iced::widget::text::IntoFragment<'a>) -> Element<'a, Message> {
    text(content).size(11).color(theme::colors().muted).into()
}

fn heading<'a>(content: &'static str) -> Element<'a, Message> {
    text(content).size(12).into()
}

/// The choices of an open list, each a button the keyboard reaches.
fn choices<'a>(offered: Vec<(String, Msg)>, none: &'static str) -> Element<'a, Message> {
    if offered.is_empty() {
        return muted(none);
    }
    let mut list = row![].spacing(4);
    for (name, take) in offered {
        let entry = button(text(name).size(12))
            .padding([3, 7])
            .style(theme::control)
            .on_press(say(take));
        list = list.push(entry);
    }
    container(scrollable(list.wrap()).width(Fill))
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
        .into()
}

/// The button that opens or closes a list of choices.
fn opener<'a>(label: &'a str, list: Pick, open: bool, can: bool) -> Element<'a, Message> {
    let style = if open {
        theme::selected
    } else {
        theme::control
    };
    button(text(label).size(13))
        .padding([5, 8])
        .style(style)
        .on_press_maybe(can.then(|| say(Msg::Pick(list))))
        .into()
}

fn outline<'a>(tree: &Tree, chosen: usize) -> Element<'a, Message> {
    let mut list = column![].spacing(2).padding([4, 10]);
    for (at, depth) in tree.rows() {
        let Some(node) = tree.node(at) else {
            continue;
        };
        let style = if at == chosen {
            theme::selected
        } else {
            theme::flat
        };
        let entry = button(text(node_label(node)).size(12))
            .padding([4, 8])
            .width(Fill)
            .style(style)
            .on_press(say(Msg::Select(tree.path(at))));
        let indent = u32::from(depth).saturating_mul(INDENT);
        list = list.push(row![space::horizontal().width(indent), entry]);
    }
    list.into()
}

/// What can be typed about the chosen node.
fn fields<'a>(state: &State, at: usize, node: &Node) -> Column<'a, Message> {
    let typed = &state.typed;
    let mut held = column![].spacing(6).padding([4, 10]);
    if node.parent.is_some() && node.origin != Origin::Within {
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
    if node.origin == Origin::Within {
        return held.push(muted(
            "This node is written in an instanced scene. Change it by composing that scene.",
        ));
    }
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
            row![
                action("Add node", Some(say(Msg::Add))),
                opener("Instance a scene…", Pick::Instance, instance, true),
            ]
            .spacing(6),
        );
    if instance {
        let listing = state.listing.as_ref().and_then(|held| held.as_ref().ok());
        let scenes = listing.into_iter().flat_map(|held| held.scenes.iter());
        let others = scenes
            .filter(|held| Some(held.path.as_str()) != state.scene.as_deref())
            .map(|held| {
                let path = held.path.clone();
                (path.clone(), Msg::Instance(path))
            });
        held = held.push(choices(others.collect(), "The project has no other scene"));
    }
    let three = state.space() == Space::Three;
    let space_of = |label: &'static str, space: Space, on: bool| {
        let style = if on { theme::selected } else { theme::control };
        button(text(label).size(12))
            .padding([3, 7])
            .style(style)
            .on_press(say(Msg::Space(space)))
    };
    held = held.push(
        row![
            heading("Transform"),
            Element::from(space_of("2D", Space::Two, !three)),
            Element::from(space_of("3D", Space::Three, three)),
            muted("empty stays as it is"),
        ]
        .spacing(6)
        .align_y(iced::alignment::Vertical::Center),
    );
    let (position, rotation, scale) = if three {
        (
            "Position x, y, z",
            "Rotation x, y, z (degrees)",
            "Scale x, y, z",
        )
    } else {
        ("Position x, y", "Rotation (degrees)", "Scale x, y")
    };
    let mut values = row![
        input(
            (position, "Position"),
            &typed.position,
            Field::Position,
            Msg::Transform
        ),
        input(
            (rotation, "Rotation"),
            &typed.rotation,
            Field::Rotation,
            Msg::Transform
        ),
        input((scale, "Scale"), &typed.scale, Field::Scale, Msg::Transform),
    ]
    .spacing(6);
    if !three {
        values = values.push(input(
            ("Skew (degrees)", "Skew"),
            &typed.skew,
            Field::Skew,
            Msg::Transform,
        ));
    }
    let what = state.tree.path(at);
    held.push(values)
        .push(action("Set transform", Some(say(Msg::Transform))))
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
        let mut middle = fields(state, at, node);
        if node.origin != Origin::Within {
            middle = middle.push(properties(state, blocked.is_none()));
        }
        body.push(row![
            scrollable(outline(&state.tree, at))
                .height(Fill)
                .width(OUTLINE),
            scrollable(middle).height(Fill).width(Fill),
            scrollable(staged(state, blocked))
                .height(Fill)
                .width(STAGED),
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
        let movable =
            chosen.filter(|(_, node)| node.parent.is_some() && node.origin != Origin::Within);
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
            action("Refresh", Some(say(Msg::Refresh))),
            action("Delete node", when(movable.is_some(), Msg::Remove)),
            action("Move up", when(up, Msg::Shift(true))),
            action("Move down", when(down, Msg::Shift(false))),
            opener("Move under…", Pick::Parent, moving, can_move),
            space::horizontal(),
            action("Undo", history(self.resources.can_undo(), Tools::Undo)),
            action("Redo", history(self.resources.can_redo(), Tools::Redo)),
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
        row![
            action("Unstage last", any.then(|| say(Msg::Unstage))),
            action("Discard all", any.then(|| say(Msg::Discard))),
        ]
        .spacing(6),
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
    held.push(row![run, action("Apply", can_apply.then(|| say(Msg::Apply)))].spacing(6))
        .into()
}
