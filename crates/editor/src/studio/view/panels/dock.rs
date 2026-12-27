use crate::access::button;
use crate::strip::strip;
use crate::studio::menu::Command;
use crate::studio::resize::Edge;
use crate::studio::run::DebugView;
use crate::studio::view::{action, chip, icon_action, line, proceed};
use crate::studio::{DOCK_SCROLL_ID, DockTab, GraphTab, Message, Studio};
use crate::uniform::uniform;
use crate::{icons::Icon, theme};
use iced::widget::{column, container, row, scrollable, space, text};
use iced::{Element, Fill, Padding};

fn dock_tab(
    icon: Icon,
    label: String,
    message: Message,
    active: bool,
) -> crate::access::Button<'static> {
    let colors = theme::colors();
    let color = if active { colors.accent } else { colors.text };
    let content = row![icon.view(color), text(label).size(13)]
        .spacing(7)
        .align_y(iced::alignment::Vertical::Center);
    button(container(content).align_x(iced::alignment::Horizontal::Center))
        .padding([6, 9])
        .style(theme::tab(active))
        .on_press(message)
}

// The dock can be dragged tall: the rows after the first one in view, twice
// this many, fill its viewport. As many are kept before it.
const BUFFER: usize = 40;
pub(super) fn visible_rows(count: usize, offset: u32, stride: u32) -> std::ops::Range<usize> {
    let first = ((offset / stride) as usize).min(count.saturating_sub(BUFFER));
    first.saturating_sub(BUFFER)..(first + 2 * BUFFER).min(count)
}

pub(super) fn scroll(dock: DockTab, graph: GraphTab) -> impl Fn(scrollable::Viewport) -> Message {
    move |viewport| Message::DockScroll(dock, graph, viewport.absolute_offset().y as u32)
}

const BOTTOM_HEIGHT: u32 = 250;
/// A dialogue is read as a column of beats, which needs more room than a row of tabs.
const DIALOGUE_HEIGHT: u32 = 380;

