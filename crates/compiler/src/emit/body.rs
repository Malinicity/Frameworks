//! A function as Rust: its signature, its locals and its structured body.

use super::names::Names;
use super::stmt::{Cx, statement};
use super::ty;
use super::writer::Writer;
use crate::ir::{Atom, Awaited, Function, Program, Rvalue, Stmt, Term, Ty, Variant};
use crate::live::Live;
use crate::refusal::Refusal;
use crate::structure::{Tree, tree};

fn returns(names: &Names<'_>, results: &[Ty]) -> String {
    match results {
        [] => String::from("()"),
        [only] => ty::ty(names, only),
        many => {
            let each: Vec<String> = many.iter().map(|held| ty::ty(names, held)).collect();
            ["(", &each.join(", "), ")"].concat()
        }
    }
}

/// A Rust tuple of `items`: `()` for none, `(a,)` for one.
pub(super) fn tuple(items: &[String]) -> String {
    if items.is_empty() {
        String::from("()")
    } else {
        ["(", &items.join(", "), ",)"].concat()
    }
}

/// Whether the function can start no other activation: it calls no compiled
/// function, emits no signal, touches no object and waits for nothing. Nothing
/// can nest inside it, so it has no depth to count and no guard of its own.
/// Its calls are made through `support::probe`, which checks the depth and the
/// stack as the guard would, so the limit holds for it as for any function.
pub(super) fn leaf(function: &Function) -> bool {
    let plain = |stmt: &Stmt| match stmt {
        Stmt::Collect { .. } => true,
        Stmt::Assign { value, .. } => !matches!(value, Rvalue::Member(..)),
        _ => false,
    };
    function.variant == Variant::Plain
        && function
            .blocks
            .iter()
            .all(|block| !matches!(block.term, Term::Wait { .. }) && block.stmts.iter().all(plain))
}

pub(super) fn function(
    w: &mut Writer,
    program: &Program,
    names: &Names<'_>,
    function: &Function,
) -> Result<(), Refusal> {
    let live = Live::of(function)?;
    let cx = Cx {
        program,
        names,
        function,
        folded: super::fold::constants(function),
    };
    let params: Vec<String> = function
        .params
        .iter()
        .map(|id| {
            let held = function
                .local(*id)
                .map_or_else(String::new, |local| ty::ty(names, &local.ty));
            [&cx.local(*id), ": ", &held].concat()
        })
        .collect();
    w.site_line(
        function.site,
        "#[allow(unused_mut, unused_assignments, unused_variables)]",
    );
    let head = [
        "pub fn ",
        &names.of(function),
        "(",
        &params.join(", "),
        ") -> Outcome<",
        &returns(names, &function.results),
        "> {",
    ]
    .concat();
    w.open_at(function.site, &head);
    if !leaf(function) {
        let site = function.site.number().to_string();
        w.site_line(
            function.site,
            &["let _activation = support::enter(", &site, ")?;"].concat(),
        );
    }
    for (number, local) in function.locals.iter().enumerate() {
        let id = crate::ir::LocalId(crate::origin::number(number));
        if function.params.contains(&id) || cx.folded.contains_key(&id) {
            continue;
        }
        let line = [
            "let mut ",
            &cx.local(id),
            ": ",
            &ty::ty(names, &local.ty),
            ";",
        ]
        .concat();
        w.line(&line);
    }
    let body = tree(function)?;
    emit_tree(w, &cx, &live, &body)?;
    w.close("}");
    w.line("");
    Ok(())
}

fn label(number: u32) -> String {
    ["'n", &number.to_string()].concat()
}

