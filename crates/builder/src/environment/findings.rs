//! What the machine lacks, told so that it can be put right.

use crate::run::Failure;

/// A part of the machine that authoring needs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Component {
    Rustup,
    Rust,
    Cargo,
    Linker,
    SystemLibraries,
    Godot,
    Disk,
    ExportTemplates,
    Dependencies,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FindingKind {
    Missing,
    Incompatible,
    Unusable,
    InsufficientSpace,
    Unverified,
}

#[derive(Clone, Debug)]
pub struct Finding {
    pub component: Component,
    pub kind: FindingKind,
    pub detail: String,
}

impl Finding {
    pub(crate) fn new(component: Component, kind: FindingKind, detail: impl Into<String>) -> Self {
        Self {
            component,
            kind,
            detail: detail.into(),
        }
    }
}

/// Why no environment can be used: the machine lacks something, or asking it
/// could not be done.
#[derive(Debug)]
pub(crate) enum Refusal {
    Lacks(Vec<Finding>),
    Failed(Failure),
}

impl From<Failure> for Refusal {
    fn from(failure: Failure) -> Self {
        Self::Failed(failure)
    }
}

impl From<std::io::Error> for Refusal {
    fn from(error: std::io::Error) -> Self {
        Self::Failed(Failure::Process(error))
    }
}

impl From<Finding> for Refusal {
    fn from(finding: Finding) -> Self {
        Self::Lacks(vec![finding])
    }
}

/// Both answers, or everything the two say is lacking.
pub(super) fn both<A, B>(
    first: Result<A, Refusal>,
    second: Result<B, Refusal>,
) -> Result<(A, B), Refusal> {
    match (first, second) {
        (Ok(first), Ok(second)) => Ok((first, second)),
        (Err(Refusal::Lacks(mut found)), Err(Refusal::Lacks(more))) => {
            found.extend(more);
            Err(Refusal::Lacks(found))
        }
        (Err(refused), _) | (_, Err(refused)) => Err(refused),
    }
}
