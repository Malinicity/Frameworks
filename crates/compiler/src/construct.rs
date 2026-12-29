//! What a class makes for itself before it is ready: the function that does
//! it, and what nothing it reaches may do.
//!
//! It also runs for a preview its author asks for, so it works on the node
//! itself, on what it creates and on copies, and on nothing that others see.

use crate::aid::Aid;
use crate::ir::{Atom, Const, Function, LocalId, Program, Qual, Rvalue, Stmt, Term};
use crate::native::{Act, Native, NativeClass};
use crate::origin::SiteId;
use crate::refusal::{Gathered, Reason, Refusal, Unsupported};
use std::collections::{BTreeMap, BTreeSet};
use visual::semantic::{CONSTRUCTION, NativeSort, Receiver};

const NODE: &str = "Node";
const RESOURCE: &str = "Resource";
const DUPLICATE: &str = "duplicate";

/// What a node or any object does within what it owns. Everything else these
/// two classes have reaches the rest of the game, or a name only known then.
const WITHIN: [&str; 24] = [
    "add_child",
    "remove_child",
    "move_child",
    "get_child",
    "get_child_count",
    "get_children",
    "get_index",
    "get_name",
    "set_name",
    "is_ancestor_of",
    "queue_free",
    "free",
    "duplicate",
    "add_to_group",
    "remove_from_group",
    "is_in_group",
    "has_node",
    "set_process",
    "set_physics_process",
    "get_class",
    "is_class",
    "get_meta",
    "set_meta",
    "has_meta",
];

/// Classes of nodes and resources whose functions read files or other
/// scenes, use the network or measure time.
const OUTSIDE: [&str; 8] = [
    "PackedScene",
    "HTTPRequest",
    "MultiplayerSpawner",
    "MultiplayerSynchronizer",
    "SceneTreeTimer",
    "Timer",
    "Script",
    "Viewport",
];

/// Utility functions that reach an object, make one from data or seed the
/// generator of random numbers the whole game shares.
const REACHING: [&str; 6] = [
    "instance_from_id",
    "str_to_var",
    "bytes_to_var_with_objects",
    "rid_from_int64",
    "seed",
    "randomize",
];

/// Value types whose functions call or signal whatever they name.
const INDIRECT: [&str; 2] = ["Callable", "Signal"];

/// Nodes that sound or move by themselves once they are told to.
const PLAYING: [&str; 7] = [
    "AudioStreamPlayer",
    "AudioStreamPlayer2D",
    "AudioStreamPlayer3D",
    "AnimationMixer",
    "AnimatedSprite2D",
    "AnimatedSprite3D",
    "VideoStreamPlayer",
];

/// Objects that are neither, and only work on what they are given.
const PLAIN: [&str; 4] = [
    "RandomNumberGenerator",
    "SurfaceTool",
    "MeshDataTool",
    "RegEx",
];

const fn refused(site: SiteId) -> (Unsupported, SiteId) {
    (Unsupported::Construction, site)
}

type Found = Result<(), (Unsupported, SiteId)>;

/// The function that builds an instance of `class`, when it has one.
pub fn of(program: &Program, class: Qual) -> Option<&Function> {
    let held = program.class(class)?;
    let mut own = program.functions.iter();
    own.find(|function| {
        function.owner == Some(class)
            && !function.replaced
            && is_named(&function.name)
            && held.engine.iter().any(|name| name == NODE)
    })
}

pub fn is_named(name: &str) -> bool {
    name == CONSTRUCTION
}

fn is_a(class: &NativeClass, name: &str) -> bool {
    class.name == name || class.lineage.iter().any(|held| held == name)
}

/// Whether a path written in the graph stays below the node.
fn stays(path: Option<&Const>) -> bool {
    let Some(Const::Builtin(_, visual::graph::Parts::Text(path))) = path else {
        return false;
    };
    !path.starts_with(['/', '%']) && !path.split('/').any(|part| part == "..")
}

fn native(program: &Program, used: &Native, path: Option<&Const>, own: bool) -> bool {
    let Some(owner) = program.native(used.owner) else {
        return false;
    };
    let by_name = matches!(
        used.act,
        Act::Invoke { .. } | Act::Call { dynamic: true, .. }
    );
    match owner.sort {
        NativeSort::Utility => return !by_name && !REACHING.contains(&&*used.name),
        NativeSort::Builtin => return !by_name && !INDIRECT.contains(&&*owner.name),
        NativeSort::Singleton | NativeSort::Script { .. } => return false,
        NativeSort::Class => {}
    }
    if by_name || OUTSIDE.iter().any(|name| is_a(owner, name)) {
        return false;
    }
    // They are set up, not started.
    let starts = used.name.starts_with("play") || matches!(&*used.name, "seek" | "advance");
    if starts && PLAYING.iter().any(|name| is_a(owner, name)) {
        return false;
    }
    if matches!(&*owner.name, NODE | "Object" | "RefCounted") {
        let creates = matches!(
            used.act,
            Act::Call {
                receiver: Receiver::Static,
                ..
            }
        );
        let shown = matches!(used.act, Act::Read { .. } | Act::Write { .. });
        let finds = matches!(&*used.name, "get_node" | "get_node_or_null");
        return creates
            || WITHIN.contains(&&*used.name)
            || (shown && !matches!(&*used.name, "owner" | "multiplayer"))
            || (finds && stays(path));
    }
    // Others may use a resource that was not made here.
    let free = used.reads || matches!(used.act, Act::Read { .. }) || used.name == DUPLICATE;
    is_a(owner, NODE) || (is_a(owner, RESOURCE) && (free || own)) || PLAIN.contains(&&*owner.name)
}

