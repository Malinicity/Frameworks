//! The verifier refuses a program that lowering could never produce, with
//! a precise reason, and does not panic on it.

use super::program;
use crate::ir::{
    Arithmetic, Atom, Block, BlockId, Function, Local, LocalId, Program, Qual, Role, Rvalue, Stmt,
    Term, Ty, Variant,
};
use crate::native::{Act, Native, NativeClass};
use crate::origin::SiteId;
use crate::refusal::Reason;
use visual::graph::SymbolId;
use visual::semantic::{Holding, NativeSort, Receiver};

mod waits;

const SITE: SiteId = SiteId(0);

fn qual() -> Qual {
    Qual {
        document: 1,
        id: SymbolId::new(1),
    }
}

fn local(ty: Ty) -> Local {
    Local {
        ty,
        role: Role::Temp,
    }
}

fn block(stmts: Vec<Stmt>, term: Term) -> Block {
    Block {
        stmts,
        term,
        site: SITE,
    }
}

/// A function of two integer locals whose only block is `block`.
fn function(blocks: Vec<Block>) -> Function {
    Function {
        from: None,
        replaced: false,
        scripted: false,
        remote: None,
        variant: Variant::Plain,
        id: qual(),
        owner: None,
        hook: None,
        name: String::from("sample"),
        params: Vec::new(),
        results: vec![Ty::Int],
        shown: Vec::new(),
        locals: vec![local(Ty::Int), local(Ty::Int), local(Ty::Bool)],
        blocks,
        entry: BlockId(0),
        site: SITE,
    }
}

/// The reason the verifier gives, or what went wrong if it gave none; an
/// assertion on it then shows the difference.
fn refused(function: Function) -> &'static str {
    let program_of = Program {
        functions: vec![function],
        ..Program::default()
    };
    match program(&program_of) {
        Err(refusal) => match refusal.reason {
            Reason::Internal(what) => what,
            _ => "the refusal was not an internal one",
        },
        Ok(()) => "an invalid program was accepted",
    }
}

fn add(left: Atom, right: Atom, into: u32) -> Stmt {
    Stmt::Assign {
        dst: LocalId(into),
        value: Rvalue::Int(Arithmetic::Add, left, right),
        site: SITE,
    }
}

#[test]
fn a_valid_function_is_accepted() {
    let body = block(
        vec![add(Atom::Int(1), Atom::Int(2), 0)],
        Term::Return(vec![Atom::Local(LocalId(0))]),
    );
    let accepted = Program {
        functions: vec![function(vec![body])],
        ..Program::default()
    };
    assert!(program(&accepted).is_ok());
}

#[test]
fn a_jump_to_a_block_that_does_not_exist_is_refused() {
    let body = block(Vec::new(), Term::Goto(BlockId(7)));
    assert_eq!(
        refused(function(vec![body])),
        "a jump to a block that does not exist"
    );
}

#[test]
fn an_entry_that_does_not_exist_is_refused() {
    let mut broken = function(vec![block(Vec::new(), Term::Return(Vec::new()))]);
    broken.entry = BlockId(3);
    assert_eq!(refused(broken), "an entry block that does not exist");
}

#[test]
fn an_operand_of_the_wrong_type_is_refused() {
    let body = block(
        vec![add(Atom::Float(1.0), Atom::Int(2), 0)],
        Term::Return(vec![Atom::Int(0)]),
    );
    assert_eq!(
        refused(function(vec![body])),
        "an operand of the wrong type"
    );
}

#[test]
fn a_local_that_does_not_exist_is_refused() {
    let body = block(
        vec![add(Atom::Local(LocalId(40)), Atom::Int(2), 0)],
        Term::Return(vec![Atom::Int(0)]),
    );
    assert_eq!(refused(function(vec![body])), "a local that does not exist");
}

#[test]
fn a_local_written_with_a_value_of_another_type_is_refused() {
    let body = block(
        vec![add(Atom::Int(1), Atom::Int(2), 2)],
        Term::Return(vec![Atom::Int(0)]),
    );
    assert_eq!(
        refused(function(vec![body])),
        "a local written with a value of another type"
    );
}

#[test]
fn a_return_that_does_not_match_the_signature_is_refused() {
    let short = block(Vec::new(), Term::Return(Vec::new()));
    assert_eq!(
        refused(function(vec![short])),
        "a return with the wrong number of values"
    );
    let wrong = block(Vec::new(), Term::Return(vec![Atom::Bool(true)]));
    assert_eq!(
        refused(function(vec![wrong])),
        "an operand of the wrong type"
    );
}

#[test]
fn a_branch_on_something_that_is_not_a_boolean_is_refused() {
    let exit = block(Vec::new(), Term::Return(vec![Atom::Int(0)]));
    let fork = block(
        Vec::new(),
        Term::Branch {
            condition: Atom::Int(1),
            then: BlockId(1),
            otherwise: BlockId(1),
        },
    );
    assert_eq!(
        refused(function(vec![fork, exit])),
        "an operand of the wrong type"
    );
}

#[test]
fn a_call_to_a_function_that_is_gone_is_refused() {
    let call = Stmt::Call {
        dsts: Vec::new(),
        callee: crate::ir::Callee::Function(
            Qual {
                document: 9,
                id: SymbolId::new(9),
            },
            None,
        ),
        args: Vec::new(),
        site: SITE,
    };
    let body = block(vec![call], Term::Return(vec![Atom::Int(0)]));
    assert_eq!(
        refused(function(vec![body])),
        "a call to a function that is gone"
    );
}

