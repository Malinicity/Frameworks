//! The catalog of the configured engine: taken twice it is the same, and every
//! member it offers compiles against the pinned binding as the compiler
//! spells it.

use crate::support::{Fixture, Made, Outcome};
use builder::{refresh, stored};
use compiler::{Generated, Input, compile};
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::sync::atomic::AtomicBool;
use std::time::Instant;
use visual::authoring::{Inherited, Refactor, Usage, Use};
use visual::catalog::{
    Availability, Catalog, Dragged, Entry, Form, GLOBAL, Index, MAX_FOUND, Offer, Owner,
    Unavailable, Wanted,
};
use visual::document::GraphId;
use visual::graph::{DataType, Endpoint, Kind, Literal, NodeId, Pin, Position, SymbolId};
use visual::semantic::{Receiver, Shape};

#[path = "offered.rs"]
mod offered;

pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/catalog-check")
}

fn fresh() -> Made<Catalog> {
    let cancel = AtomicBool::new(false);
    let catalog = refresh(&root(), None, &cancel);
    Ok(catalog?)
}

/// The catalog the tests of one process share: the configured engine does not
/// change while they run, and reading it again is the same work each time.
/// What tests the snapshot itself uses [`fresh`].
pub fn catalog() -> Made<Catalog> {
    static CATALOG: OnceLock<Result<Catalog, String>> = OnceLock::new();
    let held = CATALOG.get_or_init(|| uncached_catalog().map_err(|error| error.to_string()));
    held.as_ref().cloned().map_err(|error| error.clone().into())
}

/// The last snapshot, taken first when there is none of this engine.
fn uncached_catalog() -> Made<Catalog> {
    let cancel = AtomicBool::new(false);
    match stored(&root(), None, &cancel).filter(|held| held.current) {
        Some(held) => Ok(held.catalog),
        None => fresh(),
    }
}

#[test]
#[ignore = "asks the engine to describe itself"]
fn two_snapshots_of_one_engine_are_the_same() -> Outcome {
    let started = Instant::now();
    let first = fresh()?;
    let taken = started.elapsed().as_millis().to_string();
    let second = fresh()?;
    assert!(first == second, "two extractions differ");
    let held = stored(&root(), None, &AtomicBool::new(false)).ok_or("nothing was kept")?;
    assert!(held.current && held.catalog == first);

    let mut refused: BTreeMap<&str, usize> = BTreeMap::new();
    let mut offered = 0;
    for member in first.owners().iter().flat_map(|owner| &owner.members) {
        match member.availability {
            Availability::Unavailable(reason) => *refused.entry(reason.word()).or_default() += 1,
            _ => offered += 1,
        }
    }
    let mut report = [&taken, " ms, ", &offered.to_string(), " offered\n"].concat();
    for (reason, count) in refused {
        report.push_str(&[&count.to_string(), " ", reason, "\n"].concat());
    }
    for owner in first.owners() {
        for member in &owner.members {
            if member.availability == Availability::Unavailable(Unavailable::Untyped) {
                report.push_str(&["untyped ", &owner.name, ".", &member.name, "\n"].concat());
            }
        }
    }
    fs::write(root().join("report.txt"), report)?;
    let method = |form: &Form| matches!(form, Form::Method { .. });
    let (owner, entry) = first
        .member("CharacterBody2D", "add_child", method)
        .ok_or("an inherited method is missing")?;
    assert_eq!(&*owner.name, "Node");
    assert!(!entry.help.is_empty());
    let gone = first.member("Node", "get_node", method);
    let gone = gone.ok_or("a refused method is not listed")?;
    assert_eq!(
        gone.1.availability,
        Availability::Unavailable(Unavailable::Replaced)
    );
    offered::offers_no_scripting(&first)?;
    let property = |form: &Form| matches!(form, Form::Property { index: Some(_), .. });
    assert!(first.member("Control", "offset_left", property).is_some());
    Ok(())
}

/// A document that uses members one after another.
struct Uses {
    fixture: Fixture,
    graph: GraphId,
    last: NodeId,
    /// The node that gives a value of each type.
    values: Vec<(DataType, NodeId)>,
    count: usize,
}

