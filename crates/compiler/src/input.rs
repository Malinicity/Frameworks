//! The immutable set of documents one compilation reads.
//!
//! Making an input is the admission step: every import leads to a document
//! that is there, the authoring analysis runs over each document with exactly
//! those documents available, and anything the analysis reports as an error
//! is refused, and every import that is missing or stale. Nothing is
//! executed, and the documents are only read.

use crate::limits::Bound;
use crate::origin::Origin;
use crate::refusal::{Gathered, Reason, Refusal, Refusals, Unsupported, Warning};
use visual::authoring::{Authoring, Code, Drift, MAX_DOCUMENTS, Severity};
use visual::catalog::{Availability, Catalog};
use visual::document::DocumentId;
use visual::graph::SymbolId;
use visual::semantic::{Native, NativeSort, Route};

pub struct Input<'a> {
    /// Those whose functions the engine sees, then those they need.
    documents: Vec<&'a Authoring>,
    /// How many of them, from the first, the engine sees the functions of.
    shown: usize,
    engine: Option<&'a Catalog>,
    /// Whether they are the tools of the editor, and not the game.
    tools: bool,
    /// What the analysis says of them that does not stop the compilation.
    warnings: Vec<Warning>,
}

impl<'a> Input<'a> {
    /// One document and what it needs, supplied by `open`. Only its own
    /// functions are shown; what it needs follows in ascending identity
    /// order, whatever the order imports were declared in.
    pub fn capture(
        main: &'a Authoring,
        open: impl Fn(DocumentId) -> Option<&'a Authoring>,
    ) -> Result<Self, Refusals> {
        Self::gathered(Vec::from([main]), 1, open)
    }

    /// The first `shown` documents and those they need.
    fn gathered(
        mut documents: Vec<&'a Authoring>,
        shown: usize,
        open: impl Fn(DocumentId) -> Option<&'a Authoring>,
    ) -> Result<Self, Refusals> {
        let mut next = 0;
        while let Some(current) = documents.get(next).copied() {
            next += 1;
            for id in current.symbols().documents() {
                if documents.iter().any(|held| held.id() == id) {
                    continue;
                }
                let Some(found) = open(id) else {
                    return Err(missing(Reason::MissingDocument, current).into());
                };
                if documents.len() == MAX_DOCUMENTS {
                    return Err(Refusal::new(Reason::TooLarge(Bound::Documents)).into());
                }
                documents.push(found);
            }
        }
        if let Some(needed) = documents.get_mut(shown..) {
            needed.sort_by_key(|document| document.id().number());
        }
        Self::admitted(documents, shown)
    }

    /// Every document of a project, in whatever order they were found. Those
    /// marked as excluded are left out.
    pub fn project(documents: impl IntoIterator<Item = &'a Authoring>) -> Result<Self, Refusals> {
        let mut all: Vec<&'a Authoring> = documents.into_iter().collect();
        all.sort_by_key(|document| document.id().number());
        let twice = all.iter().zip(all.iter().skip(1));
        if let Some((same, _)) = { twice }.find(|(a, b)| a.id() == b.id()) {
            return Err(missing(Reason::RepeatedDocument, same).into());
        }
        let (excluded, held): (Vec<_>, Vec<_>) = all
            .into_iter()
            .partition(|document| document.symbols().settings.excluded);
        let tool = |id| held.iter().find(|other| other.id() == id && is_tool(other));
        for document in held.iter().filter(|document| !is_tool(document)) {
            if let Some(tool) = { document.symbols().documents() }.find_map(tool) {
                return Err(leaves(Unsupported::EditorOnly, document, tool.id()).into());
            }
        }
        let held: Vec<_> = held.into_iter().filter(|held| !is_tool(held)).collect();
        if held.len() > MAX_DOCUMENTS {
            return Err(Refusal::new(Reason::TooLarge(Bound::Documents)).into());
        }
        for document in &held {
            for needed in document.symbols().documents() {
                let is = |other: &&Authoring| other.id() == needed;
                if !held.iter().any(&is) {
                    let left_out = excluded.iter().any(is);
                    let reason = if left_out {
                        Reason::ExcludedDocument
                    } else {
                        Reason::MissingDocument
                    };
                    return Err(missing(reason, document).into());
                }
            }
        }
        let shown = held.len();
        Self::admitted(held, shown)
    }

