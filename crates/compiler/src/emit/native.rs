//! Uses of the members of the engine, as calls of the binding.

use super::cross::{Cross, Edge, loosens};
use super::imports::Need;
use super::stmt::Cx;
use super::writer::Writer;
use crate::ir::{Atom, LocalId, Ty};
use crate::live::Set;
use crate::native::{Act, Native, NativeClass, Slot, method, method_of};
use crate::origin::SiteId;
use crate::refusal::Refusal;
use visual::graph::{Builtin, Pin};
use visual::semantic::{Index, NativeSort, Passing, Receiver};

/// One use of a member: where its result goes, what it is and what it is given.
pub(super) struct Use<'s> {
    pub dst: Option<LocalId>,
    pub what: &'s Native,
    pub receiver: Option<Atom>,
    pub args: &'s [Option<Atom>],
    pub site: SiteId,
}

/// The constant argument of the accessors of an indexed property. One whose
/// width is not stated is a case of an enumeration.
fn index(index: Option<Index>, site: &str) -> Vec<String> {
    let each = index.map(|held| {
        let verb = match held.passing {
            Passing::Narrow(_) => "give",
            Passing::Flags => "flags",
            _ => "ordinal",
        };
        let value = super::ty::int(held.value);
        ["support::", verb, "(", &value, ", ", site, ")?"].concat()
    });
    each.into_iter().collect()
}

/// The arguments of a typed call and how the function is named: one that is
/// given a value the engine has a default for goes through its builder.
fn typed(
    (owner, name): (&NativeClass, &str),
    slots: &[Slot],
    given: Vec<Option<String>>,
    chooses: bool,
) -> String {
    let (mut sent, mut chosen) = (Vec::new(), String::new());
    for (slot, value) in slots.iter().zip(given) {
        match value {
            Some(value) if slot.optional && chooses => {
                chosen.push_str(&[".", &method(&slot.name), "(", &value, ")"].concat());
            }
            Some(value) => sent.push(value),
            None => {}
        }
    }
    let sent = sent.join(", ");
    if chosen.is_empty() {
        return [&method_of(owner, name), "(", &sent, ")"].concat();
    }
    [name, "_ex(", &sent, ")", &chosen, ".done()"].concat()
}

/// Whether the binding's inner type has every method of this value type, over
/// what the program holds as it is. It lacks some of a name and of a path, a
/// text is held as one of Rust's own and a callable takes any number of
/// values: all these are called by name.
fn is_typed(owner: &NativeClass) -> bool {
    Builtin::of_label(&owner.name).is_some_and(|of| {
        !matches!(
            of,
            Builtin::StringName | Builtin::NodePath | Builtin::Callable
        )
    })
}

/// What the binding calls the functions of a value type of the engine.
fn inner(name: &str) -> &str {
    match name {
        "AABB" => "Aabb",
        "RID" => "Rid",
        other => other,
    }
}

/// Whether the binding has a function of a value type on the type itself. Only
/// those have builders for the arguments the engine has values for.
fn is_exposed(owner: &NativeClass, name: &str) -> bool {
    match owner.name.as_str() {
        "String" => matches!(
            name,
            "chr" | "humanize_size" | "num" | "num_int64" | "num_scientific" | "num_uint64"
        ),
        "Basis" | "Transform3D" => name == "looking_at",
        _ => owner.sort != NativeSort::Builtin,
    }
}

/// Whether a use works on the instance the method runs for, as one of the
/// classes of the engine it is made from.
fn is_base(cx: &Cx<'_>, owner: &NativeClass, held: &Use<'_>) -> bool {
    let class = cx.function.owner.and_then(|of| cx.program.class(of));
    owner.sort == NativeSort::Class
        && cx.is_own(held.receiver)
        && class.is_some_and(|class| class.engine.iter().any(|name| *name == *owner.name))
}

/// What a use works on, up to the name of the member.
fn subject(cx: &Cx<'_>, owner: &NativeClass, held: &Use<'_>) -> String {
    let site = cx.blame(held.site, Pin::Target);
    let path = cx.names.class_path(owner.id);
    let free = matches!(
        held.what.act,
        Act::Call {
            receiver: Receiver::Static,
            ..
        }
    );
    match owner.sort {
        NativeSort::Builtin => match (is_exposed(owner, &held.what.name), owner.name.as_str()) {
            (true, "String") => String::from("godot::builtin::GString::"),
            (true, name) => ["godot::builtin::", inner(name), "::"].concat(),
            (false, name) => ["godot::builtin::inner::Inner", inner(name), "::"].concat(),
        },
        NativeSort::Utility => String::from("godot::global::"),
        NativeSort::Singleton if !free => [&path, "::singleton()."].concat(),
        _ if free => [&path, "::"].concat(),
        _ if is_base(cx, owner, held) => ["own.clone().upcast_mut::<", &path, ">()."].concat(),
        _ => {
            let place = held.receiver.map_or_else(String::new, |atom| cx.seen(atom));
            [
                "support::resolve::<",
                &path,
                ">(&",
                &place,
                ", ",
                &site,
                ")?.",
            ]
            .concat()
        }
    }
}