const EACH: usize = 40;

impl Uses {
    fn new(document: u128) -> Made<Self> {
        let mut fixture = Fixture::new(document)?;
        let body = fixture.function("uses", Vec::new(), Vec::new())?;
        Ok(Self {
            fixture,
            graph: body.graph,
            last: body.entry,
            values: Vec::new(),
            count: 0,
        })
    }

    /// Go on in a body of its own once one has enough.
    fn room(&mut self) -> Outcome {
        self.count += 1;
        if self.count.is_multiple_of(EACH) {
            let name = ["uses_", &(self.count / EACH).to_string()].concat();
            let body = self.fixture.function(&name, Vec::new(), Vec::new())?;
            (self.graph, self.last) = (body.graph, body.entry);
            self.values.clear();
        }
        Ok(())
    }

    fn place(&mut self, offer: &Offer, usage: Usage) -> Made<(NodeId, SymbolId)> {
        let wired = usage != Usage::Get;
        let from = Endpoint {
            node: self.last,
            pin: Pin::Next,
        };
        let outcome = self.fixture.commit(&Refactor::Use(Box::new(Use {
            offer: offer.clone(),
            usage,
            graph: self.graph,
            position: Position::new(0, 0),
            wire: wired.then_some((from, true)),
        })))?;
        let session = self.fixture.authoring.session(self.graph);
        let nodes = session.ok_or("no graph")?.graph().nodes();
        let node = nodes.map(|node| node.id()).max().ok_or("no node")?;
        if wired {
            self.last = node;
        }
        let id = outcome.symbol.ok_or("no member")?;
        let symbols = self.fixture.authoring.symbols();
        let (native, member) = symbols.native_member(id).ok_or("not kept")?;
        if let Some(ty) = native.instance().filter(|_| member.needs_instance()) {
            let from = self.value(ty)?;
            self.fixture
                .connect_in(self.graph, from, (node, Pin::Target))?;
        }
        Ok((node, id))
    }

    /// A value for the types that start without one.
    fn stated(&self, ty: DataType) -> Option<Literal> {
        let of = match ty {
            DataType::Object(of) => return Some(Literal::Null(of)),
            DataType::Enum(of) => of,
            _ => return None,
        };
        let symbols = self.fixture.authoring.symbols();
        let case = symbols.enumeration(of)?.cases.first()?.id;
        Some(Literal::Case { of, case })
    }

    /// A connected value of type `ty`.
    fn value(&mut self, ty: DataType) -> Made<(NodeId, Pin)> {
        let known = self.values.iter().find(|(held, _)| *held == ty);
        let node = match known {
            Some((_, node)) => *node,
            None => {
                let node = match self.stated(ty) {
                    Some(value) => self.fixture.literal_in(self.graph, value)?,
                    None => self.fixture.place_in(self.graph, Kind::Literal(ty))?,
                };
                self.values.push((ty, node));
                node
            }
        };
        Ok((node, Pin::Value))
    }

    /// Call a method with every argument given, so that those with a value of
    /// the engine are spelled too.
    fn call(&mut self, offer: &Offer) -> Outcome {
        self.room()?;
        let (node, id) = self.place(offer, Usage::Call)?;
        let symbols = self.fixture.authoring.symbols();
        let (_, member) = symbols.native_member(id).ok_or("not kept")?;
        let Shape::Function { inputs, .. } = &member.shape else {
            return Err("not a function".into());
        };
        let open = inputs
            .iter()
            .filter(|held| held.optional || matches!(held.port.default, Literal::Absent(_)));
        let open: Vec<(Pin, DataType)> = open
            .map(|held| (Pin::Port(held.port.id), held.port.default.data_type()))
            .collect();
        for (pin, ty) in open {
            let from = self.value(ty)?;
            self.fixture.connect_in(self.graph, from, (node, pin))?;
        }
        Ok(())
    }

