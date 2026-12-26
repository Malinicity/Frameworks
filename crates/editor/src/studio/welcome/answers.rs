//! Which messages of the hub are answers of its work. Every one is placed by
//! name, so a message added later does not compile until it is placed.

use super::{Msg, adopt, choose, create};

impl Msg {
    /// Whether work reports this, and no user did it.
    pub(in crate::studio) const fn is_answer(&self) -> bool {
        match self {
            Self::Answered(..)
            | Self::Projects(_)
            | Self::Noted(_)
            | Self::ListReset(_)
            | Self::Examined(..)
            | Self::Confirmed(..) => true,
            Self::Form(message) => match message {
                create::Msg::Catalog(_) | create::Msg::Done(..) => true,
                create::Msg::Name(_)
                | create::Msg::Template(_)
                | create::Msg::Create
                | create::Msg::Retry
                | create::Msg::Revise => false,
            },
            Self::Choice(message) => match message {
                choose::Msg::Verified(..) | choose::Msg::Written(..) => true,
                choose::Msg::Choose(_) | choose::Msg::Confirm => false,
            },
            Self::Review(message) => match message {
                adopt::Msg::Inspected(..) | adopt::Msg::Written(..) | adopt::Msg::Reported(..) => {
                    true
                }
                adopt::Msg::Workspace(_)
                | adopt::Msg::Skeletons(_)
                | adopt::Msg::Report(_)
                | adopt::Msg::Page(_)
                | adopt::Msg::Confirm => false,
            },
            Self::Ask(_)
            | Self::Retry
            | Self::Home
            | Self::New
            | Self::Locate(_)
            | Self::ChooseParent
            | Self::PrepareCatalog
            | Self::ChooseDocument(_)
            | Self::Cancel
            | Self::Resume
            | Self::Recover
            | Self::TrustAndOpen
            | Self::OpenSafe
            | Self::TrustProject
            | Self::Filter(_)
            | Self::Pick(_)
            | Self::TileMenu(_)
            | Self::Pin(..)
            | Self::Forget(_)
            | Self::ResetList => false,
        }
    }
}
