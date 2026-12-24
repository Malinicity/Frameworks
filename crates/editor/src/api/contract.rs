//! What goes in and what comes back, and how both are written. A request is one
//! JSON object with `version`, `id`, `verb` and optional `params`. An answer is
//! a receipt or a refusal, never words that have to be read to tell which.

use super::access::{Limits, Permission};
use super::check::Validated;
use super::compile::Compiled;
use super::edit::Edited;
use super::project::Project;
use super::query::Answer;
use crate::storage::Base;
use builder::{Json, parse_json};
use visual::document::DocumentId;

/// The version of requests and answers. A change that an adapter of this one
/// would read wrongly takes the next number.
pub(crate) const VERSION: u64 = 1;

/// The longest identity of a request.
const LONGEST_ID: usize = 128;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Verb {
    DescribeProject,
    ListGraphs,
    ListSymbols,
    ListNodes,
    /// What can be added to a graph, as the editor's Palette holds it.
    ListNodeKinds,
    ListPins,
    ListEdges,
    DescribeNode,
    DescribeSymbol,
    FindReferences,
    ReadDiagnostics,
    Validate,
    CreateDocument,
    EditDocument,
    /// What the compiler makes of the project. Nothing runs.
    Compile,
    /// The same, built into a library with Cargo and the engine.
    Build,
    /// The same, put in the project: the artifact is only written by this.
    Publish,
}

impl Verb {
    pub(crate) const ALL: [Self; 17] = [
        Self::DescribeProject,
        Self::ListGraphs,
        Self::ListSymbols,
        Self::ListNodes,
        Self::ListNodeKinds,
        Self::ListPins,
        Self::ListEdges,
        Self::DescribeNode,
        Self::DescribeSymbol,
        Self::FindReferences,
        Self::ReadDiagnostics,
        Self::Validate,
        Self::CreateDocument,
        Self::EditDocument,
        Self::Compile,
        Self::Build,
        Self::Publish,
    ];

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::DescribeProject => "describe_project",
            Self::ListGraphs => "list_graphs",
            Self::ListSymbols => "list_symbols",
            Self::ListNodes => "list_nodes",
            Self::ListNodeKinds => "list_node_kinds",
            Self::ListPins => "list_pins",
            Self::ListEdges => "list_edges",
            Self::DescribeNode => "describe_node",
            Self::DescribeSymbol => "describe_symbol",
            Self::FindReferences => "find_references",
            Self::ReadDiagnostics => "read_diagnostics",
            Self::Validate => "validate",
            Self::CreateDocument => "create_document",
            Self::EditDocument => "edit_document",
            Self::Compile => "compile",
            Self::Build => "build",
            Self::Publish => "publish",
        }
    }

    /// What a session needs for it, every one asked before anything is done.
    pub(crate) const fn permissions(self) -> &'static [Permission] {
        match self {
            Self::DescribeProject
            | Self::ListGraphs
            | Self::ListSymbols
            | Self::ListNodes
            | Self::ListNodeKinds
            | Self::ListPins
            | Self::ListEdges
            | Self::DescribeNode
            | Self::DescribeSymbol
            | Self::FindReferences
            | Self::ReadDiagnostics
            | Self::Validate => &[Permission::Read],
            Self::CreateDocument | Self::EditDocument => &[Permission::Edit],
            Self::Compile => &[Permission::Compile],
            Self::Build => &[Permission::Compile, Permission::Execute],
            Self::Publish => &[
                Permission::Compile,
                Permission::Execute,
                Permission::WriteArtifact,
            ],
        }
    }
}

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

/// The content of a file, as its length and hash. A document holds no revision
/// of its own, so this is the revision an edit expects to still find.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Revision(pub(crate) Base);

impl Revision {
    #[cfg(test)]
    pub(crate) fn of(bytes: &[u8]) -> Self {
        Self(Base::of(bytes))
    }