/// The object a use works on, for what is reached by its name alone.
fn anything(cx: &Cx<'_>, held: &Use<'_>) -> String {
    let site = cx.blame(held.site, Pin::Target);
    let place = held.receiver.map_or_else(String::new, |atom| cx.seen(atom));
    ["support::resolve(&", &place, ", ", &site, ")?"].concat()
}

/// `place` as an argument of a function called by its name. A collection says
/// what it holds: one that asks for it takes no other, and one that does not
/// takes it too.
pub(super) fn named(cross: &Cross<'_>, (ty, passing): (&Ty, Passing), place: &str) -> String {
    let typed = matches!(ty, Ty::List(_) | Ty::Set(_) | Ty::Map(..));
    if !typed || passing != Passing::Natural {
        return cross.value((ty, Passing::Variant), place);
    }
    let own = Cross {
        edge: Edge::Own,
        ..*cross
    };
    [&own.value((ty, passing), place), ".to_variant()"].concat()
}

/// The text of the use and how the engine spells what it gives.
fn text(cx: &Cx<'_>, owner: &NativeClass, held: &Use<'_>, site: &str) -> (String, Option<Passing>) {
    let what = held.what;
    let blamed: Vec<String> = what
        .args
        .iter()
        .map(|slot| cx.blame(held.site, slot.pin))
        .collect();
    let places = held.args.iter().map(|atom| atom.map(|atom| cx.seen(atom)));
    let crossing = blamed.iter().map(|site| Cross {
        names: cx.names,
        edge: Edge::Engine,
        site,
    });
    // A text of the source is the one the engine already has.
    let kept: Vec<Option<String>> = what
        .args
        .iter()
        .zip(held.args)
        .map(|(slot, atom)| {
            let Some(Atom::Local(id)) = atom else {
                return None;
            };
            let text = cx.texts.get(id)?;
            super::fold::is_given(cx.program, what, slot)
                .then(|| ["support::gstring(", &super::ty::quoted(&text.literal), ")"].concat())
        })
        .collect();
    let slots = what.args.iter().zip(places).zip(crossing).zip(&kept);
    let loose = || -> Vec<String> {
        let each = slots.clone().filter_map(|(((slot, place), cross), kept)| {
            if let Some(kept) = kept {
                return Some([kept, ".to_variant()"].concat());
            }
            Some(cross.value((&slot.ty, Passing::Variant), &place?))
        });
        each.collect()
    };
    // A tool changes the nodes of a scene by planning it, like it does their properties.
    if let Some(call) = crate::tools::planned(owner, what).filter(|_| cx.program.tools) {
        let object = anything(cx, held);
        let call = ["\"", call, "\""].concat();
        let given = ["&[", &loose().join(", "), "]"].concat();
        let plan = [&object, ", ", &call, ", ", &given, ", ", site].concat();
        return (["crate::plan::node(", &plan, ")?"].concat(), None);
    }
    // A property written by its name takes a collection as one argument does.
    let kept_as = || -> Vec<String> {
        let each = slots.clone().filter_map(|(((slot, place), cross), kept)| {
            if let Some(kept) = kept {
                return Some([kept, ".to_variant()"].concat());
            }
            Some(named(&cross, (&slot.ty, slot.passing), &place?))
        });
        each.collect()
    };
    let name = ["\"", &what.name, "\""].concat();
    let scripted = matches!(owner.sort, NativeSort::Script { .. });
    match &what.act {
        Act::Invoke { receiver } => {
            let args = ["&[", &kept_as().join(", "), "]"].concat();
            let (function, on) = match receiver {
                Receiver::Static => ("support::invoke_static(", super::ty::quoted(&owner.name)),
                Receiver::Instance => ("support::invoke(", anything(cx, held)),
            };
            let call = [&on, ", ", &name, ", ", &args, ", ", site].concat();
            ([function, &call, ")?"].concat(), Some(Passing::Variant))
        }
        Act::Call { dynamic, .. } => {
            let given: Vec<Option<String>> = slots.clone().map(typed_argument).collect();
            let chooses = is_exposed(owner, &what.name);
            if let (NativeSort::Builtin, Some(atom)) = (&owner.sort, held.receiver) {
                let place = cx.seen(atom);
                if is_typed(owner) {
                    let call = typed((owner, &what.name), &what.args, given, chooses);
                    // What the binding has on the type itself, its inner one lacks.
                    let on = if chooses {
                        [&place, "."].concat()
                    } else {
                        let inner = inner(&owner.name);
                        [
                            "godot::builtin::inner::Inner",
                            inner,
                            "::from_outer(&",
                            &place,
                            ").",
                        ]
                        .concat()
                    };
                    return ([on, call].concat(), None);
                }
                let args = ["&[", &loose().join(", "), "]"].concat();
                let held = [&place, ".to_variant().call(", &name, ", ", &args, ")"].concat();
                return (held, Some(Passing::Variant));
            }
            let utility = owner.sort == NativeSort::Utility;
            if *dynamic && utility && slots.len() == 1 {
                // The binding has no argument of its own here: all are the list.
                let args = ["(&[", &loose().join(", "), "])"].concat();
                let name = method(&what.name);
                let subject = subject(cx, owner, held);
                return ([&subject, name.as_str(), &args].concat(), None);
            }
            let mut call = typed((owner, &what.name), &what.args, given, chooses);
            if *dynamic {
                // A function of any number of arguments takes the rest as a list.
                call.pop();
                call.push_str(if call.ends_with('(') {
                    "&[])"
                } else {
                    ", &[])"
                });
            }
            ([&subject(cx, owner, held), call.as_str()].concat(), None)
        }
        Act::Read { getter, .. } if getter.is_empty() => {
            let object = anything(cx, held);
            let read = ["support::read(", &object, ", ", &name, ", ", site, ")?"].concat();
            (read, Some(Passing::Variant))
        }
        Act::Read { getter, index: at } => {
            let args = index(*at, site).join(", ");
            let subject = subject(cx, owner, held);
            ([&subject, &method(getter), "(", &args, ")"].concat(), None)
        }
        Act::Write { .. } if cx.program.tools && crate::tools::is_kept(owner) => {
            let object = anything(cx, held);
            let value = ["&", &kept_as().concat()].concat();
            let plan = [&object, ", ", &name, ", ", &value, ", ", site].concat();
            (["crate::plan::set(", &plan, ")?"].concat(), None)
        }
        Act::Write { setter, .. } if setter.is_empty() || scripted => {
            let object = anything(cx, held);
            let value = ["&", &kept_as().concat()].concat();
            let write = [&object, ", ", &name, ", ", &value, ", ", site].concat();
            (["support::write(", &write, ")?"].concat(), None)
        }
        Act::Write { setter, index: at } => {
            let mut args = index(*at, site);
            args.extend(slots.clone().filter_map(typed_argument));
            let subject = subject(cx, owner, held);
            (
                [&subject, &method(setter), "(", &args.join(", "), ")"].concat(),
                None,
            )
        }
    }
}

