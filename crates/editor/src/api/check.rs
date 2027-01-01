//! Whether one document compiles: what the analysis of it finds and what the
//! compiler says, worked out in memory. Nothing is built, run or written, and
//! no catalog of an engine is asked.

use super::access::Workspace;
use super::across::Across;
use super::contract::{Code, DocumentStamp, Refusal, identity, number, object, text};
use super::params::Params;
use super::project::{Listed, read_document};
use super::query::{count, finding, graph_json, opened, pin_json, restore, symbol_json};
use builder::Json;
use compiler::{Generated, Input, Origin, Reason, Refusals, Warning, compile};
use rows::{message, named};
use visual::authoring::{Authoring, Severity};
use visual::document::DocumentId;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Validated {
    pub(crate) document: DocumentStamp,
    pub(crate) compiles: bool,
    diagnostics: Vec<Json>,
    refusals: Vec<Json>,
    warnings: Vec<Json>,
    unread: Vec<Listed>,
}

impl Validated {
    pub(crate) fn json(&self) -> Json {
        let unread = self.unread.iter().map(Listed::json);
        object([
            ("document", self.document.json()),
            ("compiles", Json::Bool(self.compiles)),
            ("diagnostics_total", number(self.diagnostics.len() as u64)),
            ("diagnostics", Json::List(self.diagnostics.clone())),
            ("refusals", Json::List(self.refusals.clone())),
            ("warnings", Json::List(self.warnings.clone())),
            ("unread", Json::List(unread.collect())),
        ])
    }
}

mod rows;

/// The document of the compilation that has an identity, to name its pins.
pub(super) type Documents<'a> = dyn Fn(DocumentId) -> Option<&'a Authoring> + 'a;

/// Where the compiler points at, as far as it is something a request can name:
/// the document, graph, node, pin and symbol.
pub(super) fn place<'a>(
    origin: Option<&Origin>,
    documents: &Documents<'a>,
) -> [(&'static str, Json); 5] {
    let (mut graph, mut node, mut pin, mut symbol) =
        (Json::Null, Json::Null, Json::Null, Json::Null);
    let document = origin.map(|origin| DocumentId::new(origin.document()));
    match origin {
        Some(Origin::Node {
            graph: in_graph,
            node: at,
            pin: blamed,
            ..
        }) => {
            graph = graph_json(*in_graph);
            node = count(at.number());
            let symbols = document.and_then(documents).map(Authoring::symbols);
            if let Some((blamed, symbols)) = blamed.zip(symbols) {
                pin = pin_json(blamed, symbols);
            }
        }
        Some(
            Origin::Declaration { symbol: of, .. }
            | Origin::State { symbol: of, .. }
            | Origin::Part { symbol: of, .. },
        ) => symbol = symbol_json(*of),
        Some(Origin::Glue { .. }) | None => {}
    }
    [
        ("document", document.map_or(Json::Null, identity)),
        ("graph", graph),
        ("node", node),
        ("pin", pin),
        ("symbol", symbol),
    ]
}

pub(super) fn said<'a>(
    code: &str,
    message: &str,
    origin: Option<&Origin>,
    documents: &Documents<'a>,
) -> Json {
    let [document, graph, node, pin, symbol] = place(origin, documents);
    object([
        ("code", text(code)),
        ("message", text(message)),
        document,
        graph,
        node,
        pin,
        symbol,
    ])
}

/// The refusals and the warnings of a compilation, at most `most` of each.
pub(super) fn located<'a>(
    (refusals, warnings): (&[compiler::Refusal], &[Warning]),
    most: usize,
    documents: &Documents<'a>,
) -> (Vec<Json>, Vec<Json>) {
    let refusals = refusals.iter().take(most).map(|refusal| {
        let code = match refusal.reason {
            Reason::Finding(code) => code.id(),
            other => other.id(),
        };
        let origin = refusal.origin.as_ref();
        match named(refusal, documents) {
            Some(row) => row.told(said(code, &row.message(refusal), origin, documents)),
            None => said(code, &refusal.to_string(), origin, documents),
        }
    });
    let warnings = warnings.iter().take(most);
    let warnings = warnings.map(|held| said(held.id, held.message, Some(&held.origin), documents));
    (refusals.collect(), warnings.collect())
}

/// Why `refused` did not compile, as [`located`] states it.
pub(super) fn refusals_of<'a>(
    refused: &Refusals,
    most: usize,
    documents: &Documents<'a>,
) -> (Vec<Json>, Vec<Json>) {
    located((refused.all(), refused.warnings()), most, documents)
}

/// The document of `held` and `others` that has an identity.
fn among<'a>(
    held: &'a Authoring,
    others: &'a [Authoring],
) -> impl Fn(DocumentId) -> Option<&'a Authoring> {
    move |id| {
        let mut all = std::iter::once(held).chain(others);
        all.find(|document| document.id() == id)
    }
}

