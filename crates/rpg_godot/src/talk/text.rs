//! The words on screen: the segments of a line or an option with their variables filled in.

use super::DialogueRunner;
use dialogue_core::{Segment, Value, VarId};
use godot::prelude::GString;

impl DialogueRunner {
    /// The text of a line or an option, with the variables it names filled in.
    pub(super) fn text_of(&self, segments: &[Segment]) -> GString {
        self.walk(segments, |_, _| {})
    }

    /// The text of the segments; `cue` hears each mark with the number of characters before it.
    pub(super) fn walk(
        &self,
        segments: &[Segment],
        mut cue: impl FnMut(usize, &Segment),
    ) -> GString {
        let mut out = String::new();
        let mut at = 0;
        for segment in segments {
            let text = match segment {
                Segment::Plain(text) => (*text).to_owned(),
                Segment::Variable(var) => self.variable_text(*var),
                mark => {
                    cue(at, mark);
                    continue;
                }
            };
            at += text.chars().count();
            out.push_str(&text);
        }
        GString::from(&out)
    }

    fn variable_text(&self, var: VarId) -> String {
        let (Some(session), Some(memory)) = (self.session.as_ref(), self.memory.as_ref()) else {
            return String::new();
        };
        match (var, session.get(memory, var)) {
            (VarId::Session(number), Ok(Value::Text(_))) => {
                session.text(number).map_or_else(String::new, str::to_owned)
            }
            (_, Ok(Value::Int(number))) => number.to_string(),
            (_, Ok(Value::Bool(flag))) => flag.to_string(),
            (_, Ok(Value::Float(number))) => number.to_string(),
            _ => String::new(),
        }
    }
}
