//! What a graph of an ability may do. It runs inside the world of the gameplay
//! core, which calls it, so it reaches nothing of the engine that could call
//! back, and what it holds across a wait can be written down with a save.

use crate::aid::Aid;
use crate::input::Input;
use crate::ir::{Awaited, Class, Function, Program, Qual, Stmt, Term, Ty, Variant};
use crate::origin::{Origin, SiteId};
use crate::refusal::{Gathered, Reason, Refusal};
use visual::graph::AbilityEvent;

const EXTRAS: &str = "An ability graph has variables, functions and its events: no signals, \
    timelines, widget, state machine, engine events or remote calls.";
const HELD: &str = "A variable of an ability, and what it keeps across a wait, is a number, \
    a Boolean, a text, a list of those or a case of an enumeration: a saved game holds it.";
const REACH: &str = "An ability runs inside the gameplay world and reaches no object: send a \
    gameplay event and let the graph of that actor answer it.";
const WAITS: &str = "An ability waits in Activated, Input Pressed or Input Released, with \
    Await Timer or one of the waits of the ability nodes.";
const OUTSIDE: &str = "Only the ability graph calls its own functions and holds itself: \
    activate it from the table of abilities.";
const SAME_NAME: &str = "Two ability graphs of a project cannot have the same name.";
const STATIC: &str = "The ability nodes need the run of an ability, which a static function \
    does not have.";

/// Refuse what an ability graph cannot do, and every use of one from outside.
pub(crate) fn check(
    input: &Input<'_>,
    program: &Program,
    found: &mut Gathered,
) -> Result<(), Refusal> {
    named(input, program, found);
    if program.abilities.is_empty() {
        return Ok(());
    }
    let mut refuse = |why: &'static str, site: SiteId| {
        let origin = program.sites.get(site);
        found.add(Refusal::new(Reason::Ability(why)).found_at(origin));
    };
    let mut names = Vec::new();
    for class in &program.classes {
        if program.is_ability(class.id) {
            declared(class, &mut refuse);
            if names.contains(&&class.name) {
                refuse(SAME_NAME, class.site);
            }
            names.push(&class.name);
        } else if class.members.iter().any(|held| reaches(program, &held.ty)) {
            refuse(OUTSIDE, class.site);
        }
    }
    let mut reached: Vec<&Function> = Vec::new();
    for function in &program.functions {
        match function.owner.filter(|owner| program.is_ability(*owner)) {
            Some(owner) => {
                inside(program, function, Some(owner), &mut refuse);
                call_on(program, function, &mut reached);
            }
            None => outside(program, function, &mut refuse),
        }
    }
    // What a graph calls outside its class runs inside the world as well.
    let mut at = 0;
    while let Some(function) = reached.get(at).copied() {
        inside(program, function, None, &mut refuse);
        call_on(program, function, &mut reached);
        at += 1;
    }
    Ok(())
}

/// Add the functions of no class that `function` calls, each once.
pub(crate) fn call_on<'p>(
    program: &'p Program,
    function: &Function,
    reached: &mut Vec<&'p Function>,
) {
    for stmt in function.blocks.iter().flat_map(|block| &block.stmts) {
        let Stmt::Call { callee, .. } = stmt else {
            continue;
        };
        let Some(held) = program.called(*callee).filter(|held| held.owner.is_none()) else {
            continue;
        };
        if !reached.iter().any(|seen| std::ptr::eq(*seen, held)) {
            reached.push(held);
        }
    }
}

/// Every Graph of a table of abilities names one ability graph of the project.
fn named(input: &Input<'_>, program: &Program, found: &mut Gathered) {
    for document in input.documents() {
        // A table that cannot be read is refused where the content is written.
        let Ok(graphs) = crate::abilities::graphs(document.symbols()) else {
            continue;
        };
        for graph in graphs {
            let classes = program
                .classes
                .iter()
                .filter(|class| program.is_ability(class.id) && class.name == graph);
            if classes.count() != 1 {
                let origin = Origin::glue(document.id(), "game content");
                found.add(Refusal::at(
                    Reason::Ability(crate::relations::lacks("Ability", "Graph")),
                    origin,
                ));
            }
        }
    }
}

