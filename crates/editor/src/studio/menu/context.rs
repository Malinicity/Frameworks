use super::{A, C, D, Entry};
use crate::graph::{CameraAction, ContextRequest, ContextTarget};
use crate::studio::navigate::Go;
use crate::studio::{DockTab, FrameAction, Message, Place, Studio, WireAct};

fn place(request: ContextRequest) -> Place {
    Place {
        position: request.position,
        screen: request.screen,
    }
}

fn reroute(request: ContextRequest, link: visual::graph::Link) -> WireAct {
    WireAct::Reroute {
        tab: request.tab,
        revision: request.revision,
        link,
        place: place(request),
    }
}

fn insert(request: ContextRequest, link: visual::graph::Link) -> WireAct {
    WireAct::Insert {
        tab: request.tab,
        revision: request.revision,
        link,
        place: place(request),
    }
}
use iced::Element;
use iced::widget::container;
use visual::authoring::Extraction;
use visual::graph::{DisconnectScope, MembershipEdit};

impl Studio {
    pub(in crate::studio) fn context_panel(
        &self,
        request: ContextRequest,
        title_height: f32,
    ) -> Element<'_, Message> {
        let entries: [Entry; 14];
        let place = place(request);
        let visible = match request.target {
            ContextTarget::Canvas => {
                entries = [
                    A("Add Node…", "", Some(C::AddHere(request.position))),
                    A("Paste", "Ctrl+V", Some(C::Paste(Some(request.position)))),
                    D,
                    A("Frame All", "", Some(C::Camera(CameraAction::FrameAll))),
                    A("Validate Graph", "", Some(C::Validate)),
                    A(
                        "Add Bookmark…",
                        "",
                        Some(C::Go(Go::Mark(Some(request.position)))),
                    ),
                    D,
                    D,
                    D,
                    D,
                    D,
                    D,
                    D,
                    D,
                ];
                6
            }
            ContextTarget::Frame(id) => {
                entries = [
                    A("Rename…", "", Some(C::Frame(id, FrameAction::Rename))),
                    A(
                        "Frame Selection",
                        "",
                        Some(C::Frame(id, FrameAction::Focus)),
                    ),
                    A(
                        "Select Contents",
                        "",
                        Some(C::Frame(id, FrameAction::Contents)),
                    ),
                    D,
                    A(
                        "Attach Selection",
                        "",
                        Some(C::Frame(
                            id,
                            FrameAction::Membership(MembershipEdit::Attach),
                        )),
                    ),
                    A(
                        "Detach Selection",
                        "",
                        Some(C::Frame(
                            id,
                            FrameAction::Membership(MembershipEdit::Detach),
                        )),
                    ),
                    D,
                    A("Delete Frame", "", Some(C::Frame(id, FrameAction::Delete))),
                    D,
                    D,
                    D,
                    D,
                    D,
                    D,
                ];
                8
            }
            ContextTarget::Node(id) => {
                entries = [
                    A("Find References", "", Some(C::Dock(DockTab::References))),
                    A(
                        "Frame Selection",
                        "",
                        Some(C::Camera(CameraAction::FrameSelection)),
                    ),
                    D,
                    A("Copy", "Ctrl+C", Some(C::Copy)),
                    A("Cut", "Ctrl+X", Some(C::Cut)),
                    A("Duplicate", "Ctrl+D", Some(C::Duplicate)),
                    A("Delete", "Del", Some(C::Delete)),
                    A(
                        "Delete and Reconnect…",
                        "",
                        Some(C::Wire(WireAct::Bridge(id, place))),
                    ),
                    A("Toggle Enabled", "", Some(C::ToggleEnabled)),
                    A("Disconnect All", "", Some(C::DisconnectSelected)),
                    A("Collapse Nodes", "", Some(C::Extract(Extraction::Collapse))),
                    A(
                        "Extract to Function",
                        "",
                        Some(C::Extract(Extraction::Function)),
                    ),
                    A("Extract to Macro", "", Some(C::Extract(Extraction::Macro))),
                    A("Expand Node", "", Some(C::Expand)),
                ];
                14
            }
            ContextTarget::Input(endpoint) | ContextTarget::Output(endpoint) => {
                let command = match request.target {
                    ContextTarget::Input(_) => C::DisconnectAll(DisconnectScope::Input(endpoint)),
                    _ => C::DisconnectAll(DisconnectScope::Output(endpoint)),
                };
                entries = [
                    A("Disconnect Pin", "", Some(command)),
                    A("Find References", "", Some(C::Dock(DockTab::References))),
                    A(
                        "Frame Selection",
                        "",
                        Some(C::Camera(CameraAction::FrameSelection)),
                    ),
                    D,
                    D,
                    D,
                    D,
                    D,
                    D,
                    D,
                    D,
                    D,
                    D,
                    D,
                ];
                3
            }
            ContextTarget::Wire(link) => {
                entries = [
                    A("Disconnect Wire", "", Some(C::Unlink(link.from, link.to))),
                    A("Add Reroute", "", Some(C::Wire(reroute(request, link)))),
                    A("Insert Node…", "", Some(C::Wire(insert(request, link)))),
                    A("Find References", "", Some(C::Dock(DockTab::References))),
                    A(
                        "Frame Target",
                        "",
                        Some(C::Camera(CameraAction::FrameSelection)),
                    ),
                    D,
                    D,
                    D,
                    D,
                    D,
                    D,
                    D,
                    D,
                    D,
                ];
                5
            }
        };
        let slice = match entries.get(..visible) {
            Some(slice) => slice,
            None => entries.as_slice(),
        };
        container(self.entry_panel(slice, None))
            .padding(iced::Padding {
                left: request.screen.x.max(0.0),
                top: (request.screen.y - title_height).max(0.0),
                ..Default::default()
            })
            .into()
    }
}
