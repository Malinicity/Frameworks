//! How a saved run of an ability graph is written and read back: its variables,
//! and for each wait where it goes on and what it keeps.

use super::ability::{CORE, variant};
use super::names::Names;
use super::writer::Writer;
use crate::ir::{Class, Program, Ty};
use crate::refusal::Refusal;

/// How a variable is written into a saved run and read back.
fn kept_as(
    program: &Program,
    names: &Names<'_>,
    ty: &Ty,
    place: &str,
) -> Result<(String, String), Refusal> {
    match ty {
        Ty::Enum(of) => {
            let cases = program.enumerations.iter().find(|held| held.id == *of);
            let cases = cases.ok_or(Refusal::internal("an enumeration that is gone"))?;
            let path = names.enumeration_path(*of);
            let mut out = String::new();
            let mut back = String::new();
            for (at, case) in cases.cases.iter().enumerate() {
                let case = [&path, "::", &names.case(*of, case.id)].concat();
                let at = at.to_string();
                out.push_str(&[&case, " => ", &at, "_u32, "].concat());
                back.push_str(&[&at, " => ", &case, ", "].concat());
            }
            let put = [CORE, "::Keep::put(&match ", place, " { ", &out, "}, out);"];
            let read = ["match <u32 as ", CORE, "::Keep>::take(from)? { "];
            let take = [&read.concat(), &back, "_ => return None }"];
            Ok((put.concat(), take.concat()))
        }
        _ => Ok((
            [CORE, "::Keep::put(&", place, ", out);"].concat(),
            [CORE, "::Keep::take(from)?"].concat(),
        )),
    }
}

pub(super) fn record(
    w: &mut Writer,
    program: &Program,
    names: &Names<'_>,
    class: &Class,
) -> Result<(), Refusal> {
    let mut reads = Vec::new();
    w.open("fn write(&self, out: &mut Vec<u8>) {");
    w.line("let _ = out;");
    for member in &class.members {
        let field = names.member(class.id, member.id);
        let place = ["self.", &field].concat();
        let held = kept_as(program, names, &member.ty, &place)?;
        w.line(&held.0);
        reads.push([&place, " = ", &held.1, ";"].concat());
    }
    w.close("}");
    let head = [
        "fn read(&mut self, from: &mut ",
        CORE,
        "::Reader<'_>) -> Option<()> {",
    ];
    w.open(&head.concat());
    w.line("let _ = from;");
    for line in reads {
        w.line(&line);
    }
    w.line("Some(())");
    w.close("}");
    Ok(())
}

pub(super) fn steps(
    w: &mut Writer,
    (program, names): (&Program, &Names<'_>),
    step: &str,
    kinds: &[Vec<(&Ty, bool)>],
) -> Result<(), Refusal> {
    let mut reads = Vec::new();
    w.open(&["fn write_step(step: &", step, ", out: &mut Vec<u8>) {"].concat());
    w.line("let _ = out;");
    w.open("match *step {");
    for (at, types) in kinds.iter().enumerate() {
        let number = [CORE, "::Keep::put(&", &at.to_string(), "_u32, out);"];
        let mut puts = Vec::from([number.concat()]);
        let mut takes = Vec::new();
        let mut bound = Vec::new();
        for (number, &(ty, is_shared)) in types.iter().enumerate() {
            let place = ["v", &number.to_string()].concat();
            if is_shared {
                let held = kept_as(program, names, ty, &["**", &place].concat())?;
                puts.push(held.0);
                takes.push(["std::rc::Rc::new(", &held.1, ")"].concat());
            } else {
                let held = kept_as(program, names, ty, &["*", &place].concat())?;
                puts.push(held.0.replace("&*", ""));
                takes.push(held.1);
            }
            bound.push(["ref ", &place].concat());
        }
        let pattern = [step, "::", &variant(at, &bound)].concat();
        let made = [step, "::", &variant(at, &takes)].concat();
        w.line(&[&pattern, " => { ", &puts.join(" "), " }"].concat());
        reads.push([&at.to_string(), " => ", &made, ","].concat());
    }
    w.close("}");
    w.close("}");
    let head = [
        "fn read_step(from: &mut ",
        CORE,
        "::Reader<'_>) -> Option<",
        step,
        "> {",
    ];
    w.open(&head.concat());
    if reads.is_empty() {
        w.line("let _ = from;");
        w.line("None");
    } else {
        w.open(&["Some(match <u32 as ", CORE, "::Keep>::take(from)? {"].concat());
        for line in reads {
            w.line(&line);
        }
        w.line("_ => return None,");
        w.close("})");
    }
    w.close("}");
    Ok(())
}
