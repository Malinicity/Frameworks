//! Entries of the nested menus.

use super::{A, C, Entry, F, GC, Submenu};
use crate::graph::{Arrangement, CameraAction};
use crate::studio::{Reach, Studio};
use builder::Profile;
use std::borrow::Cow;

impl Studio {
    /// The entries of a nested menu; those of Run Tool are the tools of the last build.
    pub(super) fn nested(&self, menu: Submenu) -> Cow<'static, [Entry]> {
        if menu != Submenu::RunTool {
            return Cow::Borrowed(subentries(menu));
        }
        let count = self.offered_tools().len();
        if count == 0 {
            return Cow::Owned(Vec::from([A(self.no_tools(), None)]));
        }
        Cow::Owned((0..count).map(Entry::Tool).collect())
    }

    /// Why no tool is offered.
    pub(in crate::studio) fn no_tools(&self) -> &'static str {
        if self.build.product.is_none() {
            "Build the project to list its tools"
        } else {
            "The last build has no tools"
        }
    }
}

pub(super) fn subentries(menu: Submenu) -> &'static [Entry] {
    match menu {
        Submenu::Graphs => &[
            A("New Graph…", Some(C::Graph(GC::New))),
            A("Rename Graph…", Some(C::Graph(GC::Rename(None)))),
            A("Duplicate Graph", Some(C::Graph(GC::Duplicate(None)))),
            A("Delete Graph…", Some(C::Graph(GC::Delete(None)))),
        ],
        Submenu::Export => &[
            A("Rust Native Debug…", Some(C::Export(Profile::Debug))),
            A("Rust Native Release…", Some(C::Export(Profile::Release))),
            A("Rust Source…", Some(C::File(F::ExportSource))),
            A("Graph Document…", Some(C::File(F::ExportDocument))),
        ],
        Submenu::Align => &[
            A("Align Left", Some(C::Arrange(Arrangement::Left))),
            A("Align Center", Some(C::Arrange(Arrangement::Center))),
            A("Align Right", Some(C::Arrange(Arrangement::Right))),
            A("Align Top", Some(C::Arrange(Arrangement::Top))),
            A("Align Middle", Some(C::Arrange(Arrangement::Middle))),
            A("Align Bottom", Some(C::Arrange(Arrangement::Bottom))),
            A(
                "Distribute Horizontally",
                Some(C::Arrange(Arrangement::Horizontal)),
            ),
            A(
                "Distribute Vertically",
                Some(C::Arrange(Arrangement::Vertical)),
            ),
            A(
                "Straighten Connections",
                Some(C::Arrange(Arrangement::Straighten)),
            ),
        ],
        Submenu::Connections => &[
            A("Connect Pins…", Some(C::ConnectPins)),
            A(
                "Select Next Node",
                Some(C::CycleNode {
                    reverse: false,
                    extend: false,
                }),
            ),
            A(
                "Add Next Node to Selection",
                Some(C::CycleNode {
                    reverse: false,
                    extend: true,
                }),
            ),
            A("Disconnect Selection", Some(C::DisconnectSelected)),
            A("Disconnect All Selected Pins", Some(C::DisconnectSelected)),
        ],
        Submenu::Select => &[
            A("All", Some(C::SelectAll)),
            A("Invert", Some(C::SelectLinked(Reach::Invert))),
            A("Add Upstream", Some(C::SelectLinked(Reach::Upstream))),
            A("Add Downstream", Some(C::SelectLinked(Reach::Downstream))),
        ],
        Submenu::Zoom => &[
            A("Zoom In", Some(C::Camera(CameraAction::ZoomIn))),
            A("Zoom Out", Some(C::Camera(CameraAction::ZoomOut))),
            A("Reset Zoom", Some(C::Camera(CameraAction::Reset))),
            A("Frame All", Some(C::Camera(CameraAction::FrameAll))),
        ],
        // The tools are of a build: see `Studio::nested`.
        Submenu::RunTool => &[],
    }
}