    pub(crate) fn json(self) -> Json {
        object([
            ("length", number(self.0.length)),
            ("hash", Json::Text(hex(u128::from(self.0.hash), 16))),
        ])
    }

    /// A revision as a request states the one it expects.
    pub(crate) fn read(held: &Json) -> Option<Self> {
        let length = u64::try_from(held.get("length")?.whole()?).ok()?;
        let digits = held.get("hash")?.text()?;
        let hash = u64::from_str_radix(digits, 16).ok()?;
        (digits.len() == 16).then_some(Self(Base { length, hash }))
    }
}

/// Which document, where it is and what it holds.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct DocumentStamp {
    pub(crate) id: DocumentId,
    /// Relative to the project, with `/`.
    pub(crate) path: String,
    pub(crate) revision: Revision,
}

impl DocumentStamp {
    /// Refuse when the document is no longer what the request was made from.
    pub(crate) fn expect(&self, revision: Revision) -> Result<(), Refusal> {
        if self.revision == revision {
            return Ok(());
        }
        let message = [&self.path, " changed since the revision that was expected"].concat();
        Err(Refusal::new(Code::StaleRevision, message))
    }

    pub(crate) fn json(&self) -> Json {
        object([
            ("path", text(&self.path)),
            ("document", identity(self.id)),
            ("revision", self.revision.json()),
        ])
    }
}

/// The identity of a document as every answer writes it.
pub(crate) fn identity(id: DocumentId) -> Json {
    Json::Text(hex(id.number(), 32))
}

/// A request that was read: what is asked, and not yet whether it may be.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Request {
    pub(crate) id: String,
    pub(crate) verb: Verb,
    /// Each verb takes its own and refuses any other.
    pub(crate) params: Vec<(String, Json)>,
}

fn malformed(message: &str) -> Refusal {
    Refusal::new(Code::Malformed, message)
}

/// The members of `held`, an object that states each name once.
pub(crate) fn members(held: Json) -> Result<Vec<(String, Json)>, Refusal> {
    let Json::Object(members) = held else {
        return Err(malformed("An object was expected"));
    };
    let mut names: Vec<&str> = members.iter().map(|(name, _)| name.as_str()).collect();
    names.sort_unstable();
    if names.windows(2).any(|pair| pair.first() == pair.last()) {
        return Err(malformed("A name is given twice"));
    }
    Ok(members)
}

impl Request {
    /// Read `bytes`. A refusal comes with the identity of the request, as far
    /// as one could be read.
    pub(crate) fn read(bytes: &[u8], limits: Limits) -> Result<Self, (Option<String>, Refusal)> {
        if bytes.len() > limits.request {
            let why = Refusal::new(Code::PayloadTooLarge, "The request is over the limit");
            return Err((None, why));
        }
        let held = std::str::from_utf8(bytes).ok().and_then(parse_json);
        let held = held.ok_or((None, malformed("The request is not JSON")))?;
        let id = held.get("id").and_then(Json::text);
        let id = id.filter(|id| !id.is_empty() && id.len() <= LONGEST_ID);
        let id = id.map(str::to_owned);
        Self::stated(held, id.clone()).map_err(|why| (id, why))
    }

    fn stated(held: Json, id: Option<String>) -> Result<Self, Refusal> {
        // The version comes first: another one may have another shape.
        match held.get("version").and_then(Json::whole) {
            Some(stated) if u64::try_from(stated) == Ok(VERSION) => {}
            Some(_) => {
                let why = "This version of the interface is not spoken here";
                return Err(Refusal::new(Code::UnsupportedVersion, why));
            }
            None => return Err(malformed("The request states no version")),
        }
        let id = id.ok_or_else(|| malformed("The request needs a short id"))?;
        let mut verb = None;
        let mut params = Vec::new();
        for (name, value) in members(held)? {
            match name.as_str() {
                "version" | "id" => {}
                "verb" => verb = value.text().map(str::to_owned),
                "params" => params = members(value)?,
                _ => return Err(malformed("The request has an unknown name")),
            }
        }
        let verb = verb.ok_or_else(|| malformed("The request names no verb"))?;
        let known = Verb::ALL.into_iter().find(|known| known.name() == verb);
        let verb = known.ok_or_else(|| Refusal::new(Code::UnknownVerb, "There is no such verb"))?;
        Ok(Self { id, verb, params })
    }
}