/// A slot of a call: where its value is, how it crosses and, for a text of
/// the source, what the engine already has.
type Given<'a> = (((&'a Slot, Option<String>), Cross<'a>), &'a Option<String>);

/// The argument a typed call of the binding takes for one slot.
fn typed_argument((((slot, place), cross), kept): Given<'_>) -> Option<String> {
    Some(match kept {
        Some(kept) if slot.passing == Passing::Variant => ["&", kept, ".to_variant()"].concat(),
        Some(kept) => ["&", kept].concat(),
        None => cross.argument((&slot.ty, slot.passing), &place?),
    })
}

/// Whether the text of a use calls a method of a trait of the binding.
fn needs_traits(tools: bool, owner: &NativeClass, held: &Use<'_>) -> bool {
    let what = held.what;
    let planned = tools && crate::tools::is_kept(owner);
    let (free, mut loose) = match &what.act {
        Act::Call { receiver, dynamic } => (*receiver == Receiver::Static, *dynamic),
        Act::Invoke { .. } => (false, true),
        Act::Read { .. } => (false, false),
        Act::Write { setter, .. } => (false, setter.is_empty() || planned),
    };
    loose |= matches!(owner.sort, NativeSort::Script { .. });
    let called = match owner.sort {
        NativeSort::Singleton => !free,
        NativeSort::Builtin => !free && !is_typed(owner),
        _ => false,
    };
    let given = what.args.iter().zip(held.args);
    let mut given = given.filter(|(_, atom)| atom.is_some());
    called || given.any(|(slot, _)| loose || loosens(&slot.ty, slot.passing))
}

pub(super) fn write(
    w: &mut Writer,
    cx: &Cx<'_>,
    held: &Use<'_>,
    live: &Set,
) -> Result<(), Refusal> {
    w.require(Need::Support);
    let owner = cx.program.native(held.what.owner);
    let owner = owner.ok_or(Refusal::internal("a member of an unknown native class"))?;
    if needs_traits(cx.program.tools, owner, held) {
        w.require(Need::Godot);
    }
    let site = held.site.number().to_string();
    let (text, passing) = text(cx, owner, held, &site);
    let line = match &held.what.result {
        None => [&text, ";"].concat(),
        Some(slot) => {
            let cross = Cross {
                names: cx.names,
                edge: Edge::Engine,
                site: &site,
            };
            let passing = match passing {
                Some(found) => found,
                None => slot.passing,
            };
            match held.dst.filter(|dst| live.contains(dst)) {
                Some(dst) => {
                    let taken = cross.taken((&slot.ty, passing), &text);
                    [&cx.local(dst), " = ", &taken, ";"].concat()
                }
                // Nobody reads it, so it is not converted either.
                None => ["let _ = ", &text, ";"].concat(),
            }
        }
    };
    w.site_line(held.site, &line);
    if held.what.reads {
        return Ok(());
    }
    cx.outlived(w, held.site)
}
