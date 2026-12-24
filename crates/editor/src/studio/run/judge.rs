//! What the breakpoints of a debug run do when they are reached: a condition
//! and a hit count decide whether the game is held, and a logpoint writes a
//! message instead of holding it. All of it is decided here, by the debugger
//! host, from values it reads in the stopped frame; the game runs nothing for
//! it.

use super::sites::{Group, Sites};
use super::values::size;
use crate::studio::Studio;
use crate::studio::build::{Line, Target};
use builder::Level;
use compiler::{Label, Scalar};
use debugger::{Frame, Judge, Local};
use iced::futures::channel::mpsc as stream;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use visual::graph::{Constant, Float, Trigger, Watched};

/// More than this many lines waiting to be shown, or kept of a run, and the
/// oldest are let go.
const KEPT: usize = 500;

/// The breakpoint of a node or of a state as the running game holds it.
pub(super) struct Rule {
    target: Target,
    /// Its lines, as the session was given them.
    group: Group,
    trigger: Trigger,
    /// How many times it was reached with its condition true.
    reached: u64,
}

impl Rule {
    pub(super) fn new(target: Target, group: Group, trigger: Trigger) -> Self {
        Self {
            target,
            group,
            trigger,
            reached: 0,
        }
    }

    /// What reaching it once comes to, `value` answering what the frame holds.
    fn reached(&mut self, value: impl Fn(Watched) -> Option<Constant>) -> Outcome {
        if self.trigger.off {
            return Outcome::Pass;
        }
        if let Some(condition) = self.trigger.condition {
            let held = value(condition.value).and_then(|held| condition.holds(held));
            match held {
                Some(true) => {}
                Some(false) => return Outcome::Pass,
                None => return Outcome::Unread,
            }
        }
        self.reached = self.reached.saturating_add(1);
        if self
            .trigger
            .hits
            .is_some_and(|hits| !hits.admits(self.reached))
        {
            return Outcome::Pass;
        }
        let Some(log) = &self.trigger.log else {
            return Outcome::Hold;
        };
        let values = log.values.iter();
        let values = values.map(|held| (*held, value(*held).map(Constant::written)));
        Outcome::Log(Said {
            target: self.target,
            text: log.text.clone(),
            values: values.collect(),
        })
    }
}

enum Outcome {
    Hold,
    Pass,
    /// The condition reads a value the frame did not give.
    Unread,
    Log(Said),
}

/// A line a logpoint wrote, or why a condition could not be asked.
#[derive(Debug, PartialEq)]
pub(super) struct Said {
    target: Target,
    text: Box<str>,
    /// Each value with what it read; none when the frame did not give it.
    values: Vec<(Watched, Option<String>)>,
}

/// What the breakpoints of a run do, shared with the thread of its session.
#[derive(Default)]
pub(super) struct Rules {
    held: Vec<Rule>,
    said: VecDeque<Said>,
    /// Lines let go because they were not taken in time.
    lost: u64,
}

impl Rules {
    /// Hold `next` in place of the rules held. A node keeps its count while
    /// what it does is the same. One whose breakpoint went stays, off, for
    /// the session may reach it before it hears of that.
    pub(super) fn replace(&mut self, mut next: Vec<Rule>) {
        for old in std::mem::take(&mut self.held) {
            // A state is known by its lines: its place moves as its tree is
            // edited.
            let same = next.iter_mut().find(|held| match old.target {
                Target::State { .. } => held.group == old.group,
                _ => held.target == old.target,
            });
            match same {
                Some(held) if held.trigger == old.trigger => held.reached = old.reached,
                Some(_) => {}
                None => {
                    let mut retired = old;
                    retired.trigger.off = true;
                    next.push(retired);
                }
            }
        }
        self.held = next;
    }

    fn say(&mut self, said: Said) {
        if self.said.len() == KEPT {
            self.said.pop_front();
            self.lost = self.lost.saturating_add(1);
        }
        self.said.push_back(said);
    }

    /// Whether the game is held at a place where `points` stand. One that has
    /// no rule holds it.
    fn judge(
        &mut self,
        points: &[&Group],
        value: impl Fn(Target, Watched) -> Option<Constant>,
    ) -> bool {
        let ruled = |point: &&Group| self.held.iter().any(|rule| rule.group == **point);
        let mut hold = points.is_empty() || !points.iter().all(ruled);
        let mut said = Vec::new();
        for rule in &mut self.held {
            if !points.iter().any(|point| **point == rule.group) {
                continue;
            }
            let target = rule.target;
            match rule.reached(|watched| value(target, watched)) {
                Outcome::Hold => hold = true,
                Outcome::Pass => {}
                Outcome::Unread => {
                    hold = true;
                    said.push(Said {
                        target,
                        text: Box::from(
                            "The condition could not be read here, so the game is held",
                        ),
                        values: Vec::new(),
                    });
                }
                Outcome::Log(line) => said.push(line),
            }
        }
        for line in said {
            self.say(line);
        }
        hold
    }
}

