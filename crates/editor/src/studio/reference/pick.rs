//! What the author can do with each thing the engine offers, from where they
//! are: the entries of the palette and of the choices of a wire.

use super::Held;
use crate::storage::preferences::Favorite;
use crate::studio::help::acts;
use visual::authoring::{Inherited, Refactor, Usage};
use visual::catalog::{Availability, Dragged, Entry, Form, Offer, Owner, Unavailable, Wanted};
use visual::graph::{DataType, SymbolId, Tie, ValueType};
use visual::semantic::{NativeSort, Receiver, Symbols};

/// Most entries shown for one search.
const MOST: usize = 60;

/// What choosing an entry does.
#[derive(Debug)]
pub(crate) enum Deed {
    Use(Box<Offer>, Usage),
    Refactor(Box<Refactor>),
    /// Nothing, and why.
    Refused(&'static str),
}

#[derive(Debug)]
pub(crate) struct Pick {
    pub label: String,
    /// The class that declares it.
    pub owner: String,
    pub help: Box<str>,
    pub deed: Deed,
}

impl Pick {
    pub const fn is_usable(&self) -> bool {
        !matches!(self.deed, Deed::Refused(_))
    }

    /// What the user keeps at hand when this is made a favorite.
    pub fn favorite(&self) -> Favorite {
        Favorite::new(&self.owner, &self.label)
    }
}

/// Where the author is.
pub(crate) struct Seen<'a> {
    pub symbols: &'a Symbols,
    /// The class the graph in front runs as an instance of.
    pub writing: Option<SymbolId>,
    /// The declaration in the Inspector.
    pub inspected: Option<SymbolId>,
    /// The type of the pin a wire comes from, and whether it is an output.
    pub wire: Option<(ValueType, bool)>,
}

const fn reason(of: Unavailable) -> &'static str {
    match of {
        Unavailable::Absent => "The Rust binding does not have it",
        Unavailable::Address => "It works with raw memory, which graphs do not",
        Unavailable::Replaced => "A node of the language does this",
        Unavailable::Scripting => "It runs code of a scripting language",
        Unavailable::Threads => "It belongs to another thread",
        Unavailable::Untyped => "Nobody states its type",
    }
}

/// Why the API of the Godot editor is not offered.
const EDITOR: &str = "Requires the Godot editor API. Choose a Frameworks tool operation.";

const CONNECT: Tie = Tie::Connect {
    deferred: false,
    once: false,
};

/// The verbs that apply to `form` for the wire that is being dragged: one of
/// execution reaches only what is a step, and an input wants a value.
fn usages(form: &Form, wire: Option<(ValueType, bool)>) -> Vec<(&'static str, Usage)> {
    let stepping = matches!(wire, Some((ValueType::Execution, _)));
    let wanting = matches!(wire, Some((ValueType::Data(_), false)));
    let all: &[(&str, Usage, bool)] = match form {
        Form::Method { reads: true, .. } => &[("Call ", Usage::Call, false)],
        Form::Method { .. } => &[("Call ", Usage::Call, true)],
        Form::Property { setter, .. } if setter.is_empty() => &[("Get ", Usage::Get, false)],
        Form::Property { .. } => &[("Get ", Usage::Get, false), ("Set ", Usage::Set, true)],
        Form::Signal { .. } => &[
            ("On ", Usage::Handler, true),
            ("Emit ", Usage::Emit, true),
            ("Await ", Usage::Await, true),
            ("Connect ", Usage::Listen(CONNECT), true),
            ("Disconnect ", Usage::Listen(Tie::Disconnect), true),
            ("Disconnect all ", Usage::Listen(Tie::DisconnectAll), true),
            ("Is connected ", Usage::Listen(Tie::Asks), false),
        ],
        Form::Constant(_) => &[("", Usage::Get, false)],
    };
    let kept = all.iter().filter(|(_, usage, steps)| {
        let gives = matches!(usage, Usage::Call | Usage::Get);
        (*steps || !stepping) && (gives || !wanting)
    });
    kept.map(|(verb, usage, _)| (*verb, *usage)).collect()
}

