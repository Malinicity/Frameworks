//! The tools of a project, which a build makes beside its game and Frameworks runs itself.

use super::Stage;
use crate::studio::Studio;
use builder::Generation;
use compiler::{Generated, LeftOut, Tool};
use std::sync::Arc;

/// What a request knows of the tools of its project.
#[derive(Clone, Debug, Default)]
pub enum Kit {
    /// It was about one document, and says nothing of the rest.
    #[default]
    Unknown,
    /// The project has none.
    None,
    Built(Box<Generation>, Arc<Generated>),
}

/// A document of tools has no game to run in.
pub(super) const ALONE: &str = "This document holds tools. Save it in the project chosen in Preferences and build: Tools > Resource Tools runs them";

impl Kit {
    /// What may be run of a build: nothing of one that no longer answers what was asked.
    pub(super) fn admitted(self, still: bool) -> Self {
        if still { self } else { Self::Unknown }
    }

    /// The files the tools name, which the run of one reads.
    pub fn loads(&self) -> Vec<String> {
        match self {
            Self::Built(_, generated) => generated.loads.clone(),
            Self::Unknown | Self::None => Vec::new(),
        }
    }

    /// Whether the library of the tools links the cores.
    pub fn cores(&self) -> bool {
        matches!(self, Self::Built(_, generated) if !generated.cores.is_empty())
    }

    /// The tools a build offers, with what each asks for, in a stable order.
    pub fn offered(&self) -> Vec<Tool> {
        match self {
            Self::Built(_, generated) => generated.offered.clone(),
            Self::Unknown | Self::None => Vec::new(),
        }
    }

    /// The functions of that build that are no tools, with why.
    pub fn left_out(&self) -> Vec<LeftOut> {
        match self {
            Self::Built(_, generated) => generated.left_out.clone(),
            Self::Unknown | Self::None => Vec::new(),
        }
    }
}

impl Studio {
    /// The tools of the build that is current for the project, when no other build is being
    /// published over it: no other one is run.
    pub(in crate::studio) fn admitted_kit(&self) -> Option<&Generation> {
        if self.build.publishing() || !self.product_current() {
            return None;
        }
        match &self.build.product.as_ref()?.tools {
            Kit::Built(generation, _) => Some(generation),
            Kit::Unknown | Kit::None => None,
        }
    }
}

impl super::State {
    /// Whether a library is being activated or installed.
    pub(in crate::studio) fn publishing(&self) -> bool {
        let stage = self.job.as_ref().map(|job| &job.stage);
        matches!(stage, Some(Stage::Committing(_) | Stage::Installing))
    }
}

#[cfg(test)]
mod tests {
    use super::Kit;

    #[test]
    fn a_build_that_was_superseded_leaves_no_tools_to_run() {
        assert!(matches!(Kit::None.admitted(true), Kit::None));
        assert!(matches!(Kit::None.admitted(false), Kit::Unknown));
    }
}
