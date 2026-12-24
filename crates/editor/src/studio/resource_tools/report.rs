//! Going from a row of a report to what it is about: a scene is opened in the panel of scenes,
//! any other file is shown among those of the project. The report is kept for the next opening.

use super::{Msg, compose};
use crate::studio::assets::{self, Sort};
use crate::studio::tabs::DockTab;
use crate::studio::{Message, Studio};
use iced::Task;

const STAGED: &str = "Apply or discard the staged edits of the other scene first";

fn is_scene(asset: &str) -> bool {
    let lower = asset.to_ascii_lowercase();
    lower.ends_with(".tscn") || lower.ends_with(".scn")
}

impl Studio {
    pub(super) fn lead(&mut self, at: usize) -> Task<Message> {
        let row = self.resources.report.get(at);
        let Some(asset) = row.and_then(|row| row.asset.clone()) else {
            return Task::none();
        };
        self.files.dialog = None;
        if !is_scene(&asset) {
            let shown = self.update(Message::Assets(assets::Msg::Pick(Sort::Resources)));
            let filtered = self.update(Message::Assets(assets::Msg::Filter(asset)));
            return Task::batch([shown, filtered]);
        }
        let opened = self.update(Message::Dock(DockTab::Scene));
        let choose = Msg::Compose(compose::Msg::Scene(asset.clone()));
        let chosen = self.update(Message::ResourceTools(choose));
        let composed = self.composition().and_then(|state| state.scene.as_ref());
        if composed.is_some_and(|held| *held != asset) {
            self.status = STAGED;
        }
        Task::batch([opened, chosen])
    }
}
