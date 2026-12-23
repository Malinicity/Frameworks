//! The marks of the line on screen: all at once for a script, one at a time for
//! a graph, which cannot read a value of more than one type.

use super::DialogueRunner;
use crate::content::whole;
use dialogue_core::{Prompt, Segment};
use godot::prelude::*;

/// One mark: the characters of the line before it, what it asks and how much.
type Cue = (usize, &'static str, f64);

impl DialogueRunner {
    /// Gives `found` each pause, speed, effect or glossary mark of the line on screen.
    fn each_cue(&self, mut found: impl FnMut(Cue)) {
        let Some(Prompt::Line { text, .. }) = self.current_prompt() else {
            return;
        };
        self.walk(text, |at, mark| {
            let (kind, value) = match mark {
                Segment::Pause(seconds) => ("pause", f64::from(*seconds)),
                Segment::Speed(rate) => ("speed", f64::from(*rate)),
                Segment::Effect(number) => ("effect", f64::from(*number)),
                Segment::Glossary(number) => ("glossary", f64::from(*number)),
                _ => return,
            };
            found((at, kind, value));
        });
    }

    fn cue(&self, n: i64) -> Option<Cue> {
        let n = usize::try_from(n).ok()?;
        let (mut seen, mut held) = (0, None);
        self.each_cue(|cue| {
            if seen == n {
                held = Some(cue);
            }
            seen += 1;
        });
        held
    }
}

#[godot_api(secondary)]
impl DialogueRunner {
    /// What the line on screen asks of its presentation, in order: each pause, speed, effect or
    /// glossary mark as `{at, kind, value}`, where `at` counts the characters of `current_line`
    /// before it. Empty when the line has none or no line is shown.
    #[func]
    pub fn line_cues(&self) -> Array<VarDictionary> {
        let mut found = Array::new();
        self.each_cue(|(at, kind, value)| {
            let mut mark = VarDictionary::new();
            mark.set("at", whole(at));
            mark.set("kind", kind);
            mark.set("value", value);
            found.push(&mark);
        });
        found
    }

    /// How many marks the line on screen has.
    #[func]
    pub fn cue_count(&self) -> i64 {
        let mut count = 0;
        self.each_cue(|_| count += 1);
        count
    }

    /// The characters of `current_line` before mark `n`; -1 when there is none.
    #[func]
    pub fn cue_at(&self, n: i64) -> i64 {
        self.cue(n).map_or(-1, |(at, _, _)| whole(at))
    }

    /// `pause`, `speed`, `effect` or `glossary`; empty when there is no mark `n`.
    #[func]
    pub fn cue_kind(&self, n: i64) -> GString {
        GString::from(self.cue(n).map_or("", |(_, kind, _)| kind))
    }

    /// The seconds of a pause, the rate of a speed or the number of an effect or
    /// glossary mark; 0 when there is no mark `n`.
    #[func]
    pub fn cue_value(&self, n: i64) -> f64 {
        self.cue(n).map_or(0.0, |(_, _, value)| value)
    }
}
