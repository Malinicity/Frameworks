//! A switch covers its enumeration and every wait meets the part that
//! continues it. Each mutation of a valid program is refused on its own.

use super::{SITE, block, local, qual};
use crate::ir::{
    Atom, Awaited, Block, BlockId, Case, Class, Enumeration, Function, LocalId, Program, Qual,
    Signal, SignalId, Term, Ty, Variant, Woken,
};
use crate::refusal::Reason;
use crate::verify::program;
use visual::graph::SymbolId;
use visual::semantic::Holding;

fn named(id: u32) -> Qual {
    Qual {
        document: 1,
        id: SymbolId::new(id),
    }
}

fn signal(id: u32) -> SignalId {
    SignalId {
        owner: named(CLASS),
        id: named(id),
    }
}

const CLASS: u32 = 2;
const DONE: u32 = 3;
const PING: u32 = 4;
const COLOR: u32 = 5;

fn declared(functions: Vec<Function>) -> Program {
    let signal = |id, params| Signal {
        id: named(id),
        name: String::from("signal"),
        params,
    };
    let case = |id| Case {
        id: SymbolId::new(id),
        name: String::from("case"),
        discriminant: 0,
    };
    Program {
        classes: vec![Class {
            is_abstract: false,
            is_interface: false,
            implements: Vec::new(),
            among: Vec::new(),
            id: named(CLASS),
            name: String::from("Holder"),
            base: None,
            engine: Vec::from([String::from("Node")]),
            required: Vec::new(),
            holding: Holding::Identity,
            members: Vec::new(),
            timelines: Vec::new(),
            widget: None,
            machine: None,
            signals: vec![
                signal(DONE, vec![(String::from("amount"), Ty::Int)]),
                signal(PING, Vec::new()),
            ],
            site: SITE,
        }],
        enumerations: vec![Enumeration {
            id: named(COLOR),
            name: String::from("Color"),
            cases: vec![case(10), case(11)],
            site: SITE,
        }],
        functions,
        ..Program::default()
    }
}

fn refusal(functions: Vec<Function>) -> &'static str {
    match program(&declared(functions)) {
        Err(refusal) => match refusal.reason {
            Reason::Internal(what) => what,
            _ => "the refusal was not an internal one",
        },
        Ok(()) => "accepted",
    }
}

fn over() -> Term {
    Term::Return(Vec::new())
}

/// Locals of every part: the instance, two integers and a float.
fn part(variant: Variant, params: &[u32], blocks: Vec<Block>) -> Function {
    Function {
        from: None,
        replaced: false,
        remote: None,
        variant,
        id: qual(),
        owner: Some(named(CLASS)),
        hook: None,
        name: String::from("part"),
        params: params.iter().map(|id| LocalId(*id)).collect(),
        results: Vec::new(),
        shown: Vec::new(),
        locals: vec![
            local(Ty::Object(named(CLASS), Holding::Identity)),
            local(Ty::Int),
            local(Ty::Int),
            local(Ty::Float),
            local(Ty::Bool),
            local(Ty::Bool),
            local(Ty::Int),
        ],
        blocks,
        entry: BlockId(0),
        site: SITE,
    }
}

fn wait(awaited: Awaited, number: u32, captured: &[u32]) -> Term {
    Term::Wait {
        then: None,
        awaited,
        part: number,
        captured: captured.iter().map(|id| LocalId(*id)).collect(),
        carries: Vec::new(),
        site: SITE,
    }
}

/// A wait of the instance for its own signal, which gives `carries`.
fn heard(of: u32, number: u32, captured: &[u32], carries: &[u32]) -> Term {
    let awaited = Awaited::Signal {
        signal: signal(of),
        source: Atom::Local(LocalId(0)),
        limit: Atom::Float(0.0),
    };
    let mut term = wait(awaited, number, captured);
    if let Term::Wait { carries: held, .. } = &mut term {
        *held = carries.iter().map(|id| LocalId(*id)).collect();
    }
    term
}

fn timer(number: u32, captured: &[u32]) -> Term {
    wait(Awaited::Time(Atom::Float(0.5)), number, captured)
}

/// The handler of `DONE`: it takes the instance and the amount.
fn handler(term: Term) -> Function {
    let variant = Variant::Handler {
        index: 0,
        signal: signal(DONE),
    };
    part(variant, &[0, 1], vec![block(Vec::new(), term)])
}

fn resume(number: u32, woken: Option<u32>, params: &[u32], term: Term) -> Function {
    let variant = Variant::Resume {
        handler: 0,
        part: number,
        by: woken.map_or(Woken::Time, |id| Woken::Signal(signal(id))),
    };
    part(variant, params, vec![block(Vec::new(), term)])
}

fn simple() -> Vec<Function> {
    vec![handler(timer(1, &[1])), resume(1, None, &[0, 1], over())]
}

#[test]
fn waits_that_meet_their_parts_are_accepted() {
    assert_eq!(refusal(simple()), "accepted");
    // Nothing captured.
    let empty = vec![handler(timer(1, &[])), resume(1, None, &[0], over())];
    assert_eq!(refusal(empty), "accepted");
    // Time, then a signal with arguments, then time again, carrying two
    // locals of one type, and a part that waits for itself again.
    let chain = vec![
        handler(timer(1, &[1])),
        resume(1, None, &[0, 1], heard(DONE, 2, &[1], &[4, 5, 6])),
        resume(2, Some(DONE), &[0, 1, 4, 5, 6], timer(3, &[1])),
        resume(3, None, &[0, 1], timer(3, &[1])),
    ];
    assert_eq!(refusal(chain), "accepted");
}

