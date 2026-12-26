//! The Inspector form of the document itself.

use super::{act, field, muted, section};
use crate::studio::declare::Act;
use crate::studio::{Message, Studio};
use iced::widget::{checkbox, column, text_input};
use iced::{Element, Fill};
use visual::semantic::LIBRARY;

/// What marking a document as a tool changes.
const TOOL: &str = "It is built apart and the game never has it. Its functions that give no result are in Tools > Run Tool, which asks for their parameters. Setting a property of a node or resource plans the change: the run shows the plan and applies it whole, and Tools > Tool History can undo it.";

impl Studio {
    /// What the document is to the project it belongs to.
    pub(in crate::studio::view::panels) fn document_form(&self) -> Element<'_, Message> {
        let Some(authoring) = self.authoring() else {
            return column![].into();
        };
        let settings = &authoring.symbols().settings;
        let named = settings.library.as_deref().map_or("", |name| name);
        let typed = self
            .declarations
            .library
            .as_deref()
            .map_or(named, |text| text);
        let exclude = |excluded| act(Act::Exclude(excluded));
        let tool = |tool| act(Act::Tool(tool));
        column![
            section("Document"),
            field(
                "Functions class",
                crate::access::field(
                    "Functions class",
                    text_input(LIBRARY, typed)
                        .on_input(|text| act(Act::Library(text)))
                        .on_submit(act(Act::CommitLibrary))
                        .padding([6, 8])
                        .size(12)
                        .width(Fill),
                ),
            ),
            field(
                "Editor tool",
                crate::access::check(
                    "Editor tool",
                    settings.tool,
                    Some(tool(!settings.tool)),
                    checkbox(settings.tool).size(14).on_toggle(tool),
                ),
            ),
            settings.tool.then(|| muted(TOOL)),
            field(
                "Left out of builds",
                crate::access::check(
                    "Left out of builds",
                    settings.excluded,
                    Some(exclude(!settings.excluded)),
                    checkbox(settings.excluded).size(14).on_toggle(exclude),
                ),
            ),
        ]
        .spacing(10)
        .into()
    }
}
