//! How an object moves its timelines, at each step of the engine.

use super::facade::{Given, itself};
use super::imports::Need;
use super::writer::Writer;
use crate::ir::{Class, Function, Moment, Program, Timeline, Variant};
use crate::refusal::Refusal;
use visual::semantic::Clock;

/// Whether the objects of `class` have a timeline of `clock`.
pub(super) fn ticks(class: &Class, clock: Clock) -> bool {
    class.timelines.iter().any(|held| held.held.clock == clock)
}

/// Move the timelines of `clock` by the step the engine gave, and run what
/// happens in it, in order. No borrow of the instance is held while it runs.
pub(super) fn advance(
    w: &mut Writer,
    given: Given<'_>,
    class: &Class,
    clock: Clock,
) -> Result<(), Refusal> {
    let of_clock = class
        .timelines
        .iter()
        .filter(|held| held.held.clock == clock);
    for timeline in of_clock {
        w.require(Need::Support);
        let field = given.1.player(timeline.id);
        let shape = ["crate::contents::", &given.1.timeline(timeline.id)].concat();
        w.line(&["this.clone().bind_mut().", &field, ".begin(p1);"].concat());
        w.open("loop {");
        let next = [".next(&", &shape, ");"].concat();
        w.line(&["let next = this.clone().bind_mut().", &field, &next].concat());
        w.line("let Some(moment) = next else { break };");
        w.open("match moment {");
        for moment in moments(given.0, class, timeline) {
            let name = match moment {
                Moment::Updated => String::from("Updated"),
                Moment::Finished => String::from("Finished"),
                Moment::Event(track) => ["Event(", &track.to_string(), ")"].concat(),
            };
            w.open(&["support::Moment::", &name, " => {"].concat());
            for function in listening(given.0, class, (timeline, moment)) {
                run(w, given, (class, function))?;
            }
            w.close("}");
        }
        w.line("_ => {}");
        w.close("}");
        w.close("}");
    }
    Ok(())
}

/// The moments of a timeline that something follows, each once.
fn moments(program: &Program, class: &Class, timeline: &Timeline) -> Vec<Moment> {
    let mut found = Vec::new();
    for function in &program.functions {
        if let Variant::Moment {
            timeline: of,
            moment,
            ..
        } = function.variant
            && function.owner == Some(class.id)
            && of == timeline.id
            && !found.contains(&moment)
        {
            found.push(moment);
        }
    }
    found
}

fn listening<'p>(
    program: &'p Program,
    class: &Class,
    (timeline, wanted): (&Timeline, Moment),
) -> impl Iterator<Item = &'p Function> {
    let (class, timeline) = (class.id, timeline.id);
    program.functions.iter().filter(move |function| {
        let here = function.owner == Some(class);
        here && matches!(function.variant, Variant::Moment { timeline: of, moment, .. }
            if of == timeline && moment == wanted)
    })
}

fn run(
    w: &mut Writer,
    (program, names, needs): Given<'_>,
    (class, function): (&Class, &Function),
) -> Result<(), Refusal> {
    w.require(Need::Functions);
    let call = [
        "support::probe(",
        &needs.of(names, function)?.to_string(),
        ", ",
        &function.site.number().to_string(),
        ").and_then(|()| functions::",
        &names.of(function),
        "(",
        itself(program, class.id),
        "))",
    ];
    w.line("support::clear_fault();");
    w.open(&["match ", &call.concat(), " {"].concat());
    w.line("Ok(()) => support::clear_fault(),");
    w.line("Err(fault) => support::report(fault),");
    w.close("}");
    // What ran may have freed the instance.
    w.line("if !this.is_instance_valid() { return; }");
    Ok(())
}
