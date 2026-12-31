//! The locals a body declares ahead of its lines, and what ends the body.
//!
//! Every local is declared in the scope of the function: the debugger does not
//! read one declared by the line that first writes it, in a scope of its own.
//! Where the body itself writes one first, the lint `needless_late_init`, which
//! a game crate is linted with, asks for exactly that, so such a write is made
//! in a block. A `return` in the last place of a body is `needless_return`.

use super::writer::Writer;

/// The locals declared and named by no line yet, and the depth of their body.
#[derive(Default)]
pub(super) struct Late {
    waiting: Vec<String>,
    depth: usize,
}

impl Late {
    /// What the line `text`, at `depth`, is written as, when not as it is.
    pub(super) fn line(&mut self, text: &str, depth: usize) -> Option<String> {
        let mut block = false;
        let at_body = depth == self.depth;
        self.waiting.retain(|name| {
            let part = |held: char| !held.is_ascii_alphanumeric() && held != '_';
            if !text.split(part).any(|word| word == name) {
                return true;
            }
            let written = text.strip_prefix(name.as_str());
            block |= at_body && written.is_some_and(|rest| rest.starts_with(" = "));
            false
        });
        (block && text.ends_with(';')).then(|| ["{ ", text, " }"].concat())
    }
}

impl Writer {
    /// Declare `name`, a local of the body written from here.
    pub fn declare(&mut self, keyword: &str, name: String, ty: &str) {
        self.line(&[keyword, &name, ": ", ty, ";"].concat());
        let depth = self.depth();
        let late = self.late();
        late.depth = depth;
        late.waiting.push(name);
    }

    /// The body is written: its locals are no other body's.
    pub fn declared_all(&mut self) {
        self.late().waiting.clear();
    }
}

/// What a `return` that gives `value` is written as: in the last place of the
/// body it is what the body ends with.
pub(super) fn gives(value: &str, last: bool) -> String {
    if last {
        String::from(value)
    } else {
        ["return ", value, ";"].concat()
    }
}