/// What is wrong with a document and what the compiler makes of it.
pub(super) struct Judged {
    /// The findings of the analysis, followed by what only the compiler
    /// refuses in this document, stated the same way.
    pub(super) found: Vec<Json>,
    made: Result<Generated, Refusals>,
}

/// One refusal of the compiler as a finding of `held`, unless the analysis
/// says it already or it is about another document.
fn only_compiled<'a>(
    refusal: &compiler::Refusal,
    held: &Authoring,
    documents: &Documents<'a>,
) -> Option<Json> {
    if matches!(refusal.reason, Reason::Finding(_) | Reason::StaleInterface) {
        return None;
    }
    let origin = refusal.origin.as_ref();
    let elsewhere = |origin: &Origin| DocumentId::new(origin.document()) != held.id();
    if origin.is_some_and(elsewhere) {
        return None;
    }
    let [_, graph, node, pin, symbol] = place(origin, documents);
    Some(object([
        ("code", text(refusal.reason.id())),
        ("severity", text("error")),
        ("message", text(&message(refusal, documents))),
        graph,
        node,
        pin,
        symbol,
    ]))
}

/// Whether some of `others` declares what `held` or one of them names, as only a
/// build of the project reads them all.
fn beyond(held: &Authoring, others: &[Authoring]) -> bool {
    let settings = &held.symbols().settings;
    if settings.tool || settings.excluded {
        return false;
    }
    let Ok(own) = held.snapshot() else {
        return false;
    };
    let others: Vec<_> = others
        .iter()
        .filter_map(|one| one.snapshot().ok())
        .collect();
    let mut across = Across::default();
    across.seek(&own);
    across.hold(&own);
    others.iter().for_each(|data| across.seek(data));
    others.iter().any(|data| across.answered_by(data))
}

/// The documents one judgement compiles: `held` and what it takes from, and with them
/// those of `others` that declare what they name, as the build of the project reads them.
fn input<'a>(held: &'a Authoring, others: &'a [Authoring]) -> Result<Input<'a>, Refusals> {
    if beyond(held, others) {
        return Input::project(std::iter::once(held).chain(others));
    }
    Input::capture(held, among(held, others))
}

/// A refusal of the compiler that says why `held` does not compile though none of
/// its own findings does: with the document it is about.
fn told_elsewhere<'a>(refusal: &compiler::Refusal, documents: &Documents<'a>) -> Json {
    let [document, graph, node, pin, symbol] = place(refusal.origin.as_ref(), documents);
    let code = match refusal.reason {
        Reason::Finding(code) => code.id(),
        other => other.id(),
    };
    object([
        ("code", text(code)),
        ("severity", text("error")),
        ("message", text(&message(refusal, documents))),
        document,
        graph,
        node,
        pin,
        symbol,
    ])
}

/// What `held` is told to lack, given the documents it takes from. Every answer
/// about diagnostics comes from here, so that all of them agree.
pub(super) fn judge(held: &Authoring, others: &[Authoring]) -> Judged {
    let documents = among(held, others);
    let analysed = held.diagnostics_with(&documents);
    let explains = analysed
        .iter()
        .any(|held_finding| held_finding.code.severity() == Severity::Error);
    let analysed = analysed
        .iter()
        .map(|held_finding| finding(held_finding, held.symbols()));
    let mut found: Vec<Json> = analysed.collect();
    let made = input(held, others).and_then(|input| compile(&input));
    if let Err(refused) = &made {
        let all = refused.all().iter();
        let before = found.len();
        found.extend(all.filter_map(|refusal| only_compiled(refusal, held, &documents)));
        // A document that does not compile is never left without a reason.
        if !explains && found.len() == before {
            let all = refused.all().iter();
            found.extend(all.map(|refusal| told_elsewhere(refusal, &documents)));
        }
    }
    Judged { found, made }
}

pub(crate) fn validate(workspace: &Workspace, mut params: Params) -> Result<Validated, Refusal> {
    let path = params.text("path")?;
    let expected = params.revision()?;
    params.end()?;
    let (document, data) = read_document(workspace, &path)?;
    if let Some(expected) = expected {
        document.expect(expected)?;
    }
    let mut held = restore(&document.path, &data)?;
    let (others, unread) = opened(workspace, &document, &held)?;
    let loans = held.stale_loans(|id| others.iter().find(|one| one.id() == id));
    let taken = held.take_again(loans);
    taken.map_err(|error| Refusal::new(Code::EditRefused, error.message()))?;
    let Judged { mut found, made } = judge(&held, &others);
    let most = workspace.limits().items;
    found.truncate(most);
    let documents = among(&held, &others);
    let (refusals, warnings) = match &made {
        Ok(generated) => located((&[], &generated.warnings), most, &documents),
        Err(refused) => refusals_of(refused, most, &documents),
    };
    Ok(Validated {
        compiles: made.is_ok(),
        refusals,
        warnings,
        document,
        diagnostics: found,
        unread,
    })
}