impl Seen<'_> {
    /// The class a change of classes is about: the one in the Inspector, or
    /// the one being written.
    fn class(&self) -> Option<SymbolId> {
        let inspected = self.inspected;
        let class = inspected.filter(|id| self.symbols.class(*id).is_some());
        class.or(self.writing)
    }
}

/// What can be done with the class `owner` itself.
fn of_class(held: &Held, owner: &Owner, seen: &Seen<'_>, out: &mut Vec<Pick>) {
    let Some(offer) = held.catalog.offer_class(&owner.name) else {
        return;
    };
    if owner.availability == Availability::Editor {
        return;
    }
    let mut add = |verb: &str, refactor: Refactor| {
        out.push(Pick {
            label: [verb, &owner.name].concat(),
            owner: String::from("class"),
            help: owner.help.clone(),
            deed: Deed::Refactor(Box::new(refactor)),
        });
    };
    // The pinned binding admits only classes of the engine as a base.
    let base = owner.creatable && !matches!(owner.sort, NativeSort::Script { .. });
    if let Some(class) = seen.class().filter(|_| base)
        && owner.availability == Availability::Available
        && !seen.symbols.settings.tool
    {
        let base = Box::new(offer.clone());
        add("Extend ", Refactor::Extend { class, base });
    }
    add("Use as a type: ", Refactor::Take(Box::new(offer)));
}

fn of_member(
    held: &Held,
    (owner, entry): (&Owner, &Entry),
    (seen, context): (&Seen<'_>, &[&str]),
    out: &mut Vec<Pick>,
) {
    let inherited = context.contains(&&*owner.name);
    let runs = matches!(entry.form, Form::Method { reads: false, .. });
    let needs = match entry.form {
        Form::Constant(_)
        | Form::Method {
            receiver: Receiver::Static,
            ..
        } => "",
        _ if inherited || matches!(owner.sort, NativeSort::Singleton | NativeSort::Utility) => "",
        _ => "It needs a target: the object it is done to.\n",
    };
    let cost = entry.cost(owner).map(|cost| [cost, "\n"].concat());
    let cost: String = cost.into_iter().collect();
    let mut add = |label: String, deed: Deed| {
        let refused = match &deed {
            Deed::Refused(why) => [*why, ".\n"].concat(),
            _ => String::new(),
        };
        let acts = match &deed {
            Deed::Refused(_) => "",
            Deed::Use(_, usage) => acts(runs || !matches!(usage, Usage::Call | Usage::Get)),
            Deed::Refactor(_) => "It changes the declarations of the document.",
        };
        let parts = [&refused, needs, acts, "\n", &*cost];
        let help = [&parts.concat(), &*entry.help].concat();
        out.push(Pick {
            label,
            owner: String::from(&*owner.name),
            help: help.trim_start().into(),
            deed,
        });
    };
    if let Availability::Unavailable(why) = entry.availability {
        add(String::from(&*entry.name), Deed::Refused(reason(why)));
        return;
    }
    if entry.availability == Availability::Editor {
        add(String::from(&*entry.name), Deed::Refused(EDITOR));
        return;
    }
    let Some(offer) = held.catalog.offer(owner, entry) else {
        return;
    };
    if let Form::Method {
        overridable: true,
        receiver: Receiver::Instance,
        ..
    } = entry.form
    {
        // The engine calls these; a class has its own or it has none.
        let extends = |class: &SymbolId| {
            let lineage = seen.symbols.engine_lineage(*class);
            lineage.contains(&&*owner.name)
        };
        if let Some(class) = seen
            .class()
            .filter(|class| seen.wire.is_none() && extends(class))
        {
            let inherited = Inherited::Offered(Box::new(offer));
            let refactor = Refactor::Override { class, inherited };
            let deed = Deed::Refactor(Box::new(refactor));
            add(["Override ", &entry.name].concat(), deed);
        }
        return;
    }
    for (verb, usage) in usages(&entry.form, seen.wire) {
        if usage == Usage::Handler && !inherited {
            continue;
        }
        let deed = Deed::Use(Box::new(offer.clone()), usage);
        add([verb, &entry.name].concat(), deed);
    }
}

/// The verbs entries begin with, which are not part of the name of a member.
const VERBS: [&str; 10] = [
    "Call",
    "Get",
    "Set",
    "On",
    "Emit",
    "Await",
    "Connect",
    "Disconnect",
    "Override",
    "Extend",
];

/// What `held` offers for `text` where the author is, the best first. The
/// verb of an entry can be typed before the name of the member.
pub(in crate::studio) fn picks(held: &Held, seen: &Seen<'_>, text: &str) -> Vec<Pick> {
    let mut out = Vec::new();
    let said = text.trim_start().split_once(char::is_whitespace);
    if let Some((verb, name)) = said.filter(|(_, name)| !name.trim().is_empty())
        && let Some(verb) = VERBS.iter().find(|held| held.eq_ignore_ascii_case(verb))
    {
        // Only a class extends, so members must not take the places of what is shown.
        out = named(held, seen, name, *verb == "Extend");
        out.retain(|pick| pick.label.split(' ').next() == Some(*verb));
    }
    for pick in named(held, seen, text, false) {
        let same = |held: &Pick| held.label == pick.label && held.owner == pick.owner;
        if !out.iter().any(same) {
            out.push(pick);
        }
    }
    out.truncate(MOST);
    out
}

/// The classes of the engine that the class being written inherits from.
fn context<'a>(seen: &Seen<'a>) -> Vec<&'a str> {
    let symbols = seen.symbols;
    let written = seen.writing.into_iter();
    let written = written.flat_map(|class| symbols.engine_lineage(class));
    written.collect()
}

