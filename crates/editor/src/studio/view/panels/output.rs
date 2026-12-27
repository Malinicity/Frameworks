//! The generated source and the output of compiling and building.

use super::dock::{scroll, visible_rows};
use super::findings::result_row;
use super::property;
use crate::studio::build::{Group, Line, Msg, Target, listed, summary};
use crate::studio::view::{action, chip, icon_action};
use crate::studio::{DOCK_SCROLL_ID, DockTab, Message, Studio};
use crate::uniform::uniform;
use crate::{icons::Icon, theme};
use builder::Level;
use iced::widget::{column, container, row, scrollable, space, text};
use iced::{Element, Fill};

const ROW: u32 = 19;

impl Studio {
    /// The text the compiler emitted, file by file, with the build state.
    /// `None` while nothing has been compiled.
    pub(in crate::studio) fn generated_source(&self) -> Option<Element<'_, Message>> {
        let generated = self.build.generated.as_ref()?;
        let mono = iced::Font::with_name("Consolas");
        let files = uniform(generated.files.iter().enumerate().map(|(index, file)| {
            let name = match file.path.rsplit(['/', '\\']).next() {
                Some(tail) => tail,
                None => &file.path,
            };
            chip(
                name,
                Some(Message::Build(Msg::File(index))),
                index == self.build.file,
            )
        }))
        .spacing(4);
        let shown = generated.files.get(self.build.file)?;
        let rows: Vec<&str> = shown.text.lines().collect();
        let range = visible_rows(rows.len(), self.dock_scroll, ROW);
        let mut numbers = column![].spacing(3);
        let mut code = column![].spacing(3);
        if range.start > 0 {
            let skipped = (range.start as u32 * ROW).saturating_sub(3) as f32;
            numbers = numbers.push(space::vertical().height(skipped));
            code = code.push(space::vertical().height(skipped));
        }
        for (offset, held) in rows.iter().enumerate().skip(range.start).take(range.len()) {
            numbers = numbers.push(
                text(offset + 1)
                    .font(mono)
                    .size(12)
                    .color(theme::colors().muted)
                    .height(16),
            );
            code = code.push(
                text(*held)
                    .font(mono)
                    .size(12)
                    .wrapping(iced::widget::text::Wrapping::None)
                    .height(16),
            );
        }
        if range.end < rows.len() {
            let rest = ((rows.len() - range.end) as u32 * ROW).saturating_sub(3) as f32;
            numbers = numbers.push(space::vertical().height(rest));
        }
        let body =
            scrollable(container(row![container(numbers).padding([0, 12]), code]).padding([10, 0]))
                .id(DOCK_SCROLL_ID)
                .on_scroll(scroll(DockTab::Source, self.workspace.active))
                .height(Fill)
                .width(Fill);
        let side = column![
            text("Generated Rust").size(13),
            property("Language", "Rust (GDExtension)"),
            property("Target", "Godot 4.8"),
            property(
                "Profile",
                self.build.profile_label().trim_end_matches(" ▾").trim()
            ),
            row![
                text("Files").size(12).color(theme::colors().muted),
                space::horizontal(),
                text(generated.files.len()).size(12)
            ],
            row![
                text("State").size(12).color(theme::colors().muted),
                space::horizontal(),
                text(self.build_label())
                    .size(12)
                    .color(theme::colors().accent)
            ],
        ]
        .spacing(8);
        Some(
            column![
                container(files).padding([6, 10]),
                row![
                    body,
                    container(space::vertical()).width(1).style(theme::divider),
                    container(side).width(239).padding(12),
                ]
                .height(Fill),
            ]
            .into(),
        )
    }

    /// What the last compile or build reported, each line leading to its node.
    pub(in crate::studio) fn output_view(&self) -> Element<'_, Message> {
        let mut entries = column![
            text(self.status).size(12),
            icon_action(
                Icon::Stop,
                "Cancel build",
                self.build.building().then_some(Message::Build(Msg::Cancel)),
                false,
                false
            ),
        ]
        .spacing(6);
        entries = entries.push(self.output_filters());
        if self.authoring.blocked.is_some() {
            let open = Some(Message::Authoring(crate::studio::authoring::Msg::Open));
            entries = entries.push(action("Set up authoring", open).padding([4, 10]));
        }
        let filter = self.build.filter;
        let (shown, left) = listed(&self.build.lines, filter);
        for held in shown {
            entries = entries.push(output_line(held));
        }
        if left > 0 {
            let many = [&left.to_string(), " more lines are not listed"].concat();
            entries = entries.push(text(many).size(12).color(theme::colors().muted));
        }
        let live = self.run.live.iter();
        for held in live.filter(|held| filter.shows(Group::of(held.level))) {
            entries = entries.push(output_line(held));
        }
        let lines = scrollable(container(entries).padding([4, 10]))
            .height(Fill)
            .width(Fill);
        // While the game runs the newest line stays in view.
        if self.run.live.is_empty() {
            lines.into()
        } else {
            lines.anchor_bottom().into()
        }
    }

    /// What the output counts, and a switch for each group of levels it holds.
    /// One that is off stays, so that it can be turned on again.
    fn output_filters(&self) -> Element<'_, Message> {
        let mut held = row![].spacing(8).align_y(iced::alignment::Vertical::Center);
        if let Some(counted) = summary(&self.build.lines) {
            held = held.push(text(counted).size(12));
        }
        let found = Group::ALL.into_iter().filter(|group| {
            let mut lines = self.build.lines.iter().chain(&self.run.live);
            !self.build.filter.shows(*group) || lines.any(|line| Group::of(line.level) == *group)
        });
        let switches = uniform(found.map(|group| {
            let toggle = Some(Message::Build(Msg::Show(group)));
            chip(group.label(), toggle, self.build.filter.shows(group))
        }));
        held.push(switches.spacing(8)).into()
    }
}

fn output_line(held: &Line) -> Element<'_, Message> {
    let color = match held.level {
        Level::Error => theme::colors().red,
        Level::Warning => theme::colors().warning,
        Level::Note | Level::Help => theme::colors().accent,
    };
    let label = match held.level {
        Level::Error => "error",
        Level::Warning => "warning",
        Level::Note => "note",
        Level::Help => "help",
    };
    let go = held.target.map(Target::message);
    row![
        text(label).size(11).color(color).width(54),
        result_row(&held.text, go, false),
    ]
    .spacing(8)
    .into()
}
