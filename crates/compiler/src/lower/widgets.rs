//! Widget trees: which class makes each, and which function hears each signal.
//!
//! A widget whose handlers are methods is made by their class, the most
//! derived of them, and by its heirs. One that calls no method is made by a
//! class of its own, named as the widget is and extending the class of its
//! root control.
//!
//! A control that is an instance of another widget is made of the class that
//! makes that one, so no widget can hold itself.

mod animations;

use super::doc::Doc;
use super::family::Family;
use super::natives::Natives;
use crate::input::Input;
use crate::ir::{Class, Program, Qual, Timeline, Ty, Widget, WidgetCall};
use crate::origin::{Origin, SiteId};
use crate::refusal::{Gathered, Reason, Refusal, Refusals, Unsupported};
use animations::Sequences;
use std::collections::{BTreeMap, BTreeSet};
use visual::graph::SymbolId;
use visual::semantic::{Content, Holding, PartId, Purity, WidgetSignal};

const ROUND: &str = "A widget cannot hold itself, directly or through the widgets it holds.";
const ABSENT: &str = "The widget this control is an instance of is not in the documents.";
const UNMADE: &str = "No one class makes the widget this control is an instance of: connect its signals to functions of one class that can be built.";
const NO_BAG: &str = "An ItemGrid shows the items of a bag: the game needs a table of Item and a table of Bag, each with rows.";

/// What every control is besides its own class.
const CONTROL: [&str; 4] = ["Control", "CanvasItem", "Node", "Object"];

/// Whether the documents have the items and the bag that make the game link the classes of its
/// cores: without them no class of theirs can be named. The game is made of the tables of
/// every document, so each of the two may be in another.
fn carries_items(input: &Input<'_>) -> bool {
    ["Item", "Bag"].into_iter().all(|table| {
        input.documents().any(|authoring| {
            let held = crate::rows::rows(authoring.symbols(), table, "");
            matches!(held, Ok(Some(held)) if !held.rows.is_empty())
        })
    })
}

/// Give each widget of the documents to the classes that make it.
pub(super) fn gather(
    input: &Input<'_>,
    natives: &Natives,
    family: &Family<'_>,
    program: &mut Program,
    found: &mut Gathered,
) -> Result<(), Refusals> {
    let carries = carries_items(input);
    let mut declared = BTreeSet::new();
    let mut trees = Vec::new();
    for authoring in input.documents() {
        let doc = Doc::new(authoring, natives);
        for content in &doc.symbols().contents {
            let Some(held) = content.widget() else {
                continue;
            };
            let tree = Tree {
                doc,
                content,
                held,
                origin: Origin::declaration(authoring.id(), content.id),
            };
            let grid = held.nodes.iter().find(|node| node.class.of_cores());
            if let Some(grid) = grid.filter(|_| !carries) {
                found.add(tree.refuse(grid.id, NO_BAG));
                continue;
            }
            declared.insert(doc.qual(content.id));
            trees.extend(found.keep(tree.plan(input, family, program))?);
        }
    }
    // What each widget is made of and holds, to resolve the instances.
    let held: BTreeMap<Qual, &Planned<'_>> = trees
        .iter()
        .map(|planned| (planned.tree.id(), planned))
        .collect();
    let sequences = Sequences::of(input, natives);
    for planned in &trees {
        let done = planned.instances(&declared, &held);
        let Some(Some(instances)) = found.keep(done)? else {
            continue;
        };
        found.keep(planned.place((&instances, &sequences), program))?;
    }
    Ok(())
}

struct Tree<'a> {
    doc: Doc<'a>,
    content: &'a Content,
    held: &'a visual::semantic::Widget,
    origin: Origin,
}

/// A tree whose classes and connections are known, before its instances are.
struct Planned<'a> {
    tree: Tree<'a>,
    site: SiteId,
    /// The classes that make it, each with what its signals call.
    targets: Vec<(Qual, Vec<WidgetCall>)>,
    /// The one of them an instance of the widget is made of.
    maker: Option<Qual>,
    /// The timelines the widget has of its own.
    timelines: Vec<Timeline>,
}

