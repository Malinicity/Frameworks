//! What the trace and the profiler share: a long list under a heading that
//! stays in place.

use crate::studio::view::panels::dock::{scroll, visible_rows};
use crate::studio::{DOCK_SCROLL_ID, DockTab, Message, Studio};
use crate::theme;
use iced::widget::{column, container, row, scrollable, space, text};
use iced::{Element, Fill};

/// How high one line of a list is.
pub(super) const ROW: u32 = 28;
const NOT_RECORDED: &str =
    "Nothing is recorded. A run of a Debug build records it; a release build records none.";

/// The distance `count` lines take.
fn skipped<'a>(count: usize) -> Element<'a, Message> {
    space::vertical()
        .height(count.saturating_mul(ROW as usize) as f32)
        .into()
}

pub(super) fn said<'a>(words: impl text::IntoFragment<'a>) -> Element<'a, Message> {
    text(words).size(12).color(theme::colors().muted).into()
}

/// One cell of a line, `width` wide.
pub(super) fn cell<'a>(words: impl text::IntoFragment<'a>, width: u32) -> Element<'a, Message> {
    container(text(words).size(12)).width(width).into()
}

impl Studio {
    /// Why a list of what a run records is empty.
    pub(super) fn nothing_recorded(&self, yet: &'static str) -> Element<'_, Message> {
        let why = if self.run.traced.recorded {
            yet
        } else {
            NOT_RECORDED
        };
        said(why)
    }

    /// `heading` over the `count` lines that `line` draws, of which only
    /// those in view are.
    pub(super) fn recorded_list<'a>(
        &'a self,
        heading: Element<'a, Message>,
        count: usize,
        line: impl Fn(usize) -> Option<Element<'a, Message>>,
    ) -> Element<'a, Message> {
        let range = visible_rows(count, self.dock_scroll, ROW);
        let mut lines = column![];
        if range.start > 0 {
            lines = lines.push(skipped(range.start));
        }
        for at in range.clone() {
            if let Some(held) = line(at) {
                let held = row![held]
                    .height(ROW)
                    .align_y(iced::alignment::Vertical::Center);
                lines = lines.push(held.clip(true));
            }
        }
        if range.end < count {
            lines = lines.push(skipped(count - range.end));
        }
        let body = scrollable(container(lines).padding([0, 12]).width(Fill))
            .id(DOCK_SCROLL_ID)
            .on_scroll(scroll(DockTab::Debugger, self.workspace.active))
            .height(Fill)
            .width(Fill);
        column![container(heading).padding([6, 12]), body]
            .height(Fill)
            .into()
    }
}
