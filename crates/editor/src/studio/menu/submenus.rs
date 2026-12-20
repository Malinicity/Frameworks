//! Entries of the nested menus.

use super::{A, C, Entry, GC, Submenu};
use crate::graph::{Arrangement, CameraAction};
use crate::studio::Reach;
use builder::Profile;

pub(super) fn subentries(menu: Submenu) -> &'static [Entry] {
    match menu {
        Submenu::Graphs => &[
            A("New Graph…", "Ctrl+Shift+N", Some(C::Graph(GC::New))),
            A(
                "Rename Graph…",
                "Ctrl+Shift+R",
                Some(C::Graph(GC::Rename(None))),
            ),
            A(
                "Duplicate Graph",
                "Ctrl+Shift+D",
                Some(C::Graph(GC::Duplicate(None))),
            ),
            A(
                "Delete Graph…",
                "Ctrl+Shift+Del",
                Some(C::Graph(GC::Delete(None))),
            ),
        ],
        Submenu::Export => &[
            A("Rust Native Debug…", "", Some(C::Export(Profile::Debug))),
            A(
                "Rust Native Release…",
                "",
                Some(C::Export(Profile::Release)),
            ),
            A("Rust Source…", "", None),
            A("Graph Document…", "", None),
        ],
        Submenu::Align => &[
            A("Align Left", "", Some(C::Arrange(Arrangement::Left))),
            A("Align Center", "", Some(C::Arrange(Arrangement::Center))),
            A("Align Right", "", Some(C::Arrange(Arrangement::Right))),
            A("Align Top", "", Some(C::Arrange(Arrangement::Top))),
            A("Align Middle", "", Some(C::Arrange(Arrangement::Middle))),
            A("Align Bottom", "", Some(C::Arrange(Arrangement::Bottom))),
            A(
                "Distribute Horizontally",
                "",
                Some(C::Arrange(Arrangement::Horizontal)),
            ),
            A(
                "Distribute Vertically",
                "",
                Some(C::Arrange(Arrangement::Vertical)),
            ),
            A(
                "Straighten Connections",
                "Q",
                Some(C::Arrange(Arrangement::Straighten)),
            ),
        ],
        Submenu::Connections => &[
            A("Connect Pins…", "Ctrl+L", Some(C::ConnectPins)),
            A(
                "Select Next Node",
                "PgDn",
                Some(C::CycleNode {
                    reverse: false,
                    extend: false,
                }),
            ),
            A(
                "Add Next Node to Selection",
                "Shift+PgDn",
                Some(C::CycleNode {
                    reverse: false,
                    extend: true,
                }),
            ),
            A("Disconnect Selection", "", Some(C::DisconnectSelected)),
            A(
                "Disconnect All Selected Pins",
                "",
                Some(C::DisconnectSelected),
            ),
        ],
        Submenu::Select => &[
            A("All", "Ctrl+A", Some(C::SelectAll)),
            A("Invert", "", Some(C::SelectLinked(Reach::Invert))),
            A("Add Upstream", "", Some(C::SelectLinked(Reach::Upstream))),
            A(
                "Add Downstream",
                "",
                Some(C::SelectLinked(Reach::Downstream)),
            ),
        ],
        Submenu::Zoom => &[
            A("Zoom In", "", Some(C::Camera(CameraAction::ZoomIn))),
            A("Zoom Out", "", Some(C::Camera(CameraAction::ZoomOut))),
            A("Reset Zoom", "", Some(C::Camera(CameraAction::Reset))),
            A("Frame All", "", Some(C::Camera(CameraAction::FrameAll))),
        ],
    }
}
