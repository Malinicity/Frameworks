//! What one part of the interface says about itself during a walk.

use crate::studio::Message;
use accesskit::Role;

#[derive(Debug)]
pub struct Info {
    pub role: Role,
    /// The accessible name. A control without one is named by its text.
    pub name: Option<String>,
    pub enabled: bool,
    pub checked: Option<bool>,
    pub press: Option<Message>,
    /// The values of a choice, each with the message that takes it.
    pub options: Vec<(String, Message)>,
}

impl Mark {
    pub fn open(info: Info) -> Self {
        Self::Open(Some(Box::new(info)))
    }
}

impl Info {
    pub fn new(role: Role) -> Self {
        Self {
            role,
            name: None,
            enabled: true,
            checked: None,
            press: None,
            options: Vec::new(),
        }
    }

    pub fn named(mut self, name: &str) -> Self {
        self.name = Some(String::from(name));
        self
    }

    pub fn pressing(mut self, message: Option<Message>) -> Self {
        self.enabled = message.is_some();
        self.press = message;
        self
    }
}

/// Sent through `Operation::custom` around the content it describes.
#[derive(Debug)]
pub enum Mark {
    Open(Option<Box<Info>>),
    Close,
}
