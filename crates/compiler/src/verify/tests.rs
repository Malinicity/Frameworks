//! The verifier refuses a program that lowering could never produce, with
//! a precise reason, and does not panic on it.

use super::program;
use crate::ir::{
    Arithmetic, Atom, Block, BlockId, Function, Local, LocalId, Program, Qual, Role, Rvalue, Stmt,
    Term, Ty, Variant,
};
use crate::origin::SiteId;
use crate::refusal::Reason;
use visual::graph::SymbolId;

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
        variant: Variant::Plain,
        id: qual(),
        owner: None,
        name: String::from("sample"),
        params: Vec::new(),
        results: vec![Ty::Int],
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
        callee: crate::ir::Callee::Function(Qual {
            document: 9,
            id: SymbolId::new(9),
        }),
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