/// What a request that was done came to, one kind for each verb. One that
/// writes states here what it wrote.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Receipt {
    Project(Project),
    /// What a question about one document found.
    Query(Answer),
    /// Whether one document compiles.
    Validated(Validated),
    /// What an edit of one document did, or would do.
    Edited(Edited),
    /// What compiling, building or publishing the project came to.
    Compiled(Compiled),
}

impl Receipt {
    /// Whether what was asked did not come about, which is said as it is.
    const fn failed(&self) -> bool {
        matches!(self, Self::Compiled(held) if held.failed)
    }

    fn json(&self) -> Json {
        let (verb, result) = match self {
            Self::Project(held) => (Verb::DescribeProject, held.json()),
            Self::Query(held) => (held.verb, held.json()),
            Self::Validated(held) => (Verb::Validate, held.json()),
            Self::Edited(held) => (held.verb, held.json()),
            Self::Compiled(held) => (held.verb, held.json()),
        };
        object([("verb", text(verb.name())), ("result", result)])
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Response {
    pub(crate) id: Option<String>,
    pub(crate) outcome: Result<Receipt, Refusal>,
}

/// An answer as it goes back.
pub(crate) struct Written {
    pub(crate) text: String,
    /// Whether it is a receipt of something done.
    pub(crate) done: bool,
}

const UNWRITTEN: &str = r#"{"version":1,"id":null,"outcome":"refused","refusal":{"code":"payload_too_large","message":"The answer could not be written"}}"#;

impl Response {
    fn json(id: Option<&str>, outcome: Result<&Receipt, &Refusal>) -> Json {
        let (named, held) = match outcome {
            Ok(receipt) => {
                let named = if receipt.failed() { "failed" } else { "done" };
                (named, ("receipt", receipt.json()))
            }
            Err(refusal) => ("refused", ("refusal", refusal.json())),
        };
        object([
            ("version", number(VERSION)),
            ("id", id.map_or(Json::Null, text)),
            ("outcome", text(named)),
            held,
        ])
    }

    /// The text that goes back, of at most `limit` bytes of a receipt: a longer
    /// one is refused instead, which changes nothing that was done.
    pub(crate) fn write(&self, limit: usize) -> Written {
        let held = Self::json(self.id.as_deref(), self.outcome.as_ref()).write();
        if let Some(text) = held.filter(|text| text.len() <= limit) {
            let done = matches!(&self.outcome, Ok(held) if !held.failed());
            return Written { text, done };
        }
        let why = Refusal::new(Code::PayloadTooLarge, "The answer is over the limit");
        let held = Self::json(self.id.as_deref(), Err(&why)).write();
        let text = match held {
            Some(text) => text,
            None => String::from(UNWRITTEN),
        };
        Written { text, done: false }
    }
}

pub(crate) fn object<const N: usize>(members: [(&str, Json); N]) -> Json {
    let members = members.into_iter();
    Json::Object(
        members
            .map(|(name, held)| (name.to_owned(), held))
            .collect(),
    )
}

pub(crate) fn text(held: &str) -> Json {
    Json::Text(held.to_owned())
}

pub(crate) fn number(held: u64) -> Json {
    Json::Number(held.to_string().into())
}

/// The last `width` hexadecimal digits of `held`.
pub(super) fn hex(held: u128, width: u32) -> String {
    let digits = (0..width).rev().map(|place| (held >> (place * 4)) & 0xf);
    let digits = digits.filter_map(|digit| u32::try_from(digit).ok());
    digits
        .filter_map(|digit| char::from_digit(digit, 16))
        .collect()
}
