//! A function as Rust: its signature, its locals and its structured body.

use super::frame::{LARGE, Needs, Prepared};
use super::imports::Need;
use super::late::gives;
use super::names::Names;
use super::shown::Planned;
use super::stmt::Cx;
use super::stores::Plan;
use super::ty;
use super::writer::Writer;
use crate::aid::Aid;
use crate::ir::{Atom, Awaited, Function, LocalId, Program, Qual, Rvalue, Stmt, Term, Ty, Variant};
use crate::origin::{ReceiverRole, SiteId};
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
        Stmt::Native { what, .. } => what.reads,
        Stmt::Serve { what, .. } => {
            let sees = what.holds() && !matches!(what, Aid::Row | Aid::Rows);
            !what.yields() && !sees
        }
        _ => false,
    };
    function.variant == Variant::Plain
        && function
            .blocks
            .iter()
            .all(|block| !matches!(block.term, Term::Wait { .. }) && block.stmts.iter().all(plain))
}

/// The name a parameter is given: one nobody reads says so.
pub(super) fn param_name(cx: &Cx<'_>, plan: &Plan, id: LocalId) -> String {
    let function = cx.function;
    let name = cx.name(id);
    // The receiver keeps its name for the debugger.
    let first = function.owner.is_some() && function.params.first() == Some(&id);
    if first || plan.mutable.contains(&id) || plan.read.contains(&id) {
        name
    } else {
        ["_", &name].concat()
    }
}

pub(super) fn function(
    w: &mut Writer,
    program: &Program,
    names: &Names<'_>,
    (number, function): (usize, &Function),
    prepared: Prepared,
    needs: &Needs,
) -> Result<(), Refusal> {
    let found_at = |refusal: Refusal| refusal.found_at(program.sites.get(function.site));
    let Prepared {
        folded,
        texts,
        plan,
    } = prepared;
    let cx = Cx {
        program,
        names,
        function,
        folded,
        texts,
        needs,
        lent: &plan.lent,
        borrowed: super::ability_shared::borrowed(program, function),
    };
    let own = function.owner.map(|class| {
        let held = ["own: &godot::obj::Gd<", &names.own_path(class), ">"];
        held.concat()
    });
    let before = super::ability::world(program, function)
        .into_iter()
        .chain(own)
        .collect();
    let params: Vec<(String, String)> = function
        .params
        .iter()
        .map(|id| {
            let held = function
                .local(*id)
                .map_or_else(String::new, |local| ty::ty(names, &local.ty));
            let held = if cx.borrowed.contains(id) {
                ["&", &super::ability_shared::shared(&held)].concat()
            } else {
                held
            };
            let name = param_name(&cx, &plan, *id);
            let name = if plan.mutable.contains(id) {
                ["mut ", &name].concat()
            } else {
                name
            };
            (name, held)
        })
        .collect();
    let name = names.of(function);
    let gives_back = returns(names, &function.results);
    let (alias, head) =
        super::packed::declared(program, (&name, function), before, (&params, &gives_back));
    if let Some(alias) = alias {
        w.line(&alias);
    }
    // A body joins the method that calls it: what the optimizer learns filling a
    // list is then still known where the list is read.
    w.line(if needs.of(names, function)? > LARGE {
        "#[inline(never)]"
    } else {
        "#[inline]"
    });
    let place = w.open_at(function.site, &head);
    w.enter_body(receiver_role(&cx));
    // What works on the instance takes it as `own`; in a Release build what
    // tells the debugger of it is all that may.
    if function.owner.is_some()
        && let Some(first) = function.params.first()
    {
        let world = super::ability::runs_in_world(program, function);
        let held = if world { ", &cx" } else { "" };
        w.line(&["let _ = (&", &cx.local(*first), ", &own", held, ");"].concat());
    }
    super::packed::handed_on(w, program, function, &params);
    timed(w, &cx, number);
    let shown = super::shown::plan(&cx, &plan);
    shown.begin(w, &cx);
    if !leaf(function) {
        let site = function.site.number().to_string();
        w.require(Need::Support);
        w.site_line(
            function.site,
            &["let _activation = support::enter(", &site, ")?;"].concat(),
        );
        // Where the node the function begins at is stopped at.
        if let Some(first) = function.block(function.entry) {
            w.alias_previous(first.site)?;
        }
    }
    for (number, local) in function.locals.iter().enumerate() {
        let id = crate::ir::LocalId(crate::origin::number(number));
        let used = plan.stored.contains(&id) || plan.read.contains(&id);
        if function.params.contains(&id) || cx.is_unbuilt(id) || !used {
            continue;
        }
        let keyword = if plan.mutable.contains(&id) {
            "let mut "
        } else {
            "let "
        };
        w.declare(keyword, cx.local(id), &ty::ty(names, &local.ty));
    }
    let body = tree(function).map_err(found_at)?;
    emit_tree(w, &cx, (&plan, &shown), &body, true)?;
    w.declared_all();
    w.leave_body();
    w.close("}");
    super::shown::record(w, &cx, &plan, shown, place);
    w.line("");
    Ok(())
}

