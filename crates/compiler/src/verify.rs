//! Checks the typed program before anything is emitted from it.
//!
//! Lowering is the only producer of programs, so a failure here is a defect
//! of the compiler and not of the document. The checks exist so that such a
//! defect is refused with a precise reason instead of reaching rustc as
//! invalid Rust: every block and local that is named exists, every transfer
//! carries the values its target expects, and every operation is applied to
//! operands of the types it is defined for.

use crate::aid;
use crate::ir::{
    Arithmetic, Atom, Awaited, Function, LocalId, Program, Qual, Rvalue, Stmt, Term, Ty,
};
use crate::live::Live;
use crate::refusal::Refusal;
use operated::{number_of, operated};
use visual::semantic::Holding;

mod collect;
mod native;
mod operated;
mod resume;
mod serve;
#[cfg(test)]
mod tests;
mod turns;

pub(crate) fn program(program: &Program) -> Result<(), Refusal> {
    for function in &program.functions {
        check(program, function)?;
    }
    resume::program(program)
}

fn bad(what: &'static str) -> Refusal {
    Refusal::internal(what)
}

fn atom_ty(function: &Function, atom: Atom) -> Result<Ty, Refusal> {
    match atom {
        Atom::Int(_) => Ok(Ty::Int),
        Atom::Float(_) => Ok(Ty::Float),
        Atom::Bool(_) | Atom::Development => Ok(Ty::Bool),
        Atom::Local(id) => local_ty(function, id),
    }
}

fn local_ty(function: &Function, id: LocalId) -> Result<Ty, Refusal> {
    let local = function
        .local(id)
        .ok_or(bad("a local that does not exist"))?;
    Ok(local.ty.clone())
}

fn expect(function: &Function, atom: Atom, ty: &Ty) -> Result<(), Refusal> {
    if atom_ty(function, atom)? == *ty {
        Ok(())
    } else {
        Err(bad("an operand of the wrong type"))
    }
}

/// `atom` refers to an instance of `class`.
fn instance(
    program: &Program,
    function: &Function,
    atom: Atom,
    class: Qual,
) -> Result<(), Refusal> {
    match atom_ty(function, atom)? {
        Ty::Object(held, _) if held == class || program.inherits(held, class) => Ok(()),
        _ => Err(bad("an object of another class")),
    }
}

fn recast(program: &Program, from: &Ty, to: &Ty) -> Result<(), Refusal> {
    match (from, to) {
        (Ty::Object(sub, held), Ty::Object(of, wanted))
            if program.inherits(*sub, *of) && (held == wanted || *wanted == Holding::Identity) =>
        {
            Ok(())
        }
        // Back to the class it was asked about, which its use checks.
        (Ty::Object(of, _), Ty::Object(sub, _)) if program.inherits(*sub, *of) => Ok(()),
        (Ty::Stored(sub), Ty::Stored(of)) if program.inherits(*sub, *of) => Ok(()),
        // Unrelated classes meet in one that has an interface, which its use checks.
        (Ty::Object(of, _), Ty::Object(to, _))
            if [of, to]
                .iter()
                .any(|id| program.class(**id).is_some_and(|held| held.is_interface)) =>
        {
            Ok(())
        }
        _ => Err(bad("an object taken for one of an unrelated class")),
    }
}

fn check(program: &Program, function: &Function) -> Result<(), Refusal> {
    if function.block(function.entry).is_none() {
        return Err(bad("an entry block that does not exist"));
    }
    for id in &function.params {
        local_ty(function, *id)?;
    }
    for block in &function.blocks {
        for stmt in &block.stmts {
            statement(program, function, stmt)?;
        }
        terminator(program, function, &block.term)?;
    }
    // Nothing may be read on a path where it was not written first.
    let found_at = |refusal: Refusal| refusal.found_at(program.sites.get(function.site));
    let live = Live::of(function).map_err(found_at)?;
    let entry = live.entry(function.entry);
    if entry.is_some_and(|read| read.iter().any(|id| !function.params.contains(id))) {
        return Err(bad("a local that is read before it is written"));
    }
    Ok(())
}