    /// Return a value from each result of `function`, after its entry.
    fn answer(&mut self, function: SymbolId) -> Outcome {
        let symbols = self.fixture.authoring.symbols();
        let declared = symbols.function(function).ok_or("no function")?;
        let outputs: Vec<(Pin, DataType)> = declared
            .outputs
            .iter()
            .map(|port| (Pin::Port(port.id), port.ty()))
            .collect();
        if outputs.is_empty() {
            return Ok(());
        }
        let session = self.fixture.authoring.session(self.graph);
        let mut entry = None;
        let mut ret = None;
        for node in session.ok_or("no body")?.graph().nodes() {
            match node.kind() {
                Kind::Entry(_) => entry = Some(node.id()),
                Kind::Return(_) => ret = Some(node.id()),
                _ => {}
            }
        }
        let (entry, ret) = entry.zip(ret).ok_or("no entry and return")?;
        self.fixture
            .connect_in(self.graph, (entry, Pin::Next), (ret, Pin::Enter))?;
        for (pin, ty) in outputs {
            let from = self.value(ty)?;
            self.fixture.connect_in(self.graph, from, (ret, pin))?;
        }
        Ok(())
    }

    /// Read a property and write back what was read.
    fn property(&mut self, offer: &Offer, writable: bool) -> Outcome {
        self.room()?;
        if !writable {
            return Ok(());
        }
        let (read, _) = self.place(offer, Usage::Get)?;
        let (write, _) = self.place(offer, Usage::Set)?;
        self.fixture
            .connect_in(self.graph, (read, Pin::Value), (write, Pin::Value))
    }
}

/// What can be used of `entry`, as an action whose result nobody reads.
fn acting(catalog: &Catalog, owner: &Owner, entry: &Entry) -> Option<Offer> {
    let mut entry = entry.clone();
    if let Form::Method { reads, .. } = &mut entry.form {
        *reads = false;
    }
    catalog.offer(owner, &entry)
}

/// Give `class` a function of its own in place of the one offered.
fn replace(uses: &mut Uses, class: SymbolId, offer: Offer) -> Outcome {
    let inherited = Inherited::Offered(Box::new(offer));
    let refactor = Refactor::Override { class, inherited };
    let made = uses.fixture.commit(&refactor)?;
    uses.graph = made.graph.ok_or("no body")?;
    uses.values.clear();
    uses.answer(made.symbol.ok_or("no function")?)
}

/// A class that extends `owner`, hears all its signals and has a function of
/// its own in place of each one that may be replaced.
fn extended(uses: &mut Uses, catalog: &Catalog, owner: &Owner, members: &[Entry]) -> Outcome {
    let class = uses.fixture.class("Extended")?;
    let base = catalog.offer_class(&owner.name).ok_or("no class")?;
    let base = uses.fixture.declare(&Refactor::Take(Box::new(base)))?;
    uses.fixture.commit(&Refactor::Reparent {
        class,
        base: Some(base),
    })?;
    let hears = uses
        .fixture
        .method(class, "hears", Vec::new(), Vec::new())?;
    (uses.graph, uses.last) = (hears.graph, hears.entry);
    let replaces = |form: &Form| {
        matches!(
            form,
            Form::Method {
                overridable: true,
                ..
            }
        )
    };
    for held in &owner.required {
        let (holder, entry) = catalog
            .member(&owner.name, &held.name, replaces)
            .ok_or("a required function is missing")?;
        let offer = catalog.offer(holder, entry).ok_or("it cannot be had")?;
        replace(uses, class, offer)?;
    }
    (uses.graph, uses.last) = (hears.graph, hears.entry);
    let left = members
        .iter()
        .filter(|entry| !owner.required.iter().any(|held| held.name == entry.name));
    for entry in left {
        let Some(offer) = catalog.offer(owner, entry) else {
            continue;
        };
        match &entry.form {
            Form::Signal { .. } => {
                uses.fixture.commit(&Refactor::Use(Box::new(Use {
                    offer,
                    usage: Usage::Handler,
                    graph: uses.graph,
                    position: Position::new(0, 0),
                    wire: None,
                })))?;
            }
            Form::Method {
                overridable: true, ..
            } => {
                replace(uses, class, offer)?;
                uses.graph = hears.graph;
            }
            _ => {}
        }
    }
    Ok(())
}

