use super::{A, C, D, Entry};
use crate::graph::{CameraAction, ContextRequest, ContextTarget};
use crate::studio::{DockTab, Message, Studio};
use iced::Element;
use iced::widget::container;
use visual::graph::DisconnectScope;

impl Studio {
    pub(in crate::studio) fn context_panel(&self, request: ContextRequest, title_height: f32) -> Element<'_, Message> {
        let entries: [Entry; 9];
        let visible = match request.target {
            ContextTarget::Canvas => {
                entries = [
                    A("Add Node…", "", Some(C::AddHere(request.position))),
                    A("Paste", "Ctrl+V", Some(C::Paste(Some(request.position)))),
                    D,
                    A("Frame All", "", Some(C::Camera(CameraAction::FrameAll))),
                    A("Validate Graph", "", Some(C::Validate)),
                    D, D, D, D,
                ];
                5
            }
            ContextTarget::Frame(_) => {
                entries = [
                    A("Rename…", "F2", Some(C::Rename)),
                    A("Frame Selection", "F", Some(C::Camera(CameraAction::FrameSelection))),
                    D,
                    A("Delete Frame", "Del", Some(C::Delete)),
                    D, D, D, D, D,
                ];
                4
            }
            ContextTarget::Node(_) => {
                entries = [
                    A("Find References", "", Some(C::Dock(DockTab::References))),
                    A("Frame Selection", "", Some(C::Camera(CameraAction::FrameSelection))),
                    D,
                    A("Copy", "Ctrl+C", Some(C::Copy)),
                    A("Cut", "Ctrl+X", Some(C::Cut)),
                    A("Duplicate", "Ctrl+D", Some(C::Duplicate)),
                    A("Delete", "Del", Some(C::Delete)),
                    A("Toggle Enabled", "", Some(C::ToggleEnabled)),
                    A("Disconnect All", "", Some(C::DisconnectSelected)),
                ];
                9
            }
            ContextTarget::Input(endpoint) | ContextTarget::Output(endpoint) => {
                let command = match request.target {
                    ContextTarget::Input(_) => C::Disconnect(endpoint),
                    _ => C::DisconnectAll(DisconnectScope::Output(endpoint)),
                };
                entries = [
                    A("Disconnect Pin", "", Some(command)),
                    A("Find References", "", Some(C::Dock(DockTab::References))),
                    A("Frame Selection", "", Some(C::Camera(CameraAction::FrameSelection))),
                    D, D, D, D, D, D,
                ];
                3
            }
            ContextTarget::Wire(link) => {
                entries = [
                    A("Disconnect Wire", "", Some(C::Disconnect(link.to))),
                    A("Find References", "", Some(C::Dock(DockTab::References))),
                    A("Frame Target", "", Some(C::Camera(CameraAction::FrameSelection))),
                    D, D, D, D, D, D,
                ];
                3
            }
        };
        let slice = match entries.get(..visible) {
            Some(slice) => slice,
            None => entries.as_slice(),
        };
        container(self.entry_panel(slice))
            .padding(iced::Padding {
                left: request.screen.x.max(0.0),
                top: (request.screen.y - title_height).max(0.0),
                ..Default::default()
            })
            .into()
    }
}
