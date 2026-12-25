use super::{flat, icon_action, line};
mod choices;
mod debugger;
mod declared;
mod dialogue;
mod dock;
mod explorer;
mod findings;
mod flow;
mod inspector;
mod listen;
mod offer;
mod output;
mod palette;
mod query;
mod scene_tree;
mod search;
mod state_machine;
mod state_tree;
mod table;
mod timeline;
mod widget_tree;

use explorer::document_row;

use crate::access::button;
use crate::storage::preferences::Favorite;
use crate::studio::files::{Action, FileCommand, GraphCommand};
use crate::studio::node_palette;
use crate::studio::reference::Msg;
use crate::studio::resize::Edge;
use crate::studio::symbols::Group;
use crate::studio::{Message, RightTab, Studio};
use crate::{icons::Icon, theme};
use iced::widget::{column, container, row, scrollable, space, text, text_input};
use iced::{Element, Fill};
use visual::graph::Kind;

const LEFT_WIDTH: u32 = 258;

pub(in crate::studio) fn contains_ascii(text: &str, query: &str) -> bool {
    query.is_empty()
        || text
            .as_bytes()
            .windows(query.len())
            .any(|word| word.eq_ignore_ascii_case(query.as_bytes()))
}

/// What is called in more than one way, with what is typed to find it.
const SPOKEN: [&[&str]; 8] = [
    &["×", "*", "multiply", "times"],
    &["÷", "/", "divide"],
    &["−", "-", "subtract", "minus"],
    &["+", "add", "plus"],
    &["≤", "<="],
    &["≥", ">="],
    &["≠", "!=", "<>"],
    &["This ", "self"],
];

/// Whether what is called `name`, of the group `group`, answers every word of
/// `query`.
pub(in crate::studio) fn answers(name: &str, group: &str, query: &str) -> bool {
    // A word can be typed in part; a sign only as it is, or ">" would be "<>".
    let spoken = |word: &str| {
        let partly = word.chars().all(char::is_alphabetic);
        let mut signs = SPOKEN.iter();
        signs.any(|of| {
            let said = of.iter().any(|said| {
                said.eq_ignore_ascii_case(word) || partly && contains_ascii(said, word)
            });
            said && of.iter().any(|said| contains_ascii(name, said))
        })
    };
    query
        .split_whitespace()
        .all(|word| contains_ascii(name, word) || contains_ascii(group, word) || spoken(word))
}

pub(super) fn section(title: &str) -> Element<'_, Message> {
    container(text(title).size(12))
        .padding([5, 7])
        .width(Fill)
        .style(theme::panel)
        .into()
}

pub(super) fn property<'a>(name: &'a str, value: &'a str) -> Element<'a, Message> {
    row![
        text(name).size(12).color(theme::colors().muted),
        space::horizontal(),
        text(value).size(12),
    ]
    .spacing(10)
    .align_y(iced::alignment::Vertical::Center)
    .into()
}

fn glyph(group: Group) -> Icon {
    match group {
        Group::Graphs => Icon::Graph,
        Group::Functions => Icon::Code,
        Group::Variables => Icon::Cube,
        Group::Signals => Icon::Graph,
        Group::Types => Icon::Layers,
        Group::Modules => Icon::Code,
    }
}

fn tree_item(
    label: &str,
    icon: Icon,
    color: iced::Color,
    message: Message,
    selected: bool,
) -> Element<'_, Message> {
    button(
        row![icon.view(color), text(label).size(12)]
            .spacing(7)
            .align_y(iced::alignment::Vertical::Center),
    )
    .padding([5, 8])
    .width(Fill)
    .height(29)
    .style(if selected {
        theme::selected
    } else {
        theme::flat
    })
    .on_press(message)
    .into()
}

/// How many characters a label and its category may have together to share one line.
const ONE_LINE: usize = 34;

fn catalog_item(
    label: impl text::IntoFragment<'static>,
    category: impl text::IntoFragment<'static>,
    message: Option<Message>,
) -> Element<'static, Message> {
    let (label, category) = (label.into_fragment(), category.into_fragment());
    let shared = label.chars().count() + category.chars().count() <= ONE_LINE;
    // Either way the label takes only the width there is and breaks within it, so that
    // nothing ever leaves the row.
    let label = text(label)
        .size(12)
        .width(Fill)
        .wrapping(text::Wrapping::WordOrGlyph);
    let category = text(category).size(11).color(theme::colors().muted);
    let said: Element<'static, Message> = if shared {
        row![label, category]
            .spacing(7)
            .align_y(iced::alignment::Vertical::Center)
            .into()
    } else {
        column![label, category].spacing(2).width(Fill).into()
    };
    button(
        row![Icon::Graph.view(theme::colors().accent), said]
            .spacing(7)
            .align_y(iced::alignment::Vertical::Center),
    )
    .padding(8)
    .width(Fill)
    .style(theme::control)
    .on_press_maybe(message)
    .into()
}