/// Everything `held` offers of the class `name`, the class itself first; `None`
/// when there is no such class.
pub(super) fn of_owner(held: &Held, seen: &Seen<'_>, name: &str) -> Option<Vec<Pick>> {
    let owner = held.catalog.owner(name)?;
    let context = context(seen);
    let mut out = Vec::new();
    of_class(held, owner, seen, &mut out);
    for entry in &owner.members {
        of_member(held, (owner, entry), (seen, &context), &mut out);
    }
    Some(out)
}

/// What `held` offers for the members and classes `text` names.
fn named(held: &Held, seen: &Seen<'_>, text: &str, classes: bool) -> Vec<Pick> {
    let lineage = |class: SymbolId| seen.symbols.engine_lineage(class);
    let context = context(seen);
    let wired = match seen.wire {
        Some((ValueType::Data(ty), _)) => Some(ty),
        Some((ValueType::Unknown, _)) => return Vec::new(),
        _ => None,
    };
    let names: Vec<&str> = match wired {
        Some(DataType::Object(class)) => lineage(class),
        _ => Vec::new(),
    };
    let wanted = Wanted {
        text,
        context: &context,
        pin: wired.map(|ty| match ty {
            DataType::Object(_) => Dragged::Object(&names),
            DataType::Enum(id) => match seen.symbols.enumeration(id) {
                Some(held) if held.source.is_engine() => Dragged::Case(&held.name),
                _ => Dragged::Value(ty),
            },
            other => Dragged::Value(other),
        }),
        gives: seen.wire.is_some_and(|(_, output)| !output),
        classes,
    };
    let mut out = Vec::new();
    for found in held.index.search(&held.catalog, &wanted) {
        match found.entry {
            Some(entry) => {
                of_member(held, (found.owner, entry), (seen, &context), &mut out);
            }
            None if seen.wire.is_none() => of_class(held, found.owner, seen, &mut out),
            None => {}
        }
        if out.len() >= MOST {
            out.truncate(MOST);
            break;
        }
    }
    out
}