    /// The tools of the editor among the documents of a project, if it has
    /// any, with the documents they take functions and types from.
    pub fn tools(
        documents: impl IntoIterator<Item = &'a Authoring>,
    ) -> Option<Result<Self, Refusals>> {
        let mut all: Vec<&'a Authoring> = documents.into_iter().collect();
        all.sort_by_key(|document| document.id().number());
        all.retain(|held| !held.symbols().settings.excluded);
        let held: Vec<&'a Authoring> = all.iter().copied().filter(|held| is_tool(held)).collect();
        let shown = held.len();
        let find = |id| all.iter().copied().find(|held| held.id() == id);
        (shown > 0).then(|| Self::gathered(held, shown, find))
    }

    /// The same, with no class named like one of the engine `catalog` is of.
    #[must_use]
    pub const fn against(mut self, catalog: Option<&'a Catalog>) -> Self {
        self.engine = catalog;
        self
    }

    /// The same, when every member of the engine a node uses is as `catalog`,
    /// of the engine it will be built with, states it. `extensions` says that
    /// it also holds the classes the extensions of the project had when they
    /// were last read, which what is taken of those is then held to.
    pub fn agreeing(self, catalog: &Catalog, extensions: bool) -> Result<Self, Refusals> {
        let mut found = Gathered::default();
        for document in self.documents() {
            let symbols = document.symbols();
            for (owner, origin) in added(document).filter(|_| extensions) {
                // Another class of the same name is not the one that was taken.
                let reason = match catalog.owner(&owner.name) {
                    None => Reason::NativeGone,
                    Some(found)
                        if found.sort != owner.sort
                            || found.holding != owner.holding
                            || found.lineage != owner.lineage =>
                    {
                        Reason::NativeChanged
                    }
                    Some(_) => continue,
                };
                found.add(Refusal::at(reason, origin).and([named(document, owner.id)]));
            }
            // A library registers no type that generated code could extend.
            for class in symbols.classes.iter().filter(|_| extensions) {
                let base = class.base.and_then(|base| symbols.native(base));
                let Some(base) = base.filter(|held| held.sort == NativeSort::Class) else {
                    continue;
                };
                let held = catalog.owner(&base.name);
                if held.is_some_and(|held| matches!(held.sort, NativeSort::Script { .. })) {
                    let origin = Origin::declaration(document.id(), class.id);
                    let base = named(document, base.id);
                    found.add(Refusal::at(Reason::NativeChanged, origin).and([base]));
                }
            }
            for (id, drift) in document.drifted(catalog) {
                let owner = symbols.native_member(id).map(|(native, _)| &native.sort);
                if !extensions && matches!(owner, Some(NativeSort::Script { .. })) {
                    continue;
                }
                let reason = match drift {
                    Drift::Changed(_) => Reason::NativeChanged,
                    Drift::Gone => Reason::NativeGone,
                };
                // Each node that uses it says so: one change breaks them all.
                for origin in users(document, id) {
                    found.add(Refusal::at(reason, origin).and([named(document, id)]));
                }
            }
        }
        found.finish().map_err(|told| told.with(&self.warnings))?;
        Ok(self)
    }

