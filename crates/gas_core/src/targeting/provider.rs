//! When an aim counts. The host does the aiming and shows the preview.

use crate::signals::TargetData;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Confirmation {
    /// The first preview worth taking is the answer.
    Instant,
    #[default]
    UserConfirmed,
    Custom,
    /// Every confirmation is an answer, and the aim goes on.
    CustomMulti,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProviderState {
    #[default]
    Idle,
    Previewing,
    Confirmed,
    Cancelled,
}

#[derive(Debug, Default)]
pub struct TargetProvider {
    confirmation: Confirmation,
    state: ProviderState,
    previewed: TargetData,
}

impl TargetProvider {
    pub fn new(confirmation: Confirmation) -> Self {
        Self {
            confirmation,
            ..Self::default()
        }
    }

    pub fn state(&self) -> ProviderState {
        self.state
    }

    pub fn previewed(&self) -> &TargetData {
        &self.previewed
    }

    pub fn is_choosing(&self) -> bool {
        self.state == ProviderState::Previewing
    }

    pub fn begin(&mut self) {
        if self.state == ProviderState::Idle {
            self.state = ProviderState::Previewing;
            self.previewed.clear();
        }
    }

    /// Show what is aimed at now. Answers with it when that confirms at once.
    pub fn preview(&mut self, data: TargetData) -> Option<TargetData> {
        if !self.is_choosing() {
            return None;
        }
        self.previewed = data;
        let worth = self.previewed.has_targets() || self.previewed.has_locations();
        if self.confirmation == Confirmation::Instant && worth {
            return self.confirm();
        }
        None
    }

    pub fn confirm(&mut self) -> Option<TargetData> {
        if !self.is_choosing() {
            return None;
        }
        if self.confirmation == Confirmation::CustomMulti {
            return Some(std::mem::take(&mut self.previewed));
        }
        self.state = ProviderState::Confirmed;
        Some(self.previewed.clone())
    }

    /// False if it was already over.
    pub fn cancel(&mut self) -> bool {
        if matches!(
            self.state,
            ProviderState::Confirmed | ProviderState::Cancelled
        ) {
            return false;
        }
        self.state = ProviderState::Cancelled;
        true
    }
}
