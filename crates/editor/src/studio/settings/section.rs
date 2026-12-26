//! Which section of the preferences is shown.

use super::Form;
use crate::studio::Studio;
use crate::studio::files::Dialog;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Section {
    /// Where the engine field is, so the one the preferences open on.
    #[default]
    General,
    Appearance,
    Authoring,
}

impl Section {
    pub const ALL: [Self; 3] = [Self::General, Self::Appearance, Self::Authoring];

    pub const fn name(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Appearance => "Appearance",
            Self::Authoring => "Authoring",
        }
    }
}

impl Form {
    pub const fn section(&self) -> Section {
        self.section
    }

    /// Filled anew, it goes on showing what `shown` did.
    pub(super) fn keeping(mut self, shown: &Self) -> Self {
        self.section = shown.section;
        self
    }
}

impl Studio {
    /// Does nothing when the preferences are not what is open.
    pub(super) fn show_section(&mut self, section: Section) {
        if let Some(Dialog::Settings(form)) = &mut self.files.dialog {
            form.section = section;
        }
    }
}