    fn admitted(documents: Vec<&'a Authoring>, shown: usize) -> Result<Self, Refusals> {
        let tools = documents.first().is_some_and(|first| is_tool(first));
        for document in documents.iter().filter(|held| is_tool(held) != tools) {
            let game = tools && !document.symbols().classes.is_empty();
            if !tools || game {
                let why = if tools {
                    Unsupported::GameClasses
                } else {
                    Unsupported::EditorOnly
                };
                let needs =
                    |held: &&&Authoring| held.symbols().documents().any(|id| id == document.id());
                let user = documents.iter().find(needs).map_or(*document, |held| *held);
                return Err(leaves(why, user, document.id()).into());
            }
        }
        let mut input = Self {
            documents,
            shown,
            engine: None,
            tools,
            warnings: Vec::new(),
        };
        let mut wrong = Gathered::default();
        let mut warned = Vec::new();
        for document in input.documents() {
            // A class written in a script is never admitted: only native classes are compiled.
            for (_, origin) in relied(document) {
                wrong.add(Refusal::at(
                    Reason::Unsupported(Unsupported::Script),
                    origin,
                ));
            }
            for found in document.diagnostics_with(|id| input.document(id)) {
                let stale = found.code == Code::StaleImport;
                let origin = match (found.node, found.symbol) {
                    (Some(node), _) => {
                        let at = Origin::node(document.id(), found.graph, node, &[]);
                        found.pin.map_or_else(|| at.clone(), |pin| at.input(pin))
                    }
                    (None, Some(symbol)) => Origin::declaration(document.id(), symbol),
                    (None, None) => Origin::glue(document.id(), "finding"),
                };
                let reason = if stale {
                    Reason::StaleInterface
                } else if found.code.severity() == Severity::Error {
                    Reason::Finding(found.code)
                } else {
                    let mut warning = Warning::found(found.code, origin);
                    let used = found.symbol.filter(|_| found.code == Code::DeprecatedUse);
                    let said = used
                        .and_then(|id| document.deprecation_of(id, |other| input.document(other)));
                    warning.note = said.filter(|note| !note.is_empty()).map(Box::from);
                    warned.push(warning);
                    continue;
                };
                wrong.add(Refusal::at(reason, origin));
            }
        }
        wrong.finish().map_err(|told| told.with(&warned))?;
        input.warnings = warned;
        Ok(input)
    }

    pub(crate) fn warnings(&self) -> &[Warning] {
        &self.warnings
    }

    /// The documents, those that show their functions first.
    pub fn documents(&self) -> impl Iterator<Item = &'a Authoring> + '_ {
        self.documents.iter().copied()
    }

    /// Whether the engine sees the free functions of the document at `place`.
    pub(crate) const fn shows(&self, place: usize) -> bool {
        place < self.shown
    }

    pub(crate) const fn is_tools(&self) -> bool {
        self.tools
    }

    /// Whether only the Godot editor has the class called `name`.
    pub(crate) fn is_of_editor(&self, name: &str) -> bool {
        let owner = self.engine.and_then(|catalog| catalog.owner(name));
        owner.is_some_and(|owner| owner.availability == Availability::Editor)
    }

    /// Whether the engine has a class of its own called `name`.
    pub(crate) fn is_of_engine(&self, name: &str) -> bool {
        self.engine
            .is_some_and(|catalog| catalog.owner(name).is_some())
    }

    /// Whether the engine class called `class` has a member called `name`, of
    /// its own or of a class above it.
    pub(crate) fn is_of_base(&self, class: &str, name: &str) -> bool {
        self.engine
            .is_some_and(|catalog| catalog.member(class, name, |_| true).is_some())
    }

    pub fn document(&self, id: DocumentId) -> Option<&'a Authoring> {
        self.documents().find(|document| document.id() == id)
    }
}

/// Where a member or a class of the engine is stated, to say which it is.
fn named(document: &Authoring, id: SymbolId) -> Origin {
    Origin::declaration(document.id(), id)
}