fn compiled(owner: &Owner, uses: &Uses) -> Made<Generated> {
    let input = Input::capture(&uses.fixture.authoring, |_| None)?;
    compile(&input).map_err(|refusal| {
        [&owner.name, ": ", refusal.to_string().as_str()]
            .concat()
            .into()
    })
}

/// As many members as one document has room for a body of each.
const BODIES: usize = 50;

fn uses(catalog: &Catalog, owner: &Owner, document: u128) -> Made<Vec<Generated>> {
    let mut made = Vec::new();
    let extends = |entry: &&Entry| {
        matches!(
            entry.form,
            Form::Method {
                overridable: true,
                ..
            } | Form::Signal { .. }
        )
    };
    let members: Vec<Entry> = owner.members.iter().filter(extends).cloned().collect();
    for part in members
        .chunks(BODIES)
        .filter(|_| owner.creatable && owner.availability == Availability::Available)
    {
        let mut uses = Uses::new(document)?;
        extended(&mut uses, catalog, owner, part)
            .map_err(|error| [&*owner.name, " extended: ", &error.to_string()].concat())?;
        made.push(compiled(owner, &uses)?);
    }
    let mut uses = Uses::new(document)?;
    let mut any = false;
    for entry in &owner.members {
        let Some(offer) = acting(catalog, owner, entry) else {
            continue;
        };
        let done = match &entry.form {
            Form::Method {
                overridable: true, ..
            }
            | Form::Signal { .. }
            | Form::Constant(_) => continue,
            Form::Method { .. } => uses.call(&offer),
            Form::Property { setter, .. } => uses.property(&offer, !setter.is_empty()),
        };
        done.map_err(|error| {
            let place = [&*owner.name, ".", &*entry.name, ": "].concat();
            [place, error.to_string()].concat()
        })?;
        any = true;
    }
    if any {
        made.push(compiled(owner, &uses)?);
    }
    Ok(made)
}

/// The modules of one document that are its own; every other file is the same
/// for all.
const OWN: [&str; 3] = ["classes", "functions", "types"];

/// What a library has besides, which belongs to no member.
const WHOLE: [&str; 2] = ["facade", "lib"];

#[test]
#[ignore = "builds a use of every member of the engine"]
fn every_offered_member_compiles_as_it_is_spelled() -> Outcome {
    let catalog = catalog()?;
    let dir = root().join("uses");
    let source = dir.join("src");
    if source.is_dir() {
        fs::remove_dir_all(&source)?;
    }
    fs::create_dir_all(&source)?;
    let only = std::env::var("CATALOG_OWNER").ok();
    let mut modules = String::new();
    let mut shared = false;
    let mut common = String::from("#![allow(dead_code)]\n");
    let owners = catalog.owners().iter().enumerate();
    for (at, owner) in owners.filter(|(_, owner)| {
        only.as_deref().is_none_or(|only| only == &*owner.name) && !owner.members.is_empty()
    }) {
        for (part, generated) in uses(&catalog, owner, at as u128 + 1)?.iter().enumerate() {
            let name = ["u", &at.to_string(), "_", &part.to_string()].concat();
            fs::create_dir_all(source.join(&name))?;
            let mut held = String::new();
            for file in &generated.files {
                let stem = Path::new(&file.path).file_stem().and_then(OsStr::to_str);
                let Some(stem) = stem.filter(|_| file.path.ends_with(".rs")) else {
                    if !shared {
                        fs::write(dir.join(&file.path), &file.text)?;
                    }
                    continue;
                };
                if OWN.contains(&stem) {
                    let mut text = file.text.clone();
                    for own in OWN {
                        let from = ["crate::", own].concat();
                        text = text.replace(&from, &["crate::", &name, "::", own].concat());
                    }
                    fs::write(source.join(&name).join([stem, ".rs"].concat()), text)?;
                    held.push_str(&["pub mod ", stem, ";\n"].concat());
                } else if !shared && !WHOLE.contains(&stem) {
                    common.push_str(&["pub mod ", stem, ";\n"].concat());
                    fs::write(dir.join(&file.path), &file.text)?;
                }
            }
            shared = true;
            fs::write(source.join([&name, ".rs"].concat()), held)?;
            modules.push_str(&["/// ", &owner.name, "\npub mod ", &name, ";\n"].concat());
        }
    }
    fs::write(source.join("lib.rs"), [common, modules].concat())?;
    let lock = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/environment/approved.lock");
    fs::copy(lock, dir.join("Cargo.lock"))?;
    let status = Command::new("cargo")
        .args(["check", "--offline", "--locked", "--target-dir"])
        .arg(root().join("target"))
        .current_dir(&dir)
        .status()?;
    assert!(status.success(), "a member is not as the binding has it");
    Ok(())
}