impl Studio {
    /// What stands where the generated source will, before there is any.
    fn source_preview(&self) -> Element<'_, Message> {
        container(
            column![
                text("This document is not compiled yet, or changed since it was.").size(13),
                text("Compile it to read the Rust it becomes, node by node.")
                    .size(12)
                    .color(theme::colors().muted),
                proceed("Compile", Command::Compile.message(self)),
            ]
            .spacing(8),
        )
        .padding(14)
        .width(Fill)
        .height(Fill)
        .into()
    }

    /// The tabs of the dock, in one line: those that do not fit are reached by
    /// scrolling sideways, and the tab of the open panel is in view.
    fn dock_tabs(&self) -> Element<'_, Message> {
        let listed = [
            (DockTab::Diagnostics, "Diagnostics", Icon::Check),
            (DockTab::References, "Find References", Icon::Search),
            (DockTab::Source, "Generated Rust", Icon::Code),
            (DockTab::Debugger, "Debugger", Icon::Bug),
            (DockTab::Search, "Search", Icon::Search),
            (DockTab::Timeline, "Timeline", Icon::Layers),
            (DockTab::Table, "Data Table", Icon::Grid),
            (DockTab::Dialogue, "Dialogue", Icon::Book),
            (DockTab::StateTree, "State Tree", Icon::Graph),
            (DockTab::Query, "Query", Icon::Search),
            (DockTab::Widget, "Widget", Icon::Frame),
            (DockTab::Animation, "State Machine", Icon::Graph),
            (DockTab::Scene, "Scene", Icon::Layers),
            (DockTab::Output, "Output", Icon::File),
        ];
        let chosen = listed.iter().position(|(tab, ..)| *tab == self.dock);
        let total = listed.len();
        let mut tabs = uniform(Vec::<crate::access::Button>::new()).spacing(2.0);
        for (tab, title, icon) in listed {
            let label = if tab == DockTab::Diagnostics {
                let count = self.declarations.findings().len();
                let count = count + usize::from(self.name_error.is_some());
                [title, " (", &count.to_string(), ")"].concat()
            } else {
                String::from(title)
            };
            tabs = tabs.push(dock_tab(icon, label, Message::Dock(tab), self.dock == tab));
        }
        let hide = icon_action(Icon::Down, "", Some(Message::Diagnostics), false, false)
            .name("Hide the bottom panel");
        row![strip(tabs, chosen, total), hide]
            .spacing(2)
            .align_y(iced::alignment::Vertical::Center)
            .into()
    }

    pub(in crate::studio) fn bottom(&self) -> Element<'_, Message> {
        let content: Element<'_, Message> = match self.dock {
            DockTab::Diagnostics => column![
                row![
                    text(self.status).size(13),
                    space::horizontal(),
                    action("Validate graph", Some(Message::Validate)),
                ]
                .padding([4, 10])
                .align_y(iced::alignment::Vertical::Center),
                self.diagnostics_list(),
            ]
            .into(),
            DockTab::References if self.declarations.selected().is_some() => {
                match self.reference_list() {
                    Some(list) => list,
                    None => space::vertical().into(),
                }
            }
            DockTab::References => {
                let mut entries = column![text("Connected references").size(13)].spacing(7);
                let links = || {
                    self.session().graph().edges().filter(|link| {
                        self.selection.binary_search(&link.from.node).is_ok()
                            || self.selection.binary_search(&link.to.node).is_ok()
                    })
                };
                let count = links().count();
                let range = visible_rows(count, self.dock_scroll, 34);
                if range.start > 0 {
                    entries = entries.push(space::vertical().height((range.start * 34 - 7) as f32));
                }
                for link in links().skip(range.start).take(range.len()) {
                    if let (Some(from), Some(to)) = (
                        self.session().graph().node(link.from.node),
                        self.session().graph().node(link.to.node),
                    ) {
                        entries = entries.push(
                            row![
                                container(
                                    chip(
                                        from.title(),
                                        Some(Message::Select(Some(from.id()))),
                                        false
                                    )
                                    .width(Fill)
                                    .clip(true)
                                )
                                .width(Fill)
                                .max_width(320),
                                text("→").color(theme::colors().muted),
                                container(
                                    chip(to.title(), Some(Message::Select(Some(to.id()))), false)
                                        .width(Fill)
                                        .clip(true)
                                )
                                .width(Fill)
                                .max_width(320),
                            ]
                            .spacing(5)
                            .height(27)
                            .clip(true),
                        );
                    }
                }
                if range.end < count {
                    entries = entries
                        .push(space::vertical().height(((count - range.end) * 34 - 7) as f32));
                }
                scrollable(entries)
                    .id(DOCK_SCROLL_ID)
                    .on_scroll(scroll(DockTab::References, self.workspace.active))
                    .height(Fill)
                    .width(Fill)
                    .into()
            }
            DockTab::Source => match self.generated_source() {
                Some(generated) => generated,
                None => self.source_preview(),
            },
            DockTab::Debugger => self.debugger_view(),
            DockTab::Search => self.search_results(),
            DockTab::Output => self.output_view(),
            DockTab::Timeline => self.timeline_view(),
            DockTab::Table => self.table_view(),
            DockTab::Dialogue => self.dialogue_view(),
            DockTab::StateTree => self.state_tree_view(),
            DockTab::Query => self.query_view(),
            DockTab::Widget => self.widget_view(),
            DockTab::Animation => self.machine_view(),
            DockTab::Scene => self.scene_view(),
        };
        container(column![
            // The tabs stand on the line that opens the panel, over a darker strip.
            container(self.dock_tabs())
                .padding(Padding {
                    top: 4.0,
                    right: 7.0,
                    bottom: 0.0,
                    left: 7.0,
                })
                .width(Fill)
                .style(|_| theme::surface(theme::colors().split)),
            line(),
            container(content).height(Fill).width(Fill),
        ])
        .width(Fill)
        .height(self.sizes.of(
            Edge::Bottom,
            if matches!(
                self.dock,
                DockTab::Dialogue
                    | DockTab::StateTree
                    | DockTab::Query
                    | DockTab::Widget
                    | DockTab::Animation
                    | DockTab::Scene
            ) || (self.dock == DockTab::Debugger && self.run.view != DebugView::Execution)
            {
                DIALOGUE_HEIGHT
            } else {
                BOTTOM_HEIGHT
            },
        ))
        .style(|_| theme::surface(theme::colors().dock))
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dock_window_keeps_viewport_and_handles_shrinking_results() {
        for stride in [19, 34] {
            for count in [0, 1, 8, 20, 100, 10_000] {
                for offset in [0, 180, 1100, 78_600, u32::MAX] {
                    let visible = visible_rows(count, offset, stride);
                    assert!(visible.len() <= 3 * BUFFER);
                    assert!(visible.end <= count);
                    let top = ((offset / stride) as usize).min(count.saturating_sub(12));
                    assert!(visible.start <= top);
                    assert!(visible.end >= (top + 12).min(count));
                }
            }
        }
    }
}