fn declared(class: &Class, refuse: &mut impl FnMut(&'static str, SiteId)) {
    let extras = !class.signals.is_empty()
        || !class.timelines.is_empty()
        || class.widget.is_some()
        || class.machine.is_some();
    if extras {
        refuse(EXTRAS, class.site);
    }
    if class.members.iter().any(|held| !kept(&held.ty)) {
        refuse(HELD, class.site);
    }
}

/// Whether a saved game can hold a value of the type.
fn kept(ty: &Ty) -> bool {
    let plain = |ty: &Ty| matches!(ty, Ty::Int | Ty::Float | Ty::Bool | Ty::Text);
    match ty {
        Ty::Enum(_) => true,
        Ty::List(of) => plain(of),
        other => plain(other),
    }
}

/// Whether the type holds an ability.
fn reaches(program: &Program, ty: &Ty) -> bool {
    match ty {
        Ty::Object(class, _) | Ty::Weak(class) | Ty::Stored(class) => program.is_ability(*class),
        Ty::List(of) | Ty::Set(of) | Ty::Maybe(of) => reaches(program, of),
        Ty::Map(by, of) => reaches(program, by) || reaches(program, of),
        _ => false,
    }
}

/// Whether a function of the class `owner`, or of none, may run the statement
/// inside the world.
pub(crate) fn admitted(program: &Program, stmt: &Stmt, owner: Option<Qual>) -> bool {
    match stmt {
        Stmt::Assign { .. } | Stmt::Collect { .. } | Stmt::Print { .. } => true,
        Stmt::SetMember { class, .. } => Some(*class) == owner,
        Stmt::Call { callee, .. } => program
            .called(*callee)
            .is_some_and(|held| held.owner.is_none_or(|of| Some(of) == owner)),
        Stmt::Serve { what, .. } => matches!(what, Aid::Ability(_) | Aid::Row | Aid::Rows),
        Stmt::Native { receiver, .. } => receiver.is_none(),
        Stmt::Emit { .. }
        | Stmt::Listen { .. }
        | Stmt::Unbind { .. }
        | Stmt::CancelWaits { .. } => false,
    }
}

fn inside(
    program: &Program,
    function: &Function,
    owner: Option<Qual>,
    refuse: &mut impl FnMut(&'static str, SiteId),
) {
    if function.hook.is_some()
        || function.remote.is_some()
        || matches!(
            function.variant,
            Variant::Handler { .. } | Variant::Moment { .. }
        )
    {
        refuse(EXTRAS, function.site);
    }
    let silent = matches!(
        function.variant,
        Variant::Event {
            event: AbilityEvent::Ended | AbilityEvent::Granted | AbilityEvent::Removed,
            ..
        }
    );
    for block in &function.blocks {
        for stmt in &block.stmts {
            if !admitted(program, stmt, owner) {
                refuse(REACH, stmt.site());
            }
        }
        if let Term::Wait {
            awaited,
            captured,
            site,
            ..
        } = &block.term
        {
            let time = matches!(awaited, Awaited::Time(_) | Awaited::Ability { .. });
            if silent || !time {
                refuse(WAITS, *site);
            }
            let held = captured.iter().filter_map(|id| function.local(*id));
            if held.into_iter().any(|local| !kept(&local.ty)) {
                refuse(HELD, *site);
            }
        }
    }
}

fn outside(program: &Program, function: &Function, refuse: &mut impl FnMut(&'static str, SiteId)) {
    if function
        .locals
        .iter()
        .any(|held| reaches(program, &held.ty))
    {
        refuse(OUTSIDE, function.site);
    }
    for stmt in function.blocks.iter().flat_map(|block| &block.stmts) {
        match stmt {
            Stmt::Call { callee, site, .. } => {
                let held = program.called(*callee);
                if held.is_some_and(|held| held.owner.is_some_and(|of| program.is_ability(of))) {
                    refuse(OUTSIDE, *site);
                }
            }
            Stmt::Serve {
                what: Aid::Ability(_),
                site,
                ..
            } => refuse(STATIC, *site),
            Stmt::Serve {
                class: Some(class),
                site,
                ..
            } if program.is_ability(*class) => refuse(OUTSIDE, *site),
            _ => {}
        }
    }
}
