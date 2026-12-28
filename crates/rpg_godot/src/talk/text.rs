//! The words on screen: the segments of a line or an option in the language of the game,
//! with their variables filled in.

use super::DialogueRunner;
use dialogue_core::markup::{self, Piece};
use dialogue_core::{Segment, Value, VarId};
use godot::classes::TranslationServer;
use godot::prelude::*;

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
        let mut piece = |piece: Piece<'_>| {
            let text = match piece {
                Piece::Text(text) => text.to_owned(),
                Piece::Mark(Segment::Variable(var)) => self.variable_text(var),
                Piece::Mark(mark) => return cue(at, &mark),
            };
            at += text.chars().count();
            out.push_str(&text);
        };
        match translated(segments) {
            Some(words) => markup::pieces(&words).into_iter().for_each(piece),
            None => segments.iter().for_each(|segment| match *segment {
                Segment::Key(_) => {}
                Segment::Plain(text) => piece(Piece::Text(text)),
                mark => piece(Piece::Mark(mark)),
            }),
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

/// The words the project's translations give these segments for the current locale. A line
/// is asked by its key, or else by its template; `None` when no translation has it, so the
/// line is shown as it was written.
fn translated(segments: &[Segment]) -> Option<String> {
    let asked = match segments.first() {
        Some(Segment::Key(name)) => StringName::from(*name),
        _ => StringName::from(&markup::template(segments)),
    };
    let found = TranslationServer::singleton().translate(&asked);
    (!found.is_empty() && found != asked).then(|| found.to_string())
}