impl Studio {
    pub(in crate::studio) fn catalog(&self, add: bool) -> Element<'_, Message> {
        let mut items = column![].spacing(4);
        for kind in self.plain_kinds(true) {
            items = items.push(self.kind_item(kind, add, true));
        }
        if answers("Comment", "Layout", &self.search) {
            items = items.push(catalog_item(
                "Comment",
                "Layout",
                add.then_some(Message::AddFrame),
            ));
        }
        for kind in self.plain_kinds(false) {
            items = items.push(self.kind_item(kind, add, false));
        }
        items
            .push(self.declared_catalog(add))
            .push(self.engine_catalog(add))
            .into()
    }

    /// The nodes of the language the palette shows, the favorite ones or the others.
    fn plain_kinds(&self, kept: bool) -> impl Iterator<Item = Kind> + '_ {
        node_palette::plain().filter(move |kind| {
            let entry = Favorite::new("", kind.title());
            self.prefs.favorites.contains(&entry) == kept
                && answers(kind.title(), kind.category(), &self.search)
        })
    }

    /// What `Enter` in the palette's search adds: the first entry it shows for it.
    pub(in crate::studio) fn first_in_palette(&self) -> Option<Message> {
        if self.search.trim().is_empty() {
            return None;
        }
        let comment = answers("Comment", "Layout", &self.search).then_some(Message::AddFrame);
        let declared = || self.declared_shown().next();
        let engine = || {
            let mut picks = self.reference.picks.iter();
            let at = picks.position(|pick| pick.is_usable());
            at.map(|at| Message::Reference(Msg::Pick(at)))
        };
        self.plain_kinds(true)
            .next()
            .map(Message::Add)
            .or(comment)
            .or_else(|| self.plain_kinds(false).next().map(Message::Add))
            .or_else(|| declared().map(|(_, kind)| Message::Add(kind)))
            .or_else(engine)
    }

    fn kind_item(&self, kind: Kind, add: bool, kept: bool) -> Element<'static, Message> {
        let message = add.then_some(Message::Add(kind));
        let item = catalog_item(kind.title(), kind.category(), message);
        palette::starred(item, Favorite::new("", kind.title()), kept)
    }

    /// Counts follow the open content. A heading without content has none.
    fn group_count(&self, group: Group) -> Element<'_, Message> {
        let Some(count) = self.declared_count(group) else {
            return space::horizontal().width(0).into();
        };
        row![text("(").size(12), text(count).size(12), text(")").size(12)].into()
    }

    pub(in crate::studio) fn project(&self) -> Element<'_, Message> {
        let mut tree = column![].spacing(9);
        for group in Group::ALL {
            let expanded = self.collapsed & group.bit() == 0;
            let mut entries = column![
                button(
                    row![
                        text(if expanded { "⌄" } else { "›" }).size(13),
                        glyph(group).view(theme::colors().muted),
                        text(group.label()).size(12),
                        self.group_count(group),
                        space::horizontal(),
                    ]
                    .spacing(7)
                    .align_y(iced::alignment::Vertical::Center)
                )
                .padding([5, 6])
                .width(Fill)
                .name(group.label())
                .style(theme::flat)
                .on_press(Message::ToggleGroup(group)),
            ];
            if expanded {
                if group == Group::Graphs {
                    for document in self.workspace.documents() {
                        entries = entries.push(document_row(document));
                        for (tab, name) in document.graphs() {
                            if contains_ascii(name, &self.sought) {
                                entries = entries.push(self.graph_row(tab, name));
                            }
                        }
                    }
                } else {
                    entries = entries.push(self.declared_entries(group));
                }
            }
            tree = tree.push(entries);
        }
        let search = container(
            row![
                Icon::Search.view(theme::colors().muted),
                crate::access::field(
                    "Search symbols",
                    text_input("Search symbols…", &self.sought)
                        .id(crate::studio::keys::SEARCH_ID)
                        .on_input(Message::Seek)
                        .padding([6, 0])
                        .size(12)
                ),
                text(crate::studio::bindings::hint(crate::studio::Command::Find))
                    .size(10)
                    .color(theme::colors().muted),
            ]
            .spacing(6)
            .align_y(iced::alignment::Vertical::Center),
        )
        .padding([9, 10]);
        container(column![
            container(
                row![
                    Icon::Layers.view(theme::colors().text),
                    text("Project:").size(13),
                    text(self.project_name()).size(13),
                ]
                .spacing(8)
                .align_y(iced::alignment::Vertical::Center)
            )
            .height(35)
            .padding([0, 10])
            .align_y(iced::alignment::Vertical::Center),
            line(),
            search,
            scrollable(container(tree).padding([9, 6])).height(Fill),
            line(),
            container(
                row![
                    icon_action(
                        Icon::Gear,
                        "",
                        Some(Message::File(Action::Command(FileCommand::Preferences))),
                        false,
                        false
                    )
                    .name("Preferences"),
                    icon_action(
                        Icon::Plus,
                        "",
                        Some(Message::File(Action::Graph(GraphCommand::New))),
                        false,
                        false
                    )
                    .name("New graph"),
                    icon_action(
                        Icon::Layers,
                        "",
                        Some(Message::Right(RightTab::Palette)),
                        false,
                        false
                    )
                    .name("Open the palette"),
                    space::horizontal(),
                    flat("‹", Some(Message::Explorer), false).name("Hide the explorer"),
                ]
                .spacing(5)
            )
            .padding(6),
        ])
        .width(self.sizes.of(Edge::Left, LEFT_WIDTH))
        .height(Fill)
        .style(|_| theme::surface(theme::colors().panel))
        .into()
    }
}

impl Studio {
    /// Why the last change of a panel was not taken, under its tools, where it
    /// is seen however long the panel is. It keeps its place with nothing to
    /// say, so what follows it does not lose where it was scrolled to.
    fn refusal_line(&self) -> Element<'_, Message> {
        let why = self.declarations.error.map(|why| {
            let why = text(why).size(11).color(theme::colors().red);
            Element::from(why)
        });
        container(column(why)).padding([0, 10]).into()
    }
}