/// What a frame of the function keeps of the instance it runs for.
fn receiver_role(cx: &Cx<'_>) -> ReceiverRole {
    if cx.function.owner.is_none() {
        return ReceiverRole::Free;
    }
    let first = cx.function.params.first();
    let kept = first.is_some_and(|id| cx.local(*id) == "p0");
    if kept {
        ReceiverRole::Receiver
    } else {
        ReceiverRole::Unavailable
    }
}

/// The instance the body runs for, as the debugger is told it.
fn instance(cx: &Cx<'_>) -> &'static str {
    match cx.function.owner {
        Some(_) => "own.instance_id_unchecked().to_i64()",
        None => "0",
    }
}

/// Tell that execution arrived at the node of `site`. A Release build does
/// not compile it.
fn arrived(w: &mut Writer, cx: &Cx<'_>, site: SiteId) {
    let site = site.number().to_string();
    let told = [
        "#[cfg(debug_assertions)] crate::trace::passed(",
        &site,
        ", ",
        instance(cx),
        ");",
    ];
    w.before_next(&told.concat());
}

/// Time the activation of the function, which is the one numbered `number`,
/// from here to its end. A Release build does not compile it.
fn timed(w: &mut Writer, cx: &Cx<'_>, number: usize) {
    let function = cx.function;
    let first = function.block(function.entry);
    let first = first.map_or(function.site, |block| block.site);
    let told = [
        "#[cfg(debug_assertions)] let _timed = crate::trace::enter(",
        &number.to_string(),
        ", ",
        &function.site.number().to_string(),
        ", ",
        &first.number().to_string(),
        ", ",
        instance(cx),
        ");",
    ];
    w.before_next(&told.concat());
}

fn label(number: u32) -> String {
    ["'n", &number.to_string()].concat()
}

/// What makes a wait that starts over forget whoever waits at the same node,
/// through whichever path they came.
fn forgotten(cx: &Cx<'_>, class: Qual, awaited: &Awaited, site: SiteId) -> String {
    let mut out = String::new();
    if !matches!(awaited, Awaited::Restart(_)) {
        return out;
    }
    let functions = cx.program.functions.iter();
    for function in functions.filter(|held| held.owner == Some(class)) {
        for block in &function.blocks {
            if let Term::Wait { part, site: at, .. } = &block.term
                && *at == site
            {
                let field = cx.names.waits(function, *part);
                out.push_str(&["object.bind_mut().", &field, ".cancel(); "].concat());
            }
        }
    }
    out
}

/// `last` says that nothing of the body runs after `node` in the text.
fn emit_tree(
    w: &mut Writer,
    cx: &Cx<'_>,
    held: (&Plan, &Planned),
    node: &Tree,
    last: bool,
) -> Result<(), Refusal> {
    let (plan, shown) = held;
    match node {
        Tree::Run(block) => {
            let found = cx.function.block(*block);
            let found = found.ok_or(Refusal::internal("a block that is gone"))?;
            let empty = crate::live::Set::new();
            let mut index = 0;
            w.next_block();
            arrived(w, cx, found.site);
            while let Some(stmt) = found.stmts.get(index) {
                let after_of = |at: usize| match plan.live.after(*block, at) {
                    Some(found) => found,
                    None => &empty,
                };
                if let Some(push) = plan.pushes.get(&(*block, index)) {
                    super::fuse::write(w, cx, stmt, push, after_of(index + 1))?;
                    shown.stored(w, push.list);
                    index += 2;
                    continue;
                }
                if !plan.skip.contains(&(*block, index)) {
                    let held = (stmt, after_of(index));
                    super::lent::write(w, cx, shown, (*block, index), held)?;
                }
                index += 1;
            }
        }
        Tree::Seq(items) => {
            for (at, item) in items.iter().enumerate() {
                emit_tree(w, cx, held, item, last && at + 1 == items.len())?;
            }
        }
        Tree::If {
            site,
            condition,
            then,
            otherwise,
        } => {
            let test = cx.read(&[*condition], 0, &crate::live::Set::new());
            w.open_at(*site, &["if ", &test, " {"].concat());
            emit_tree(w, cx, held, then, last)?;
            w.close("} else {");
            w.open("");
            emit_tree(w, cx, held, otherwise, last)?;
            w.close("}");
        }
        Tree::Match { site, value, arms } => {
            let subject = cx.read(&[*value], 0, &crate::live::Set::new());
            w.open_at(*site, &["match ", &subject, " {"].concat());
            for (of, case, arm) in arms {
                let name = cx.names.enumeration_path(*of);
                let pattern = [&name, "::", &cx.names.case(*of, *case)];
                w.open(&[&pattern.concat(), " => {"].concat());
                emit_tree(w, cx, held, arm, last)?;
                w.close("}");
            }
            w.close("}");
        }
        Tree::Labelled { label: id, body } => {
            w.open(&[&label(*id), ": {"].concat());
            emit_tree(w, cx, held, body, false)?;
            w.close("}");
        }
        Tree::Loop { label: id, body } => {
            w.open(&[&label(*id), ": loop {"].concat());
            emit_tree(w, cx, held, body, false)?;
            w.close("}");
        }
        Tree::Break(id) => w.line(&["break ", &label(*id), ";"].concat()),
        Tree::Continue(id) => w.line(&["continue ", &label(*id), ";"].concat()),
        Tree::Wait {
            awaited,
            part,
            captured,
            then,
            site,
        } if super::ability::runs_in_world(cx.program, cx.function) => {
            // What the activation goes on to read is not given away here.
            let after = then.and_then(|next| plan.live.entry(next));
            let after = after.map_or_else(crate::live::Set::new, Clone::clone);
            super::ability_nodes::arm(w, cx, (awaited, *part), (captured, &after, *site))?;
            if then.is_none() {
                w.line(&gives("Ok(())", last));
            }
        }
        Tree::Wait {
            awaited,
            part,
            captured,
            site,
            ..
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
            w.require(Need::Support);
            let object = cx.object(class, &[Atom::Local(receiver)], site.number());
            let field = cx.names.waits(cx.function, *part);
            let arm = match awaited {
                Awaited::Time(seconds) | Awaited::Restart(seconds) => {
                    let seconds = cx.read(&[*seconds], 0, &none);
                    [
                        &forgotten(cx, class, awaited, *site),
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
                Awaited::Signal {
                    signal,
                    source,
                    limit,
                } => {
                    let held = (class, &*field, &*tuple);
                    super::signals::arm(cx, held, (*signal, *source, *limit), *site)?
                }
                Awaited::End { what, args } => {
                    super::serve::arm(cx, (class, &field, &tuple), (*what, args), *site)?
                }
                Awaited::Ability { .. } => {
                    return Err(Refusal::internal("a wait of an ability outside an ability"));
                }
            };
            w.site_line(
                *site,
                &["{ let mut object = ", &object, "; ", &arm, " }"].concat(),
            );
            w.line(&gives("Ok(())", last));
        }
        Tree::Fail { message, site } => {
            w.require(Need::Support);
            let text = cx.seen(*message);
            let number = site.number().to_string();
            let failed = ["Err(support::failed(&", &text, ", ", &number, "))"];
            w.site_line(*site, &gives(&failed.concat(), last));
        }
        Tree::Return(results, site) => {
            let none = crate::live::Set::new();
            let each: Vec<String> = (0..results.len())
                .map(|at| cx.read(results, at, &none))
                .collect();
            let value = match each.as_slice() {
                [] => String::from("()"),
                [only] => String::from(super::ty::bare(only)),
                many => ["(", &many.join(", "), ")"].concat(),
            };
            w.site_line(*site, &gives(&["Ok(", &value, ")"].concat(), last));
        }
    }
    Ok(())
}
