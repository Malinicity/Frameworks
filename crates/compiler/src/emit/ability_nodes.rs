//! The nodes of an ability graph as lines of the function they are in: what
//! each does to the world of the core and what makes the graph wait.

use super::ability::{CORE, parts, step_of};
use super::ability_shared::held_by;
use super::imports::Need;
use super::stmt::Cx;
use super::writer::Writer;
use crate::ability_names::NO_ROW;
use crate::ir::{Atom, Awaited, Function, LocalId, Variant};
use crate::live::Set;
use crate::origin::SiteId;
use crate::refusal::Refusal;
use visual::graph::AbilityNode;

/// The place in its table of the row a name pin names, none when it was left
/// empty.
fn place(atom: Atom) -> Option<String> {
    match atom {
        Atom::Int(NO_ROW) => None,
        Atom::Int(at) => Some(at.to_string()),
        // Every name was resolved; a row that is not there faults where used.
        _ => Some(String::from("usize::MAX")),
    }
}

/// The argument of the pin at `slot`, which names a row.
fn row(may_be_empty: bool, atoms: &[Atom], slot: u8) -> String {
    let atom = atoms.get(usize::from(slot)).copied();
    match atom.and_then(place) {
        Some(at) if may_be_empty => ["Some(", &at, ")"].concat(),
        Some(at) => at,
        None => String::from("None"),
    }
}

/// What a node of an ability does, or reads.
pub(super) fn serve(
    w: &mut Writer,
    cx: &Cx<'_>,
    (node, dst): (AbilityNode, Option<LocalId>),
    (atoms, live, site): (&[Atom], &Set, SiteId),
) {
    let number = site.number().to_string();
    let read = |at: usize| cx.read(atoms, at, live);
    let first = || {
        let named = node.names(0);
        named.map_or_else(String::new, |named| row(named.may_be_empty, atoms, 0))
    };
    let (name, args): (&str, Vec<String>) = match node {
        AbilityNode::Commit => ("commit", Vec::new()),
        AbilityNode::End => ("end", Vec::from([read(0)])),
        AbilityNode::Level => ("level", Vec::new()),
        AbilityNode::Apply => {
            let on = ["(", &first(), ", ", &read(1), ")"].concat();
            let brought = |tag: u8| {
                let named = row(true, atoms, tag);
                ["(", &named, ", ", &read(usize::from(tag) + 1), ")"].concat()
            };
            let brought = ["[", &brought(2), ", ", &brought(4), "]"].concat();
            ("apply", Vec::from([on, brought]))
        }
        AbilityNode::Cue => {
            // After the six pins: whether each of the optional ones was given.
            // The value of one left alone is still read, or it would be unused.
            let given =
                |flag: usize, at: usize| [&read(flag), ".then_some(", &read(at), ")"].concat();
            let [place, way, by] = [given(6, 2), given(7, 3), given(8, 5)];
            let told = ["(", &[place, way, read(4), by].join(", "), ")"].concat();
            ("cue", Vec::from([first(), read(1), told]))
        }
        AbilityNode::AddCue => ("add_cue", Vec::from([first()])),
        AbilityNode::RemoveCue => ("remove_cue", Vec::from([first()])),
        AbilityNode::Send => {
            let sent = [&first(), ", ", &read(1), ", ", &read(2)].concat();
            ("send", Vec::from([["(", &sent, ")"].concat()]))
        }
        AbilityNode::Attribute => ("attribute", Vec::from([first(), read(1)])),
        AbilityNode::HasTag => ("has_tag", Vec::from([first(), read(1)])),
        AbilityNode::OwnerRow => {
            let own = String::from("own");
            ("owner_row", Vec::from([own, read(0)]))
        }
        _ => return,
    };
    // What names something of the rules can fault, and is told the instance.
    let named = !matches!(
        node,
        AbilityNode::Commit | AbilityNode::End | AbilityNode::Level | AbilityNode::OwnerRow
    );
    let mut passed = Vec::from([String::from("cx")]);
    if named {
        passed.push(String::from("own"));
    }
    passed.extend(args);
    if named {
        passed.push(number);
    }
    let fallible = if named { "?" } else { "" };
    let call = [name, "(", &passed.join(", "), ")", fallible].concat();
    w.require(Need::Support);
    let line = [CORE, "::", &call, ";"].concat();
    match dst {
        Some(dst) => w.site_line(site, &[&cx.target(Some(dst), live), " = ", &line].concat()),
        None => w.site_line(site, &line),
    }
}

