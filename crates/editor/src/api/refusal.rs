//! Why a request was not done: a code to act on and words for a person.

use super::contract::{object, text};
use builder::Json;

/// Why a request was not done.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Code {
    Malformed,
    UnsupportedVersion,
    UnknownVerb,
    PayloadTooLarge,
    PermissionDenied,
    OutsideProject,
    Protected,
    NotAProject,
    NotFound,
    Unreadable,
    StaleRevision,
    Untrusted,
    /// The document's own command refused an edit.
    EditRefused,
    AlreadyExists,
    /// What was asked takes something away and did not say it may.
    ConfirmationRequired,
    WriteFailed,
    /// The work was stopped and what it had started was killed.
    Cancelled,
    /// The build or the publication ended without what was asked.
    BuildFailed,
    /// An earlier change of the files was cut off and cannot be settled.
    RecoveryRequired,
    /// The tool of the project ended without a proposal.
    ToolFailed,
    /// A manifest of an extension is broken or was removed.
    InvalidManifest,
}

impl Code {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Malformed => "malformed_request",
            Self::UnsupportedVersion => "unsupported_version",
            Self::UnknownVerb => "unknown_verb",
            Self::PayloadTooLarge => "payload_too_large",
            Self::PermissionDenied => "permission_denied",
            Self::OutsideProject => "outside_project",
            Self::Protected => "protected_path",
            Self::NotAProject => "not_a_project",
            Self::NotFound => "not_found",
            Self::Unreadable => "unreadable",
            Self::StaleRevision => "stale_revision",
            Self::Untrusted => "untrusted_project",
            Self::EditRefused => "edit_refused",
            Self::AlreadyExists => "already_exists",
            Self::ConfirmationRequired => "confirmation_required",
            Self::WriteFailed => "write_failed",
            Self::Cancelled => "cancelled",
            Self::BuildFailed => "build_failed",
            Self::RecoveryRequired => "recovery_required",
            Self::ToolFailed => "tool_failed",
            Self::InvalidManifest => "invalid_manifest",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Refusal {
    pub(crate) code: Code,
    /// For a person. What to do is told by the code.
    pub(crate) message: String,
}

impl Refusal {
    pub(crate) fn new(code: Code, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    pub(crate) fn json(&self) -> Json {
        object([
            ("code", text(self.code.name())),
            ("message", text(&self.message)),
        ])
    }
}