/// The type of what the cell `atom` can hold.
fn held_by(function: &Function, atom: Atom) -> Result<Ty, Refusal> {
    match atom_ty(function, atom)? {
        Ty::Maybe(held) => Ok(*held),
        _ => Err(bad("a value that is not a cell")),
    }
}

fn assigned(function: &Function, dst: LocalId, ty: &Ty) -> Result<(), Refusal> {
    if local_ty(function, dst)? == *ty {
        Ok(())
    } else {
        Err(bad("a local written with a value of another type"))
    }
}

fn statement(program: &Program, function: &Function, stmt: &Stmt) -> Result<(), Refusal> {
    match stmt {
        Stmt::Assign { dst, value, .. } => {
            let ty = match value {
                Rvalue::Const(held) => held.ty(),
                Rvalue::Use(atom) => atom_ty(function, *atom)?,
                Rvalue::Int(_, left, right) | Rvalue::Within(_, left, right) => {
                    expect(function, *left, &Ty::Int)?;
                    expect(function, *right, &Ty::Int)?;
                    Ty::Int
                }
                Rvalue::Float(_, left, right) => {
                    expect(function, *left, &Ty::Float)?;
                    expect(function, *right, &Ty::Float)?;
                    Ty::Float
                }
                Rvalue::ToFloat(atom) => {
                    expect(function, *atom, &Ty::Int)?;
                    Ty::Float
                }
                Rvalue::ToInt(_, atom) => {
                    expect(function, *atom, &Ty::Float)?;
                    Ty::Int
                }
                Rvalue::Not(atom) => {
                    expect(function, *atom, &Ty::Bool)?;
                    Ty::Bool
                }
                Rvalue::DivideOr(left, right, fallback) => {
                    let ty = atom_ty(function, *left)?;
                    if !matches!(ty, Ty::Int | Ty::Float) {
                        return Err(bad("a division of something that is not a number"));
                    }
                    expect(function, *right, &ty)?;
                    expect(function, *fallback, &ty)?;
                    ty
                }
                Rvalue::Compare(_, left, right) => {
                    let ty = atom_ty(function, *left)?;
                    if !matches!(ty, Ty::Int | Ty::Float) {
                        return Err(bad("a comparison of something that is not a number"));
                    }
                    expect(function, *right, &ty)?;
                    Ty::Bool
                }
                Rvalue::EnumEqual(left, right) => {
                    let first = atom_ty(function, *left)?;
                    if !matches!(first, Ty::Enum(_)) || atom_ty(function, *right)? != first {
                        return Err(bad("comparison of values that are not one enumeration"));
                    }
                    Ty::Bool
                }
                Rvalue::Same(left, right) => {
                    let first = atom_ty(function, *left)?;
                    expect(function, *right, &first)?;
                    Ty::Bool
                }
                Rvalue::Compose(of, parts) => {
                    if parts.len() != of.components().len() || parts.is_empty() {
                        return Err(bad("a value built with the wrong number of parts"));
                    }
                    for part in parts {
                        expect(function, *part, &number_of(*of))?;
                    }
                    Ty::Builtin(*of)
                }
                Rvalue::Component(of, at, whole) => {
                    expect(function, *whole, &Ty::Builtin(*of))?;
                    if of.components().get(usize::from(*at)).is_none() {
                        return Err(bad("a part that the value does not have"));
                    }
                    number_of(*of)
                }
                Rvalue::Operate(operator, of, args) => operated(function, (*operator, *of), args)?,
                Rvalue::Make(of, fields) => {
                    let declared = program.structure(*of).ok_or(bad("an unknown structure"))?;
                    if declared.fields.len() != fields.len() {
                        return Err(bad("a structure built with the wrong number of fields"));
                    }
                    for (field, atom) in declared.fields.iter().zip(fields) {
                        expect(function, *atom, &field.ty)?;
                    }
                    Ty::Struct(*of)
                }
                Rvalue::Field(of, field, whole) => {
                    expect(function, *whole, &Ty::Struct(*of))?;
                    let declared = program.structure(*of).ok_or(bad("an unknown structure"))?;
                    let held = declared.fields.iter().find(|item| item.id == *field);
                    held.ok_or(bad("a field that is not declared"))?.ty.clone()
                }
                Rvalue::With(of, field, whole, value) => {
                    expect(function, *whole, &Ty::Struct(*of))?;
                    let declared = program.structure(*of).ok_or(bad("an unknown structure"))?;
                    let held = declared.fields.iter().find(|item| item.id == *field);
                    expect(
                        function,
                        *value,
                        &held.ok_or(bad("an undeclared field"))?.ty,
                    )?;
                    Ty::Struct(*of)
                }
                Rvalue::Recast(atom, to) => {
                    recast(program, &atom_ty(function, *atom)?, to)?;
                    to.clone()
                }
                Rvalue::Is(_, atom) | Rvalue::Only(_, atom) => match atom_ty(function, *atom)? {
                    Ty::Object(..) | Ty::Weak(_) => Ty::Bool,
                    _ => return Err(bad("a class asked of something else")),
                },
                Rvalue::Member(class, field, receiver) => {
                    instance(program, function, *receiver, *class)?;
                    member(program, *class, *field)?.ty.clone()
                }
                Rvalue::Empty(held) => Ty::Maybe(Box::new(held.clone())),
                Rvalue::Wrap(atom) => Ty::Maybe(Box::new(atom_ty(function, *atom)?)),
                Rvalue::Present(atom) => {
                    held_by(function, *atom)?;
                    Ty::Bool
                }
                Rvalue::ReadPresent(atom) => held_by(function, *atom)?,
                _ => turns::value(function, value)?,
            };
            assigned(function, *dst, &ty)
        }
        Stmt::SetMember {
            class,
            field,
            receiver,
            value,
            ..
        } => {
            instance(program, function, *receiver, *class)?;
            expect(function, *value, &member(program, *class, *field)?.ty)
        }
        Stmt::Emit {
            signal,
            receiver,
            args,
            ..
        } => {
            instance(program, function, *receiver, signal.owner)?;
            let held = program.signal(*signal);
            let held = held.ok_or(bad("an undeclared signal"))?;
            if held.params.len() != args.len() {
                return Err(bad("a signal emitted with the wrong number of arguments"));
            }
            for ((_, ty), atom) in held.params.iter().zip(args) {
                expect(function, *atom, ty)?;
            }
            Ok(())
        }
        Stmt::Collect {
            dsts, args, op, ty, ..
        } => collect::check(function, *op, ty, dsts, args),
        Stmt::Call {
            dsts, callee, args, ..
        } => {
            let target = program.called(*callee);
            let target = target.ok_or(bad("a call to a function that is gone"))?;
            if target.params.len() != args.len() || target.results.len() != dsts.len() {
                return Err(bad("a call with the wrong number of values"));
            }
            for (param, atom) in target.params.iter().zip(args) {
                expect(function, *atom, &local_ty(target, *param)?)?;
            }
            for (ty, dst) in target.results.iter().zip(dsts) {
                if let Some(dst) = dst {
                    assigned(function, *dst, ty)?;
                }
            }
            Ok(())
        }
        Stmt::Print { text, .. } => expect(function, *text, &Ty::Text),
        Stmt::Serve {
            dsts,
            what,
            class,
            args,
            ..
        } => serve::check(program, function, (*what, *class), (dsts, args)),
        Stmt::Unbind { signal, source, .. } => {
            program.signal(*signal).ok_or(bad("an undeclared signal"))?;
            instance(program, function, *source, signal.owner)
        }
        Stmt::Listen {
            dst,
            signal,
            source,
            receiver,
            ..
        } => {
            program.signal(*signal).ok_or(bad("an undeclared signal"))?;
            instance(program, function, *source, signal.owner)?;
            if !matches!(atom_ty(function, *receiver)?, Ty::Object(..)) {
                return Err(bad("a connection to something else"));
            }
            dst.map_or(Ok(()), |dst| assigned(function, dst, &Ty::Bool))
        }
        Stmt::CancelWaits {
            class, receiver, ..
        } => {
            program.class(*class).ok_or(bad("an unknown class"))?;
            instance(program, function, *receiver, *class)
        }
        Stmt::Native {
            dst,
            what,
            receiver,
            args,
            ..
        } => native::check(program, function, (*dst, what), *receiver, args),
    }
}