impl Planned<'_> {
    /// Whether the widget `from` is `to` or holds it.
    fn reaches(held: &BTreeMap<Qual, &Self>, from: Qual, to: Qual) -> bool {
        let mut seen = BTreeSet::new();
        let mut pending = Vec::from([from]);
        while let Some(id) = pending.pop() {
            if id == to {
                return true;
            }
            if let Some(planned) = held.get(&id).filter(|_| seen.insert(id)) {
                let doc = planned.tree.doc;
                let instances = planned.tree.held.instances();
                pending.extend(instances.map(|(_, child)| doc.class(child)));
            }
        }
        false
    }

    /// The class each instance in it is made of. None when a widget it holds
    /// was refused already.
    fn instances(
        &self,
        declared: &BTreeSet<Qual>,
        held: &BTreeMap<Qual, &Self>,
    ) -> Result<Option<BTreeMap<PartId, Qual>>, Refusal> {
        let tree = &self.tree;
        let mut made = BTreeMap::new();
        for (node, child) in tree.held.instances() {
            let child = tree.doc.class(child);
            let Some(planned) = held.get(&child) else {
                if declared.contains(&child) {
                    return Ok(None);
                }
                return Err(tree.refuse(node, ABSENT));
            };
            if Self::reaches(held, child, tree.id()) {
                return Err(tree.refuse(node, ROUND));
            }
            let maker = planned.maker.ok_or_else(|| tree.refuse(node, UNMADE))?;
            made.insert(node, maker);
        }
        Ok(Some(made))
    }

    /// Give the tree to the classes that make it.
    fn place(
        &self,
        (instances, sequences): (&BTreeMap<PartId, Qual>, &Sequences),
        program: &mut Program,
    ) -> Result<(), Refusal> {
        let root = self.tree.held.nodes.first();
        let root = root.ok_or(Refusal::internal("a widget without a root"))?;
        for (target, calls) in &self.targets {
            let class = program.classes.iter_mut().find(|held| held.id == *target);
            let class = class.ok_or(Refusal::internal("a widget without its class"))?;
            if class.widget.is_some() {
                let why =
                    "A class makes one widget: it or a class it inherits from already has one.";
                return Err(self.tree.refuse(root.id, why));
            }
            let animations = sequences.keyed(class, (&self.tree.held.nodes, &self.timelines));
            class.widget = Some(Box::new(Widget {
                nodes: self.tree.held.nodes.clone(),
                instances: instances.clone(),
                calls: calls.clone(),
                animations: animations.map_err(|why| self.tree.refuse(root.id, why))?,
                site: self.site,
            }));
        }
        Ok(())
    }
}

/// A connection, before it is known which classes make the tree.
struct Heard {
    node: PartId,
    signal: WidgetSignal,
    function: Qual,
    /// The class that declares it, for a method.
    owner: Option<Qual>,
}

/// Whether a function that takes `params` and gives nothing hears `signal`.
fn hears(program: &Program, signal: WidgetSignal, params: &[Ty]) -> bool {
    match signal {
        WidgetSignal::Toggled => matches!(params, [Ty::Bool]),
        WidgetSignal::ItemSelected
        | WidgetSignal::TabChanged
        | WidgetSignal::ItemFocused
        | WidgetSignal::ItemActivated
        | WidgetSignal::ItemMoved
        | WidgetSignal::MoveRefused => matches!(params, [Ty::Int]),
        WidgetSignal::TextChanged | WidgetSignal::TextSubmitted => matches!(params, [Ty::Text]),
        WidgetSignal::ValueChanged => matches!(params, [Ty::Float]),
        WidgetSignal::GuiInput => matches!(params, [Ty::Object(of, _)]
            if program.native(*of).is_some_and(|held| held.name == "InputEvent")),
        _ => params.is_empty(),
    }
}

/// What the function of `signal` has to be.
const fn wanted(signal: WidgetSignal) -> &'static str {
    match signal {
        WidgetSignal::Toggled => {
            "The function of toggled takes one boolean and gives back nothing."
        }
        WidgetSignal::ValueChanged => {
            "The function of value_changed takes one float and gives back nothing."
        }
        WidgetSignal::ItemSelected => {
            "The function of item_selected takes one integer and gives back nothing."
        }
        WidgetSignal::TabChanged => {
            "The function of tab_changed takes one integer and gives back nothing."
        }
        WidgetSignal::TextChanged => {
            "The function of text_changed takes one text and gives back nothing."
        }
        WidgetSignal::TextSubmitted => {
            "The function of text_submitted takes one text and gives back nothing."
        }
        WidgetSignal::ItemFocused
        | WidgetSignal::ItemActivated
        | WidgetSignal::ItemMoved
        | WidgetSignal::MoveRefused => {
            "The function of a signal of an item grid takes one integer and gives back nothing."
        }
        WidgetSignal::GuiInput => {
            "The function of gui_input takes one InputEvent and gives back nothing."
        }
        _ => "The function of this signal takes nothing and gives back nothing.",
    }
}

impl<'a> Tree<'a> {
    fn id(&self) -> Qual {
        self.doc.qual(self.content.id)
    }

    fn refuse(&self, node: PartId, why: &'static str) -> Refusal {
        let reason = Reason::Widget { why, node: node.0 };
        Refusal::at(reason, self.origin.clone())
    }

