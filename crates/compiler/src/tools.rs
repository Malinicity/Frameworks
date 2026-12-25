//! What belongs to the Godot editor and what belongs to the game.
//!
//! A game has nothing of the editor, so code of the game that reaches it is
//! refused with the way that leads there. A tool of the editor changes what
//! the author is working on, so it may only do what can be undone: what would
//! change a node, a resource or a file at once is refused.

use crate::aid::Aid;
use crate::ir::{Callee, Function, Program, Qual, Rvalue, Stmt, Term, Ty};
use crate::native::{Act, Native, NativeClass};
use crate::origin::{Origin, SiteId};
use crate::refusal::{Gathered, Reason, Refusal, Unsupported};
use std::collections::VecDeque;
use visual::semantic::{NativeSort, Receiver};

/// What a tool leaves as it is, apart from the properties it plans.
const KEPT: [&str; 2] = ["Node", "Resource"];

pub(crate) fn check(program: &Program, found: &mut Gathered) -> Result<(), Refusal> {
    for (at, function) in program.functions.iter().enumerate() {
        let problem = edits(program, function)
            .or_else(|| program.tools.then(|| undone(program, function)).flatten());
        let Some((why, site)) = problem else {
            continue;
        };
        let origin = program.sites.get(site).cloned();
        let origin = origin.ok_or(Refusal::internal("a site that does not exist"))?;
        let refused = Refusal::at(Reason::Unsupported(why), origin);
        found.add(refused.and(way(program, at)));
    }
    for class in &program.classes {
        let known = |name: &String| {
            let mut natives = program.natives.iter();
            natives.any(|held| held.editor && held.name == *name)
        };
        let held = |ty: &Ty| {
            objects(ty, &mut |of| {
                program.native(of).is_some_and(|held| held.editor)
            })
        };
        let typed = class.members.iter().any(|member| held(&member.ty))
            || class
                .signals
                .iter()
                .any(|signal| signal.params.iter().any(|(_, ty)| held(ty)));
        if typed || class.engine.iter().any(known) {
            let origin = program.sites.get(class.site).cloned();
            let why = Reason::Unsupported(Unsupported::EditorOnly);
            found.add(Refusal::new(why).found_at(origin.as_ref()));
        }
    }
    Ok(())
}

/// The calls that lead to the function at `place`, the nearest first, by the
/// shortest way from one that nothing calls.
fn way(program: &Program, place: usize) -> Vec<Origin> {
    let calls = |from: &Function, to: &Function| {
        let stmts = from.blocks.iter().flat_map(|block| &block.stmts);
        let mut sites = stmts.filter_map(|stmt| match stmt {
            Stmt::Call { callee, site, .. } if is(program, *callee, to) => Some(*site),
            _ => None,
        });
        sites.next()
    };
    let mut seen = vec![false; program.functions.len()];
    let mut next = VecDeque::from([(place, Vec::new())]);
    let mut longest: Vec<SiteId> = Vec::new();
    while let Some((at, way)) = next.pop_front() {
        let Some(to) = program.functions.get(at) else {
            break;
        };
        let mut called = false;
        for (from, function) in program.functions.iter().enumerate() {
            let Some(site) = calls(function, to) else {
                continue;
            };
            called = true;
            if let Some(seen) = seen.get_mut(from).filter(|seen| !**seen) {
                *seen = true;
                let mut way = way.clone();
                way.push(site);
                next.push_back((from, way));
            }
        }
        longest = way;
        if !called {
            break;
        }
    }
    let origins = longest.iter().filter_map(|site| program.sites.get(*site));
    origins.cloned().collect()
}

fn is(program: &Program, callee: Callee, function: &Function) -> bool {
    let called = program.called(callee);
    called.is_some_and(|called| std::ptr::eq(called, function))
}

/// Whether an object of `class` is part of what the author works on.
pub(crate) fn is_kept(class: &NativeClass) -> bool {
    let is = |name: &&str| class.name == **name || class.lineage.iter().any(|held| held == *name);
    matches!(class.sort, NativeSort::Class | NativeSort::Script { .. }) && KEPT.iter().any(is)
}

fn objects(ty: &Ty, held: &mut impl FnMut(Qual) -> bool) -> bool {
    match ty {
        Ty::Object(class, _) | Ty::Weak(class) | Ty::Stored(class) | Ty::Enum(class) => {
            held(*class)
        }
        Ty::List(of) | Ty::Set(of) | Ty::Maybe(of) => objects(of, held),
        Ty::Map(by, of) => objects(by, held) || objects(of, held),
        _ => false,
    }
}

/// What `function` of a game uses of the editor, and where.
fn edits(program: &Program, function: &Function) -> Option<(Unsupported, SiteId)> {
    let mut known = |class| program.native(class).is_some_and(|held| held.editor);
    let stmts = function.blocks.iter().flat_map(|block| &block.stmts);
    let mut sites = stmts.filter_map(|stmt| match stmt {
        Stmt::Native { what, site, .. } if known(what.owner) => Some(*site),
        Stmt::Serve { what, site, .. } if !program.tools && what.is_tool() => Some(*site),
        _ => None,
    });
    let used = sites.next().or_else(|| {
        let mut held = function.locals.iter();
        let held = held.any(|local| objects(&local.ty, &mut known));
        let returned = function.results.iter().any(|ty| objects(ty, &mut known));
        (held || returned).then_some(function.site)
    });
    used.map(|site| (Unsupported::EditorOnly, site))
}