fn terminator(program: &Program, function: &Function, term: &Term) -> Result<(), Refusal> {
    let exists = |id| {
        function
            .block(id)
            .ok_or(bad("a jump to a block that does not exist"))
    };
    match term {
        Term::Goto(target) => exists(*target).map(|_| ()),
        Term::Branch {
            condition,
            then,
            otherwise,
        } => {
            expect(function, *condition, &Ty::Bool)?;
            exists(*then)?;
            exists(*otherwise).map(|_| ())
        }
        Term::Switch { value, arms } => {
            let Ty::Enum(of) = atom_ty(function, *value)? else {
                return Err(bad("a switch on something that is not an enumeration"));
            };
            let declared = program.enumeration(of);
            let declared = declared.ok_or(bad("an unknown enumeration"))?;
            if arms.len() != declared.cases.len() {
                return Err(bad("an incomplete switch"));
            }
            // One arm per case, in declaration order.
            for ((owner, case, target), expected) in arms.iter().zip(&declared.cases) {
                if *owner != of || *case != expected.id {
                    return Err(bad("a switch arm that is not its case"));
                }
                exists(*target)?;
            }
            Ok(())
        }
        Term::Wait {
            awaited, captured, ..
        } => {
            match awaited {
                Awaited::Time(seconds) | Awaited::Restart(seconds) => {
                    expect(function, *seconds, &Ty::Float)?;
                }
                Awaited::End { what, args } => serve::started(function, *what, args)?,
                Awaited::Signal { .. } => {}
                Awaited::Ability { node, args } => {
                    let takes = node.takes().iter().filter_map(|part| aid::plain(part.1));
                    let takes: Vec<Ty> = takes.collect();
                    // A condition is asked by the graph itself, not by the wait.
                    let given = match node {
                        visual::graph::AbilityNode::Condition => 0,
                        _ => takes.len(),
                    };
                    if args.len() != given {
                        return Err(bad("a wait with the wrong number of values"));
                    }
                    for (atom, ty) in args.iter().zip(&takes) {
                        expect(function, *atom, ty)?;
                    }
                }
            }
            for local in captured {
                local_ty(function, *local)?;
            }
            Ok(())
        }
        Term::Fail { message, .. } => expect(function, *message, &Ty::Text),
        Term::Return(results) => {
            if results.len() != function.results.len() {
                return Err(bad("a return with the wrong number of values"));
            }
            for (atom, ty) in results.iter().zip(&function.results) {
                expect(function, *atom, ty)?;
            }
            Ok(())
        }
    }
}

/// The operator an arithmetic node applies, for emission.
pub(crate) const fn symbol(op: Arithmetic) -> &'static str {
    match op {
        Arithmetic::Add => "+",
        Arithmetic::Subtract => "-",
        Arithmetic::Multiply => "*",
        Arithmetic::Divide => "/",
        Arithmetic::Remainder => "%",
    }
}

fn member(
    program: &Program,
    class: crate::ir::Qual,
    field: crate::ir::Qual,
) -> Result<&crate::ir::Member, Refusal> {
    let declared = program.class(class).ok_or(bad("an unknown class"))?;
    let held = declared.members.iter().find(|item| item.id == field);
    held.ok_or(bad("a member that is not declared"))
}