/// What `simple` holds, the handler and the part it waits for, to be spoiled,
/// with the parts a mutation adds.
type Mutation = fn(&mut Function, &mut Function, &mut Vec<Function>);

#[test]
fn a_wait_and_its_part_that_disagree_are_refused() {
    let change = |make: Mutation, expected: &str| {
        let mut held = handler(timer(1, &[1]));
        let mut part = resume(1, None, &[0, 1], over());
        let mut more = Vec::new();
        make(&mut held, &mut part, &mut more);
        let mut functions = vec![held, part];
        functions.append(&mut more);
        assert_eq!(refusal(functions), expected);
    };
    change(
        |held, _, _| *held = handler(timer(0, &[1])),
        "a wait without its resume",
    );
    change(
        |held, _, _| *held = handler(timer(2, &[1])),
        "a wait without its resume",
    );
    change(|held, _, _| held.owner = None, "a handler without an owner");
    change(
        |held, _, _| held.variant = Variant::Plain,
        "a wait outside a handler",
    );
    change(
        |held, _, _| {
            held.params.pop();
            held.blocks = vec![block(Vec::new(), timer(1, &[]))];
        },
        "a handler that does not take what its signal carries",
    );
    change(
        |held, _, _| {
            held.variant = Variant::Handler {
                index: 0,
                signal: signal(99),
            };
        },
        "a signal the class lacks",
    );
    change(
        |_, part, more| more.push(part.clone()),
        "a part defined twice",
    );
    change(
        |_, _, more| more.push(resume(2, None, &[0], over())),
        "a resume nothing waits for",
    );
    change(
        |_, part, _| {
            part.results = vec![Ty::Int];
            part.blocks = vec![block(Vec::new(), Term::Return(vec![Atom::Int(0)]))];
        },
        "a resume that is not a part",
    );
    change(
        |_, part, _| {
            part.variant = Variant::Resume {
                handler: 0,
                part: 1,
                by: Woken::Signal(signal(DONE)),
            };
        },
        "a timed wait resumed by a signal",
    );
    change(
        |held, _, _| *held = handler(heard(99, 1, &[1], &[4, 5])),
        "an undeclared signal",
    );
    change(
        |held, _, _| *held = handler(heard(PING, 1, &[1], &[4, 5])),
        "a wait resumed by another signal",
    );
    change(
        |held, part, _| {
            *held = handler(heard(DONE, 1, &[1], &[4, 5]));
            *part = resume(1, Some(DONE), &[0, 1, 4, 5], over());
        },
        "a resume that does not take what its signal carries",
    );
    change(
        |held, _, _| *held = handler(wait(Awaited::Time(Atom::Int(1)), 1, &[1])),
        "an operand of the wrong type",
    );
    change(
        |_, part, _| part.params.clear(),
        "a resume without an instance",
    );
    for wrong in [&[0][..], &[0, 2], &[1, 0], &[0, 1, 2]] {
        let functions = vec![handler(timer(1, &[1])), resume(1, None, wrong, over())];
        assert_eq!(
            refusal(functions),
            "a resume that does not take what was captured",
            "{wrong:?}"
        );
    }
    for wrong in [&[1, 1][..], &[0]] {
        let mut params = vec![0];
        params.extend_from_slice(wrong);
        let functions = vec![handler(timer(1, wrong)), resume(1, None, &params, over())];
        assert_eq!(
            refusal(functions),
            "a resume that does not take what was captured",
            "{wrong:?}"
        );
    }
    change(
        |_, part, _| {
            if let Some(held) = part.locals.get_mut(1) {
                *held = local(Ty::Float);
            }
        },
        "an invalid captured local",
    );
    change(
        |held, part, _| {
            held.blocks = vec![block(Vec::new(), timer(1, &[2]))];
            *part = resume(1, None, &[0, 2], over());
        },
        "a local that is read before it is written",
    );
}

#[test]
fn a_switch_has_one_arm_per_case_in_declaration_order() {
    let arm = |of, case, target| (named(of), SymbolId::new(case), BlockId(target));
    let switch = |ty: Ty, arms| {
        let value = Atom::Local(LocalId(0));
        let mut held = part(
            Variant::Plain,
            &[0],
            vec![
                block(Vec::new(), Term::Switch { value, arms }),
                block(Vec::new(), over()),
            ],
        );
        held.owner = None;
        held.locals = vec![local(ty)];
        refusal(vec![held])
    };
    let color = || Ty::Enum(named(COLOR));
    let both = vec![arm(COLOR, 10, 1), arm(COLOR, 11, 1)];
    assert_eq!(switch(color(), both.clone()), "accepted");
    let cases = [
        (
            Ty::Int,
            both.clone(),
            "a switch on something that is not an enumeration",
        ),
        (Ty::Enum(named(99)), both.clone(), "an unknown enumeration"),
        (color(), vec![arm(COLOR, 10, 1)], "an incomplete switch"),
        (
            color(),
            vec![arm(COLOR, 11, 1), arm(COLOR, 10, 1)],
            "a switch arm that is not its case",
        ),
        (
            color(),
            vec![arm(COLOR, 10, 1), arm(COLOR, 10, 1)],
            "a switch arm that is not its case",
        ),
        (
            color(),
            vec![arm(99, 10, 1), arm(COLOR, 11, 1)],
            "a switch arm that is not its case",
        ),
        (
            color(),
            vec![arm(COLOR, 10, 1), arm(COLOR, 11, 9)],
            "a jump to a block that does not exist",
        ),
    ];
    for (ty, arms, expected) in cases {
        assert_eq!(switch(ty, arms), expected);
    }
}