fn emit_tree(w: &mut Writer, cx: &Cx<'_>, live: &Live, node: &Tree) -> Result<(), Refusal> {
    match node {
        Tree::Run(block) => {
            let found = cx.function.block(*block);
            let found = found.ok_or(Refusal::internal("a block that is gone"))?;
            let empty = crate::live::Set::new();
            let mut index = 0;
            while let Some(stmt) = found.stmts.get(index) {
                let after_of = |at: usize| match live.after(*block, at) {
                    Some(found) => found,
                    None => &empty,
                };
                if super::fuse::append_in_place(w, cx, &found.stmts, index, after_of(index + 1)) {
                    index += 2;
                    continue;
                }
                statement(w, cx, stmt, after_of(index))?;
                index += 1;
            }
        }
        Tree::Seq(items) => {
            for item in items {
                emit_tree(w, cx, live, item)?;
            }
        }
        Tree::If {
            condition,
            then,
            otherwise,
        } => {
            let test = cx.read(&[*condition], 0, &crate::live::Set::new());
            w.open(&["if ", &test, " {"].concat());
            emit_tree(w, cx, live, then)?;
            w.close("} else {");
            w.open("");
            emit_tree(w, cx, live, otherwise)?;
            w.close("}");
        }
        Tree::Match { value, arms } => {
            let subject = cx.read(&[*value], 0, &crate::live::Set::new());
            w.open(&["match ", &subject, " {"].concat());
            for (of, case, arm) in arms {
                let pattern = [&cx.names.enumeration(*of), "::", &cx.names.case(*of, *case)];
                w.open(&[&pattern.concat(), " => {"].concat());
                emit_tree(w, cx, live, arm)?;
                w.close("}");
            }
            w.close("}");
        }
        Tree::Labelled { label: id, body } => {
            w.open(&[&label(*id), ": {"].concat());
            emit_tree(w, cx, live, body)?;
            w.close("}");
        }
        Tree::Loop { label: id, body } => {
            w.open(&[&label(*id), ": loop {"].concat());
            emit_tree(w, cx, live, body)?;
            w.close("}");
        }
        Tree::Break(id) => w.line(&["break ", &label(*id), ";"].concat()),
        Tree::Continue(id) => w.line(&["continue ", &label(*id), ";"].concat()),
        Tree::Wait {
            awaited,
            part,
            captured,
            site,
        } => {
            let class = cx
                .function
                .owner
                .ok_or(Refusal::internal("a wait outside a class"))?;
            let receiver = cx.function.params.first().copied();
            let receiver = receiver.ok_or(Refusal::internal("a wait without an instance"))?;
            let none = crate::live::Set::new();
            let sent: Vec<String> = captured
                .iter()
                .map(|local| cx.read(&[Atom::Local(*local)], 0, &none))
                .collect();
            let tuple = tuple(&sent);
            let number = site.number().to_string();
            let object = [
                "support::resolve::<",
                &cx.names.class(class),
                ">(",
                &cx.local(receiver),
                ", ",
                &number,
                ")?",
            ]
            .concat();
            let field = cx.names.waits(cx.function, *part);
            let arm = match awaited {
                Awaited::Time(seconds) => {
                    let seconds = cx.read(&[*seconds], 0, &none);
                    [
                        "object.bind_mut().",
                        &field,
                        ".arm(",
                        &seconds,
                        ", ",
                        &tuple,
                        ", ",
                        &number,
                        ")?;",
                    ]
                    .concat()
                }
                Awaited::Signal(_) => [
                    "object.bind_mut().",
                    &field,
                    ".arm_signal(",
                    &tuple,
                    ", ",
                    &number,
                    ")?;",
                ]
                .concat(),
            };
            w.site_line(
                *site,
                &["{ let mut object = ", &object, "; ", &arm, " }"].concat(),
            );
            w.line("return Ok(());");
        }
        Tree::Return(results) => {
            let none = crate::live::Set::new();
            let each: Vec<String> = (0..results.len())
                .map(|at| cx.read(results, at, &none))
                .collect();
            let value = match each.as_slice() {
                [] => String::from("()"),
                [only] => only.clone(),
                many => ["(", &many.join(", "), ")"].concat(),
            };
            w.line(&["return Ok(", &value, ");"].concat());
        }
    }
    Ok(())
}