#[test]
fn a_structure_that_is_not_declared_is_refused() {
    let make = Stmt::Assign {
        dst: LocalId(0),
        value: Rvalue::Make(qual(), Vec::new()),
        site: SITE,
    };
    let body = block(vec![make], Term::Return(vec![Atom::Int(0)]));
    assert_eq!(refused(function(vec![body])), "an unknown structure");
}

fn collecting(
    op: visual::graph::Operation,
    ty: Ty,
    args: Vec<Atom>,
    dsts: [Option<u32>; 2],
    locals: Vec<Ty>,
) -> Function {
    let mut held = function(vec![block(
        vec![Stmt::Collect {
            dsts: dsts.map(|slot| slot.map(LocalId)),
            op,
            ty,
            args,
            missing: None,
            site: SITE,
        }],
        Term::Return(vec![Atom::Int(0)]),
    )]);
    held.locals = locals.into_iter().map(local).collect();
    held
}

#[test]
fn a_collection_operation_is_checked_for_operands_and_results() {
    use visual::graph::Operation::{Append, Contains, Get, Length};
    let list = Ty::List(Box::new(Ty::Int));
    // Local 0 is the list, 1 an integer, 2 a boolean.
    let locals = || vec![list.clone(), Ty::Int, Ty::Bool];
    let on = |local: u32| Atom::Local(LocalId(local));
    let ok = collecting(Length, list.clone(), vec![on(0)], [Some(1), None], locals());
    let mut valid = Program::default();
    valid.functions.push({
        let mut held = ok;
        held.params = vec![LocalId(0)];
        held
    });
    assert!(program(&valid).is_ok());

    let params = |mut held: Function| {
        held.params = vec![LocalId(0), LocalId(1), LocalId(2)];
        held
    };
    let append_text = collecting(
        Append,
        list.clone(),
        vec![on(0), Atom::Bool(true)],
        [Some(0), None],
        locals(),
    );
    assert_eq!(refused(params(append_text)), "an operand of the wrong type");
    let append_none = collecting(Append, list.clone(), vec![on(0)], [Some(0), None], locals());
    assert_eq!(
        refused(params(append_none)),
        "a collection operation with the wrong number of operands"
    );
    let length_into_bool = collecting(Length, list.clone(), vec![on(0)], [Some(2), None], locals());
    assert_eq!(
        refused(params(length_into_bool)),
        "a local written with a value of another type"
    );
    let contains_two_results = collecting(
        Contains,
        list.clone(),
        vec![on(0), Atom::Int(1)],
        [Some(2), Some(1)],
        locals(),
    );
    assert_eq!(
        refused(params(contains_two_results)),
        "a collection result that the operation lacks"
    );
    let get_of_a_scalar = collecting(
        Get,
        Ty::Int,
        vec![on(1), Atom::Int(0)],
        [Some(1), Some(2)],
        locals(),
    );
    assert_eq!(
        refused(params(get_of_a_scalar)),
        "a collection operation on something that is no collection"
    );
}

#[test]
fn a_local_read_before_any_path_wrote_it_is_refused() {
    // Local 0 is returned without having been written on the way in.
    let body = block(Vec::new(), Term::Return(vec![Atom::Local(LocalId(0))]));
    assert_eq!(
        refused(function(vec![body])),
        "a local that is read before it is written"
    );
}

/// A program that calls `twice` of a class by its name, on nothing.
fn invoking(receiver: Receiver) -> Program {
    with_owner(receiver, NativeSort::Class)
}

fn with_owner(receiver: Receiver, sort: NativeSort) -> Program {
    let script = NativeClass {
        id: qual(),
        name: String::from("Enemy"),
        editor: false,
        sort,
        holding: Holding::Identity,
        lineage: vec![String::from("Node")],
        signals: Vec::new(),
    };
    let call = Stmt::Native {
        dst: None,
        what: Box::new(Native {
            owner: qual(),
            name: String::from("twice"),
            act: Act::Invoke { receiver },
            args: Vec::new(),
            result: None,
            reads: false,
        }),
        receiver: None,
        args: Vec::new(),
        site: SITE,
    };
    let body = block(vec![call], Term::Return(vec![Atom::Int(0)]));
    Program {
        functions: vec![function(vec![body])],
        natives: vec![script],
        ..Program::default()
    }
}

#[test]
fn a_call_by_name_without_an_instance_is_only_of_a_static_function() {
    assert!(program(&invoking(Receiver::Static)).is_ok());
    let refused = program(&invoking(Receiver::Instance));
    assert!(matches!(
        refused.map_err(|refusal| refusal.reason),
        Err(Reason::Internal("a native member without what it works on"))
    ));
}

#[test]
fn a_member_of_a_script_is_never_verified() {
    let script = NativeSort::Script {
        uid: "".into(),
        path: "res://enemy.gd".into(),
        engine: "Node".into(),
    };
    let refused = program(&with_owner(Receiver::Static, script));
    assert!(matches!(
        refused.map_err(|refusal| refusal.reason),
        Err(Reason::Internal("a member of a script"))
    ));
}