fn statement(program: &Program, sources: &Sources<'_>, stmt: &Stmt) -> Found {
    let held = |admitted: bool, site: &SiteId| {
        if admitted {
            Ok(())
        } else {
            Err(refused(*site))
        }
    };
    match stmt {
        Stmt::Assign { value, site, .. } => held(!matches!(value, Rvalue::Callable(..)), site),
        Stmt::Collect { .. } | Stmt::Print { .. } => Ok(()),
        Stmt::SetMember {
            class,
            receiver,
            site,
            ..
        } => {
            let written = program.class(*class);
            let shared =
                written.is_some_and(|held| held.engine.iter().any(|name| name == RESOURCE));
            held(!shared || sources.is_own(Some(*receiver)), site)
        }
        Stmt::Call { callee, site, .. } => held(program.called(*callee).is_some(), site),
        Stmt::Native {
            what,
            receiver,
            args,
            site,
            ..
        } => {
            let path = sources.constant(args.first().copied().flatten());
            let own = sources.is_own(*receiver);
            held(native(program, what, path, own), site)
        }
        Stmt::Serve {
            what,
            class,
            args,
            site,
            ..
        } => {
            let admitted = match what {
                Aid::Find => stays(sources.constant(args.get(1).copied())),
                Aid::Row | Aid::Rows | Aid::Warn | Aid::Complain | Aid::Rebuild | Aid::Built => {
                    true
                }
                // What another extension does when it makes one is unknown.
                Aid::Make => class.is_none_or(|of| program.extension_class(of).is_none()),
                _ => false,
            };
            held(admitted, site)
        }
        Stmt::Emit { site, .. }
        | Stmt::Listen { site, .. }
        | Stmt::Unbind { site, .. }
        | Stmt::CancelWaits { site, .. } => Err(refused(*site)),
    }
}

/// Where the only value of a local comes from.
#[derive(Clone, Copy)]
enum From<'f> {
    Const(&'f Const),
    /// The same as another.
    Local(Atom),
    /// Made or copied by the function.
    Own,
    Elsewhere,
}

/// Where what the locals of a function hold comes from.
struct Sources<'f>(BTreeMap<LocalId, From<'f>>);

impl<'f> Sources<'f> {
    fn new(function: &'f Function) -> Self {
        let mut held = BTreeMap::new();
        let mut keep = |dst: LocalId, from| {
            let twice = held.contains_key(&dst);
            held.insert(dst, if twice { From::Elsewhere } else { from });
        };
        for stmt in function.blocks.iter().flat_map(|block| &block.stmts) {
            match stmt {
                Stmt::Assign { dst, value, .. } => keep(
                    *dst,
                    match value {
                        Rvalue::Const(value) => From::Const(value),
                        Rvalue::Use(atom) | Rvalue::Recast(atom, _) => From::Local(*atom),
                        _ => From::Elsewhere,
                    },
                ),
                Stmt::Serve { what, dsts, .. } => {
                    let own = *what == Aid::Make;
                    for dst in dsts.iter().flatten() {
                        keep(*dst, if own { From::Own } else { From::Elsewhere });
                    }
                }
                Stmt::Native { what, dst, .. } => {
                    for dst in dst.iter() {
                        let own = what.name == DUPLICATE;
                        keep(*dst, if own { From::Own } else { From::Elsewhere });
                    }
                }
                _ => {}
            }
        }
        Self(held)
    }

    fn of(&self, mut atom: Atom) -> From<'f> {
        // No chain is longer than there are locals.
        for _ in 0..=self.0.len() {
            let Atom::Local(id) = atom else {
                break;
            };
            match self.0.get(&id) {
                Some(From::Local(next)) => atom = *next,
                Some(from) => return *from,
                None => break,
            }
        }
        From::Elsewhere
    }

    fn constant(&self, atom: Option<Atom>) -> Option<&'f Const> {
        match self.of(atom?) {
            From::Const(value) => Some(value),
            _ => None,
        }
    }

    fn is_own(&self, atom: Option<Atom>) -> bool {
        atom.is_some_and(|atom| matches!(self.of(atom), From::Own))
    }
}

fn function<'p>(program: &'p Program, held: &'p Function, next: &mut Vec<&'p Function>) -> Found {
    let sources = Sources::new(held);
    for block in &held.blocks {
        for stmt in &block.stmts {
            statement(program, &sources, stmt)?;
            if let Stmt::Call { callee, .. } = stmt {
                next.extend(program.called(*callee));
            }
        }
        if let Term::Wait { site, .. } = &block.term {
            return Err(refused(*site));
        }
    }
    Ok(())
}

/// Refuse a program in which something a class makes itself with reaches
/// further than the instance.
pub(crate) fn check(program: &Program, found: &mut Gathered) {
    let mut seen = BTreeSet::new();
    let built = program.classes.iter();
    let mut next: Vec<&Function> = built.filter_map(|class| of(program, class.id)).collect();
    while let Some(held) = next.pop() {
        let kind = match held.variant {
            crate::ir::Variant::Any(reach) => Some(reach),
            _ => None,
        };
        if !seen.insert((held.id, held.owner, kind)) {
            continue;
        }
        if let Err((why, site)) = function(program, held, &mut next) {
            let reason = Reason::Unsupported(why);
            found.add(match program.sites.get(site).cloned() {
                Some(origin) => Refusal::at(reason, origin),
                None => Refusal::new(reason),
            });
        }
    }
}