#[test]
#[ignore = "asks the engine to describe itself"]
fn nothing_offered_mentions_what_is_not_there() -> Outcome {
    let catalog = catalog()?;
    for owner in catalog.owners() {
        for entry in &owner.members {
            let refused = matches!(entry.availability, Availability::Unavailable(_));
            let whole = catalog.offer(owner, entry).is_some();
            assert!(refused != whole, "{}.{}", owner.name, entry.name);
            if let Form::Method { receiver, .. } = &entry.form {
                assert!(&*owner.name != GLOBAL || *receiver == Receiver::Static);
            }
        }
    }
    Ok(())
}

/// What authors type, one key at a time, each time of a search.
#[test]
#[ignore = "asks the engine to describe itself"]
fn a_search_of_the_whole_engine_keeps_up_with_typing() -> Outcome {
    let catalog = catalog()?;
    let started = Instant::now();
    let index = Index::of(&catalog);
    let built = started.elapsed();
    let lineage = ["CharacterBody2D", "Node2D", "CanvasItem", "Node", "Object"];
    let pins = [
        None,
        Some(Dragged::Object(&lineage)),
        Some(Dragged::Value(DataType::Float)),
    ];
    let mut taken = Vec::new();
    for typed in ["add_child", "Texture2D", "set position", "zzzz", "signal"] {
        let ends = typed.char_indices().map(|(at, held)| at + held.len_utf8());
        for text in ends.filter_map(|end| typed.get(..end)) {
            for pin in pins {
                let wanted = Wanted {
                    text,
                    context: &lineage,
                    pin,
                    gives: false,
                    classes: false,
                };
                let started = Instant::now();
                let found = index.search(&catalog, &wanted).len();
                taken.push(started.elapsed());
                assert!(found <= MAX_FOUND);
            }
        }
    }
    let mut report = ["index ", &built.as_micros().to_string(), " us\n"].concat();
    for time in &taken {
        report.push_str(&time.as_micros().to_string());
        report.push('\n');
    }
    fs::write(root().join("search.txt"), report)?;
    taken.sort();
    let late = taken.get(taken.len() * 95 / 100).ok_or("no samples")?;
    assert!(late.as_millis() < 100, "{late:?}");
    Ok(())
}

#[test]
fn a_method_that_makes_an_object_is_not_asked_as_a_value_is() -> Outcome {
    let catalog = catalog()?;
    let reads = |owner: &str, name: &str| -> Made<bool> {
        let method = |form: &Form| matches!(form, Form::Method { .. });
        let found = catalog.member(owner, name, method);
        let (_, entry) = found.ok_or_else(|| ["no method ", owner, ".", name].concat())?;
        Ok(matches!(entry.form, Form::Method { reads: true, .. }))
    };
    for (owner, name) in [
        ("PackedScene", "instantiate"),
        ("ClassDB", "instantiate"),
        ("Resource", "duplicate"),
        ("Node", "duplicate"),
    ] {
        assert!(!reads(owner, name)?, "{owner}.{name}");
    }
    assert!(reads("Node", "get_child_count")?);
    Ok(())
}