/// What makes the graph wait; this activation of the function ends after it.
/// The caller writes that end.
pub(super) fn arm(
    w: &mut Writer,
    cx: &Cx<'_>,
    (awaited, part): (&Awaited, u32),
    (captured, after, site): (&[LocalId], &Set, SiteId),
) -> Result<(), Refusal> {
    let class = cx.function.owner;
    let class = class.ok_or(Refusal::internal("a wait outside a class"))?;
    // A value that the step also keeps is copied.
    let mut held: Set = captured.iter().copied().collect();
    held.extend(after.iter().copied());
    // What a wait asks for once it is ready is sent after it, never kept in it.
    let mut request = None;
    let spec = match awaited {
        Awaited::Time(seconds) => ["Delay(", &cx.read(&[*seconds], 0, &held), ")"].concat(),
        Awaited::Ability { node, args } => {
            let mut each: Vec<String> = (0..)
                .zip(args)
                .map(|(slot, _)| {
                    let read = || cx.read(args, usize::from(slot), &held);
                    let named = node.names(slot);
                    named.map_or_else(read, |named| row(named.may_be_empty, args, slot))
                })
                .collect();
            if *node == AbilityNode::WaitEvent {
                each.pop();
                request = args.last().copied().and_then(place);
            }
            waited(*node, &each)?
        }
        _ => return Err(Refusal::internal("a wait an ability cannot do")),
    };
    let handler = match cx.function.variant {
        Variant::Event { index, .. } => index,
        Variant::Resume { handler, .. } => handler,
        _ => return Err(Refusal::internal("a wait of an ability outside an event")),
    };
    let parts = parts(cx.program, class);
    let found = parts.iter().enumerate().find(|(_, held)| {
        let same = |held: &Function| {
            matches!(held.variant, Variant::Resume { handler: of, part: found, .. }
                if of == handler && found == part)
        };
        held.id == cx.function.id && same(held)
    });
    let (at, resumes) =
        found.ok_or(Refusal::internal("a wait of an ability without its resume"))?;
    let kept: Vec<String> = captured
        .iter()
        .zip(held_by(resumes))
        .map(|(local, (_, is_shared))| {
            let read = || cx.read(&[Atom::Local(*local)], 0, after);
            if !is_shared {
                read()
            } else if cx.borrowed.contains(local) {
                ["std::rc::Rc::clone(", &cx.name(*local), ")"].concat()
            } else {
                ["std::rc::Rc::new(", &read(), ")"].concat()
            }
        })
        .collect();
    let name = step_of(cx.names, class);
    let mut step = ["crate::classes::", &name, "::S", &at.to_string()].concat();
    if !kept.is_empty() {
        step = [&step, "(", &kept.join(", "), ")"].concat();
    }
    let number = site.number().to_string();
    w.require(Need::Support);
    let asked = match request {
        Some(request) => [" ", CORE, "::ask(cx, own, ", &request, ", ", &number, ")?;"].concat(),
        None => String::new(),
    };
    let line = [
        "{ let spec = ",
        CORE,
        "::Spec::",
        &spec,
        "; let step = ",
        &step,
        "; ",
        CORE,
        "::wait(cx, own, spec, step, ",
        &number,
        ")?;",
        &asked,
        " }",
    ];
    w.site_line(site, &line.concat());
    Ok(())
}

fn waited(node: AbilityNode, args: &[String]) -> Result<String, Refusal> {
    let one = |name: &str| Ok([name, "(", &args.join(", "), ")"].concat());
    match node {
        AbilityNode::Repeat => one("repeat"),
        AbilityNode::WaitEvent => one("Event"),
        AbilityNode::Condition => Ok(String::from("Delay(0.0_f64)")),
        AbilityNode::WaitPress => Ok(String::from("Press")),
        AbilityNode::WaitRelease => Ok(String::from("Release")),
        AbilityNode::WaitConfirm => Ok(String::from("Confirm")),
        AbilityNode::TagAdded => one("TagAdded"),
        AbilityNode::TagRemoved => one("TagRemoved"),
        AbilityNode::AttributeChanged => one("Attribute"),
        AbilityNode::Threshold => one("Threshold"),
        AbilityNode::EffectApplied => one("EffectApplied"),
        AbilityNode::EffectRemoved => one("EffectRemoved"),
        _ => Err(Refusal::internal(
            "a node of an ability that waits for nothing",
        )),
    }
}