    fn heard(
        &self,
        program: &Program,
        (node, signal, symbol): (PartId, WidgetSignal, SymbolId),
    ) -> Result<Heard, Refusal> {
        let symbols = self.doc.symbols();
        let declared = symbols.function(symbol);
        let declared = declared.ok_or(Refusal::internal("a handler without its function"))?;
        let owner = declared.owner;
        if owner.is_some_and(|owner| symbols.is_interface(owner)) {
            let why = "A function of an interface has no body: connect one of a class.";
            return Err(self.refuse(node, why));
        }
        if declared.purity == Purity::Waits {
            let why = "A function that waits cannot be connected to a signal.";
            return Err(self.refuse(node, why));
        }
        if declared.remote.is_some() {
            let why = "A function that other games ask for cannot be connected to a signal.";
            return Err(self.refuse(node, why));
        }
        let params = declared.inputs.iter().map(|port| self.doc.ty(port.ty()));
        let params: Vec<Ty> = params.collect();
        if !declared.outputs.is_empty() || !hears(program, signal, &params) {
            return Err(self.refuse(node, wanted(signal)));
        }
        Ok(Heard {
            node,
            signal,
            function: self.doc.qual(symbol),
            owner: declared.runs_for().map(|owner| self.doc.qual(owner)),
        })
    }

    /// The most derived class of the methods that are connected, all of which
    /// are its own or inherited by it.
    fn class(&self, family: &Family<'_>, calls: &[Heard]) -> Result<Option<Qual>, Refusal> {
        let mut found: Option<Qual> = None;
        for call in calls {
            let Some(owner) = call.owner else {
                continue;
            };
            match found {
                Some(class) if family.lineage(class).contains(&owner) => {}
                Some(class) if !family.lineage(owner).contains(&class) => {
                    let why =
                        "The functions of a widget are of one class or of those it inherits from.";
                    return Err(self.refuse(call.node, why));
                }
                _ => found = Some(owner),
            }
        }
        Ok(found)
    }

    /// The class of its own of a widget that calls no method.
    fn own(&self, input: &Input<'_>, site: SiteId, root: &'static str) -> Result<Class, Refusal> {
        if input.is_of_engine(&self.content.name) {
            let why = Reason::Unsupported(Unsupported::EngineClass);
            return Err(Refusal::at(why, self.origin.clone()));
        }
        let id = self.id();
        let above = CONTROL.into_iter().filter(|name| *name != root);
        let engine = std::iter::once(root).chain(above);
        Ok(Class {
            id,
            name: String::from(&*self.content.name),
            base: None,
            is_abstract: false,
            is_interface: false,
            implements: Vec::new(),
            among: Vec::from([id]),
            engine: engine.map(String::from).collect(),
            required: Vec::new(),
            holding: Holding::Identity,
            members: Vec::new(),
            signals: Vec::new(),
            timelines: Vec::new(),
            widget: None,
            machine: None,
            site,
        })
    }

    fn plan(
        self,
        input: &Input<'_>,
        family: &Family<'_>,
        program: &mut Program,
    ) -> Result<Planned<'a>, Refusal> {
        let mut heard = Vec::new();
        for node in &self.held.nodes {
            for (signal, function) in &node.handlers {
                heard.push(self.heard(program, (node.id, *signal, *function))?);
            }
        }
        let site = program.sites.intern(self.origin.clone());
        let root = self.held.nodes.first();
        let root = root.ok_or(Refusal::internal("a widget without a root"))?;
        let engine_root = root.class.engine_class();
        let most = self.class(family, &heard)?;
        let targets: Vec<Qual> = match most {
            Some(class) => {
                let held = program.class(class);
                let held = held.ok_or(Refusal::internal("a widget of a class that is gone"))?;
                if !held.engine.iter().any(|name| name == engine_root) {
                    let why = "The class whose functions the widget calls does not extend the class of its root control.";
                    return Err(self.refuse(root.id, why));
                }
                let built = program.built().map(|held| held.id);
                let heirs = built.filter(|held| family.lineage(*held).contains(&class));
                heirs.collect()
            }
            None => {
                let own = self.own(input, site, engine_root)?;
                let id = own.id;
                program.classes.push(own);
                Vec::from([id])
            }
        };
        // The class whose functions it calls, or the only one that can be.
        let maker = match targets.as_slice() {
            [only] => Some(*only),
            several => most.filter(|class| several.contains(class)),
        };
        let mut makers = Vec::new();
        for target in targets {
            let mut calls = Vec::new();
            for call in &heard {
                let of = call.owner.map(|_| target);
                let function = match of {
                    Some(class) => family.runs(class, call.function),
                    None => call.function,
                };
                if program.function(function, of).is_none() {
                    return Err(Refusal::internal("a handler that was not lowered"));
                }
                calls.push(WidgetCall {
                    node: call.node,
                    signal: call.signal,
                    function,
                    of,
                });
            }
            makers.push((target, calls));
        }
        let timelines = animations::owned(&self.doc, self.content.id, &mut program.sites);
        Ok(Planned {
            tree: self,
            site,
            targets: makers,
            maker,
            timelines,
        })
    }
}