/// What of `document` uses its member `id`: each node, or the function that
/// takes its place.
fn users(document: &Authoring, id: SymbolId) -> Vec<Origin> {
    let graphs = document.graphs().filter_map(|(graph, _)| {
        let session = document.session(graph)?;
        Some((graph, session.graph()))
    });
    let nodes = graphs.flat_map(|(graph, held)| {
        let using = held
            .nodes()
            .filter(move |node| node.kind().mentions().any(|held| held == id));
        using.map(move |node| Origin::node(document.id(), graph, node.id(), &[]))
    });
    let mut found: Vec<_> = nodes.collect();
    if found.is_empty() {
        let mut functions = document.symbols().functions.iter();
        let own = functions.find(|function| function.overrides == Some(id));
        found.extend(own.map(|own| Origin::declaration(document.id(), own.id)));
    }
    found
}

/// The classes of a scripting language `document` relies on, each with where: a
/// node that uses a member of it, or what states that something is one.
fn relied(document: &Authoring) -> impl Iterator<Item = (&Native, Origin)> {
    let natives = document.symbols().natives.iter();
    let scripts = natives.filter(|owner| owner.is_scripting());
    scripts.filter_map(|owner| {
        // What is stated of a node is found while the game runs, unless the node
        // is of the engine's own scripting classes.
        let engine = owner.sort == NativeSort::Class;
        let members = owner.members.iter();
        let typed = members.filter(|member| engine || member.route != Route::Stated);
        let used = { typed }.find_map(|member| users(document, member.id).into_iter().next());
        let used = used.or_else(|| typed_as(document, owner.id));
        used.map(|origin| (owner, origin))
    })
}

/// The classes of extensions `document` takes anything of, each with where.
fn added(document: &Authoring) -> impl Iterator<Item = (&Native, Origin)> {
    let natives = document.symbols().natives.iter();
    let added = natives
        .filter(|owner| matches!(owner.sort, NativeSort::Script { .. }) && !owner.is_scripting());
    added.filter_map(|owner| {
        let mut members = owner.members.iter();
        let used = members.find_map(|member| users(document, member.id).into_iter().next());
        let used = used.or_else(|| typed_as(document, owner.id));
        used.map(|origin| (owner, origin))
    })
}

/// Where `document` takes something to be of the class `id`.
fn typed_as(document: &Authoring, id: SymbolId) -> Option<Origin> {
    let based = document.symbols().classes.iter();
    let based = { based }.any(|class| class.base == Some(id) || class.implements.contains(&id));
    // The first is the declaration of the class itself.
    let found = document.references(id);
    let mut uses = found.iter().skip(1).peekable();
    if !based && uses.peek().is_none() {
        return None;
    }
    let node = uses.find_map(|held| Some((held.graph?, held.node?)));
    Some(match node {
        Some((graph, node)) => Origin::node(document.id(), graph, node, &[]),
        None => Origin::declaration(document.id(), id),
    })
}

fn is_tool(document: &Authoring) -> bool {
    document.symbols().settings.tool
}

/// `document` uses something of the document `other` that it may not: where,
/// if a node does.
fn leaves(why: Unsupported, document: &Authoring, other: DocumentId) -> Refusal {
    let taken = |id| {
        let held = document.symbols().taken(id);
        held.is_some_and(|(_, member)| member.origin.document == other)
    };
    let mut found = document.graphs().filter_map(|(graph, _)| {
        let nodes = document.session(graph)?.graph().nodes();
        let mut using = nodes.filter(|node| node.kind().mentions().any(taken));
        Some((graph, using.next()?.id()))
    });
    let origin = match found.next() {
        Some((graph, node)) => Origin::node(document.id(), graph, node, &[]),
        None => Origin::glue(document.id(), "import"),
    };
    Refusal::at(Reason::Unsupported(why), origin).and([Origin::glue(other, "tool")])
}

fn missing(reason: Reason, document: &Authoring) -> Refusal {
    Refusal::at(reason, Origin::glue(document.id(), "import"))
}
