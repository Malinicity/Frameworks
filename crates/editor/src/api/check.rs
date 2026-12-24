//! Whether one document compiles: what the analysis of it finds and what the
//! compiler says, worked out in memory. Nothing is built, run or written, and
//! no catalog of an engine is asked.

use super::access::Workspace;
use super::contract::{DocumentStamp, Refusal, identity, number, object, text};
use super::params::Params;
use super::project::{Listed, read_document};
use super::query::{count, finding, graph_json, opened, pin_json, restore, symbol_json};
use builder::Json;
use compiler::{Input, Origin, Reason, Refusals, Warning, compile};
use visual::authoring::Authoring;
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

fn said<'a>(code: &str, message: &str, origin: Option<&Origin>, documents: &Documents<'a>) -> Json {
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
        said(code, &refusal.to_string(), origin, documents)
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

pub(crate) fn validate(workspace: &Workspace, mut params: Params) -> Result<Validated, Refusal> {
    let path = params.text("path")?;
    let expected = params.revision()?;
    params.end()?;
    let (document, data) = read_document(workspace, &path)?;
    if let Some(expected) = expected {
        document.expect(expected)?;
    }
    let held = restore(&document.path, &data)?;
    let (others, unread) = opened(workspace, &document, &held)?;
    let other = |id| others.iter().find(|other| other.id() == id);
    let found = held.diagnostics_with(|id| {
        if id == held.id() {
            Some(&held)
        } else {
            other(id)
        }
    });
    let most = workspace.limits().items;
    let diagnostics = found.iter().take(most);
    let diagnostics = diagnostics
        .map(|held_finding| finding(held_finding, held.symbols()))
        .collect();
    let made = Input::capture(&held, other).and_then(|input| compile(&input));
    let any = |id| {
        if id == held.id() {
            Some(&held)
        } else {
            other(id)
        }
    };
    let (refusals, warnings) = match &made {
        Ok(generated) => located((&[], &generated.warnings), most, &any),
        Err(refused) => refusals_of(refused, most, &any),
    };
    Ok(Validated {
        compiles: made.is_ok(),
        refusals,
        warnings,
        document,
        diagnostics,
        unread,
    })
}