/// The judge of one session over `rules`, telling `notice` when there are
/// lines to take.
pub(super) fn judge(
    rules: Arc<Mutex<Rules>>,
    sites: Arc<Sites>,
    mut notice: stream::Sender<()>,
) -> Judge {
    Box::new(
        move |frame: &Frame, points: &[&Group], read: &dyn Fn(&str, u64) -> Local| {
            // A table nobody can read decides nothing: the game is held.
            let Ok(mut rules) = rules.lock() else {
                return true;
            };
            let hold = rules.judge(points, |target, watched| {
                value_of(&sites, frame, (target, watched), read)
            });
            if !rules.said.is_empty() {
                // A full channel has a notice on its way already.
                drop(notice.try_send(()));
            }
            hold
        },
    )
}

/// What the frame holds of `watched`, which the node of `target` reads.
fn value_of(
    sites: &Sites,
    frame: &Frame,
    (target, watched): (Target, Watched),
    read: &dyn Fn(&str, u64) -> Local,
) -> Option<Constant> {
    let at = frame.file.as_deref().zip(frame.line)?;
    let (local, scalar) = found(sites, at, target, watched)?;
    constant(scalar, read(local, size(scalar)))
}

/// The local that holds `watched` where the line `(file, line)` stops, when
/// the generated code holds it there.
pub(super) fn found<'a>(
    sites: &'a Sites,
    (file, line): (&str, u32),
    target: Target,
    watched: Watched,
) -> Option<(&'a str, Scalar)> {
    // A state reads variables of its tree and has no graph.
    let within = match target {
        Target::Node { graph, .. } => Some(graph),
        _ => None,
    };
    let document = target.document();
    let asked = sites.asked(file, line);
    // Of two expansions written on one line, the last is the one worked out last.
    let found = asked.into_iter().rev().find(|asked| {
        let at = sites.target(asked.site);
        match (watched, asked.label) {
            (Watched::Output { node, pin }, Label::Output(held)) => {
                pin == held
                    && matches!(at, Some(Target::Node { document: of, graph, node: from })
                        if of == document && within == Some(graph) && from.number() == node)
            }
            (Watched::Variable(wanted), Label::Variable(held)) => {
                wanted == held && at.is_some_and(|at| at.document() == document)
            }
            _ => false,
        }
    });
    // What the game writes as text is nothing to compare with.
    let found = found?;
    Some((found.local, found.scalar?))
}

fn constant(scalar: Scalar, held: Local) -> Option<Constant> {
    let Local::Known(word) = held else {
        return None;
    };
    match scalar {
        Scalar::Integer => Some(Constant::Integer(word.cast_signed())),
        Scalar::Float => Float::new(f64::from_bits(word)).map(Constant::Float),
        Scalar::Boolean => Some(Constant::Boolean(word & 0xff != 0)),
    }
}

impl Studio {
    /// Show the lines the logpoints of the run wrote since the last look.
    pub(super) fn take_logged(&mut self) {
        let Ok(mut rules) = self.run.rules.lock() else {
            return;
        };
        let said: Vec<Said> = rules.said.drain(..).collect();
        let lost = std::mem::take(&mut rules.lost);
        drop(rules);
        let lost = (lost > 0).then(|| Line {
            level: Level::Note,
            text: [&lost.to_string(), " log lines were not shown"].concat(),
            target: None,
        });
        let lines: Vec<Line> = lost
            .into_iter()
            .chain(said.into_iter().map(|held| self.log_line(held)))
            .collect();
        for line in lines {
            self.run.live.push_back(line.clone());
            self.run.logged.push_back(line);
        }
        let over = self.run.logged.len().saturating_sub(KEPT);
        self.run.logged.drain(..over);
        self.keep_newest_lines();
    }

    fn log_line(&self, said: Said) -> Line {
        let title = self.point_title(said.target);
        let title = title.as_deref().map_or("Node", |held| held);
        let mut text = ["Log · ", title].concat();
        text = [&text, " · ", &said.text].concat();
        for (watched, value) in said.values {
            let name = self.watched_name(said.target, watched);
            let name = name.as_deref().map_or("a value", |held| held);
            let value = value.as_deref().map_or("unavailable", |held| held);
            text = [&text, " · ", name, " = ", value].concat();
        }
        Line {
            level: Level::Note,
            text,
            target: Some(said.target),
        }
    }
}

#[cfg(test)]
mod tests;
