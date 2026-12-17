use super::property;
use crate::studio::view::{action, flat, icon_action, line};
use crate::studio::{DOCK_SCROLL_ID, DockTab, GraphTab, Message, Studio};
use crate::{icons::Icon, theme};
use iced::widget::{column, container, row, scrollable, space, text};
use iced::{Element, Fill};

// Keep a screenful of overscan on either side of the 215 px dock viewport.
const BUFFER: usize = 16;
pub(super) fn visible_rows(count: usize, offset: u32, stride: u32) -> std::ops::Range<usize> {
    let first = ((offset / stride) as usize).min(count.saturating_sub(BUFFER));
    first.saturating_sub(BUFFER)..(first + 2 * BUFFER).min(count)
}

pub(super) fn scroll(dock: DockTab, graph: GraphTab) -> impl Fn(scrollable::Viewport) -> Message {
    move |viewport| Message::DockScroll(dock, graph, viewport.absolute_offset().y as u32)
}

const BOTTOM_HEIGHT: u32 = 250;

/// One gutter for every row of a listing, sized for its last line number.
fn gutter_width(last_line: usize) -> u32 {
    if last_line > 99 { 66 } else { 38 }
}

impl Studio {
    fn source_preview(&self) -> Element<'_, Message> {
        let mut lines = column![].spacing(3);
        let mono = iced::Font::with_name("Consolas");
        let initial = self.workspace.is_pristine_sample();
        let gutter = gutter_width(if initial {
            0
        } else {
            self.session().graph().nodes().count() + 4
        });
        let mut index = 1_u32;
        let line = move |number: u32, content: &'static str, color: iced::Color| {
            row![
                container(
                    text(number)
                        .size(12)
                        .font(mono)
                        .color(theme::colors().muted)
                )
                .width(gutter)
                .align_x(iced::alignment::Horizontal::Right)
                .padding([0, 12]),
                text(content).size(12).font(mono).color(color)
            ]
            .spacing(0)
        };
        let comment = iced::Color::from_rgb8(143, 155, 139);
        for content in [
            "// Frameworks · Rust source preview",
            "// Not compiled — native design reference",
        ] {
            lines = lines.push(line(index, content, comment));
            index += 1;
        }
        lines = lines.push(row![
            container(text(index).font(mono).size(12).color(theme::colors().muted))
                .width(gutter)
                .align_x(iced::alignment::Horizontal::Right)
                .padding([0, 12]),
            text("// ").font(mono).size(12).color(comment),
            text(self.workspace.label(self.workspace.active))
                .font(mono)
                .size(12)
                .color(comment),
            text(" · revision ").font(mono).size(12).color(comment),
            text(self.workspace.revision())
                .font(mono)
                .size(12)
                .color(comment)
        ]);
        index += 1;
        if initial {
            for content in [
                "",
                "pub fn on_damage_received(&mut self, amount: f32) {",
                "    let current = self.health;",
                "    let new_health = (current - amount);",
                "    self.set_health(new_health);",
                "    if new_health <= 0.0 {",
                "        self.handle_death();",
                "    }",
                "}",
            ] {
                lines = lines.push(line(index, content, theme::colors().text));
                index += 1;
            }
        } else {
            lines = lines.push(line(
                index,
                "// Native lowering pending; current graph topology:",
                comment,
            ));
            index += 1;
            let nodes = self.session().graph().nodes();
            let count = self.session().graph().nodes().count();
            let range = visible_rows(count, self.dock_scroll, 19);
            if range.start > 0 {
                lines = lines.push(space::vertical().height((range.start * 19 - 3) as f32));
                index += range.start as u32;
            }
            for node in nodes.skip(range.start).take(range.len()) {
                lines = lines.push(
                    row![
                        container(text(index).font(mono).size(12).color(theme::colors().muted))
                            .width(gutter)
                            .align_x(iced::alignment::Horizontal::Right)
                            .padding([0, 12]),
                        text("// ").font(mono).size(12).color(comment),
                        text(node.title())
                            .font(mono)
                            .size(12)
                            .color(comment)
                            .wrapping(iced::widget::text::Wrapping::None)
                    ]
                    .height(16)
                    .clip(true),
                );
                index += 1;
            }
            if range.end < count {
                lines = lines.push(space::vertical().height(((count - range.end) * 19 - 3) as f32));
            }
        }
        row![
            scrollable(container(lines).padding([10, 0]))
                .id(DOCK_SCROLL_ID)
                .on_scroll(scroll(DockTab::Source, self.workspace.active))
                .height(Fill)
                .width(Fill),
            container(space::vertical()).width(1).style(theme::divider),
            container(
                column![
                    text("Generated Rust").size(13),
                    property("Language", "Rust (GDExtension)"),
                    property("Target", "Godot 4.8"),
                    property("Mode", "AOT · design preview"),
                    row![
                        text("Revision").size(12).color(theme::colors().muted),
                        space::horizontal(),
                        text(self.workspace.revision()).size(12)
                    ],
                    row![
                        text("State").size(12).color(theme::colors().muted),
                        space::horizontal(),
                        text("Not compiled").size(12).color(theme::colors().accent)
                    ],
                    icon_action(Icon::Save, "Download preview", None, false, false),
                ]
                .spacing(8)
            )
            .width(239)
            .padding(12),
        ]
        .height(Fill)
        .into()
    }

    pub(in crate::studio) fn bottom(&self) -> Element<'_, Message> {
        let mut tabs = row![].spacing(3);
        for (tab, title, icon) in [
            (DockTab::Diagnostics, "Diagnostics", Icon::Check),
            (DockTab::References, "Find References", Icon::Search),
            (DockTab::Source, "Generated Rust", Icon::Code),
            (DockTab::Debugger, "Debugger", Icon::Bug),
            (DockTab::Search, "Search", Icon::Search),
            (DockTab::Output, "Output", Icon::File),
        ] {
            tabs = tabs.push(icon_action(
                icon,
                title,
                Some(Message::Dock(tab)),
                self.dock == tab,
                false,
            ));
            if tab == DockTab::Diagnostics {
                let count = self.declarations.findings().len();
                let count = count + usize::from(self.name_error.is_some());
                tabs = tabs.push(
                    container(row![
                        text("(").size(12),
                        text(count).size(12),
                        text(")").size(12)
                    ])
                    .padding([8, 2]),
                );
            }
        }
        tabs = tabs.push(space::horizontal()).push(
            icon_action(Icon::Down, "", Some(Message::Diagnostics), false, false)
                .name("Hide the bottom panel"),
        );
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
                                    flat(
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
                                    flat(to.title(), Some(Message::Select(Some(to.id()))), false)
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
            DockTab::Source => self.source_preview(),
            DockTab::Debugger => column![
                text("Debugger").size(14),
                text("No attached native debugger or running game.")
                    .size(12)
                    .color(theme::colors().muted),
            ]
            .spacing(8)
            .into(),
            DockTab::Search => self.search_results(),
            DockTab::Output => text(self.status).size(12).into(),
        };
        container(column![
            container(tabs)
                .padding([3, 7])
                .height(34)
                .align_y(iced::alignment::Vertical::Center),
            line(),
            container(content).height(Fill).width(Fill),
        ])
        .width(Fill)
        .height(BOTTOM_HEIGHT)
        .style(|_| theme::surface(theme::colors().dock))
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gutter_fits_the_last_line_number_of_the_listing() {
        assert_eq!(gutter_width(99), 38);
        assert_eq!(gutter_width(100), 66);
        assert_eq!(gutter_width(16_388), 66);
    }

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