/// What `function` of a tool does that could not be undone, and where. A tool
/// does nothing but look and plan: what is not known to do only that is refused.
fn undone(program: &Program, function: &Function) -> Option<(Unsupported, SiteId)> {
    let stmts = function.blocks.iter().flat_map(|block| &block.stmts);
    let mut sites = stmts.filter_map(|stmt| match stmt {
        Stmt::Native { what, site, .. } if changes(program, what) => Some(*site),
        Stmt::Serve {
            what, class, site, ..
        } if !leaves(*what) && !(*what == Aid::Make && is_inert(program, *class)) => Some(*site),
        Stmt::Emit { site, .. }
        | Stmt::Listen { site, .. }
        | Stmt::Unbind { site, .. }
        | Stmt::CancelWaits { site, .. } => Some(*site),
        // It names a method of an object, to be run by whoever holds it.
        Stmt::Assign {
            value: Rvalue::Callable(..),
            site,
            ..
        } => Some(*site),
        _ => None,
    });
    let waits = || {
        let mut ends = function.blocks.iter().map(|block| &block.term);
        ends.find_map(|term| match term {
            Term::Wait { site, .. } => Some(*site),
            _ => None,
        })
    };
    let site = sites.next().or_else(waits);
    site.map(|site| (Unsupported::NotUndone, site))
}

/// Calls of value types that call or signal whatever they name.
const INDIRECT: [&str; 2] = ["Callable", "Signal"];

/// What only looks, of the engine's singletons.
const ASKED: [(&str, &str); 3] = [
    ("ProjectSettings", "get_setting"),
    ("ProjectSettings", "has_setting"),
    ("Engine", "get_version_info"),
];

/// What only looks, of a scene.
const SCENE_READS: [&str; 10] = [
    "get_name",
    "get_child_count",
    "get_child",
    "get_children",
    "is_ancestor_of",
    "has_node",
    "get_node_or_null",
    "get_index",
    "get_class",
    "is_class",
];

/// What only looks, of files and folders, without opening one.
const FILE_READS: [&str; 5] = [
    "file_exists",
    "get_file_as_string",
    "get_file_as_bytes",
    "get_modified_time",
    "get_size",
];

const FOLDER_READS: [&str; 7] = [
    "file_exists",
    "dir_exists",
    "dir_exists_absolute",
    "get_files",
    "get_directories",
    "get_files_at",
    "get_directories_at",
];

/// The calls of a node that a tool plans instead of making them.
const PLANNED: [&str; 3] = ["add_child", "reparent", "queue_free"];

/// What the plan of a tool calls the use of a node that adds it, frees it, renames it or puts
/// it under another.
pub(crate) fn planned(owner: &NativeClass, what: &Native) -> Option<&'static str> {
    if owner.sort != NativeSort::Class || &*owner.name != "Node" {
        return None;
    }
    match &what.act {
        Act::Call { dynamic: false, .. } => PLANNED.into_iter().find(|held| *held == &*what.name),
        Act::Write { .. } if &*what.name == "name" => Some("set_name"),
        _ => None,
    }
}

/// Whether a use of the engine may change something at once. Only what is known
/// to leave all as it was is admitted, and what is planned.
fn changes(program: &Program, what: &Native) -> bool {
    let Some(owner) = program.native(what.owner) else {
        return true;
    };
    if matches!(owner.sort, NativeSort::Script { .. }) || matches!(what.act, Act::Invoke { .. }) {
        return true;
    }
    let typed = matches!(what.act, Act::Call { dynamic: false, .. });
    let called = matches!(what.act, Act::Call { .. });
    let named = |held: &[&str]| typed && held.contains(&&*what.name);
    match (&owner.sort, &*owner.name) {
        (&NativeSort::Builtin, name) => called && (!typed || INDIRECT.contains(&name)),
        (&NativeSort::Utility, _) => !(typed && what.reads),
        (&NativeSort::Singleton, name) => !(typed && ASKED.contains(&(name, &*what.name))),
        (_, "FileAccess") => {
            !(named(&FILE_READS)
                && matches!(
                    what.act,
                    Act::Call {
                        receiver: Receiver::Static,
                        ..
                    }
                ))
        }
        (_, "DirAccess") => !named(&FOLDER_READS),
        (_, name) => match &what.act {
            // Without a getter of its own, it is asked for by name.
            Act::Read { getter, .. } => getter.is_empty(),
            _ if planned(owner, what).is_some() => false,
            Act::Write { .. } => !is_kept(owner),
            _ => !(matches!(name, "Node" | "Object") && named(&SCENE_READS)),
        },
    }
}

/// Whether an object of `class` does nothing when it is made: data, or a node that is in no scene.
fn is_inert(program: &Program, class: Option<Qual>) -> bool {
    let held = class.and_then(|class| program.native(class));
    held.is_some_and(|held| {
        let inert = ["Mesh", "Shape2D", "Shape3D", "Node"];
        let is = |name: &&str| held.lineage.iter().any(|of| of == name);
        matches!(held.sort, NativeSort::Class) && (&*held.name == "Node" || inert.iter().any(is))
    })
}

/// Whether what the support code does leaves everything as it was. Loading changes
/// nothing, though a resource may run what it carries as it is loaded.
const fn leaves(what: Aid) -> bool {
    matches!(
        what,
        Aid::Selected
            | Aid::Rename
            | Aid::Report(_)
            | Aid::Begin
            | Aid::End
            | Aid::Warn
            | Aid::Complain
            | Aid::Row
            | Aid::Rows
            | Aid::Restore
            | Aid::Load
    )
}
