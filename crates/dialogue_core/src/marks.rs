//! The marks a line carries between braces. The game reads them in the words of a
//! translator and the tooling in the document, so this file is both readings: it
//! imports nothing, and the tooling compiles it as it is.

/// Longest name of a line, in bytes.
pub const MAX_LINE_KEY: usize = 64;

/// What one mark says.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark<'a> {
    /// The name a translation is asked by.
    Key(&'a str),
    /// A variable of the conversation.
    Session(u8),
    /// A number the game keeps for good.
    Kept(u16),
    /// Seconds to wait.
    Pause(f32),
    /// Characters per second from here on.
    Speed(f32),
    /// An effect of the text, by the game's number.
    Effect(u16),
    /// A glossary entry, by the game's number.
    Glossary(u16),
}

/// Whether `name` can be the name of a line.
pub fn is_line_key(name: &str) -> bool {
    let part = |held: char| held.is_ascii_alphanumeric() || matches!(held, '_' | '.' | '-');
    !name.is_empty() && name.len() <= MAX_LINE_KEY && name.chars().all(part)
}

/// Whether `text` holds a key mark that names nothing, `{key}` with no name after it, which
/// would be shown to the player as words.
#[allow(
    dead_code,
    reason = "the tooling of a document asks it, the game does not"
)]
pub fn names_nothing(text: &str) -> bool {
    text.split('{').skip(1).any(|rest| {
        rest.split_once('}')
            .and_then(|(body, _)| body.strip_prefix("key"))
            .is_some_and(|name| name.trim().is_empty())
    })
}

/// The mark written `{body}`, if it is one. A document names a variable with one digit.
pub fn mark(body: &str) -> Option<Mark<'_>> {
    let digit = |text: &str| {
        let mut chars = text.chars();
        let found = chars.next()?.to_digit(10)?;
        chars.next().is_none().then_some(u8::try_from(found).ok()?)
    };
    if let Some(kept) = body.strip_prefix('#') {
        return digit(kept).map(|held| Mark::Kept(held.into()));
    }
    if let Some(held) = digit(body) {
        return Some(Mark::Session(held));
    }
    let (word, value) = body.split_once(' ')?;
    let value = value.trim();
    let seconds = || {
        let held: f32 = value.parse().ok()?;
        (held.is_finite() && held >= 0.0).then_some(held)
    };
    match word {
        "key" => is_line_key(value).then_some(Mark::Key(value)),
        "pause" => seconds().map(Mark::Pause),
        "speed" => seconds().map(Mark::Speed),
        "effect" => value.parse().ok().map(Mark::Effect),
        "glossary" => value.parse().ok().map(Mark::Glossary),
        _ => None,
    }
}

/// Write `mark` the one way it is written.
pub fn write(out: &mut String, mark: Mark<'_>) {
    let (before, value) = match mark {
        Mark::Key(name) => ("key ", name.to_string()),
        Mark::Session(number) => ("", number.to_string()),
        Mark::Kept(number) => ("#", number.to_string()),
        Mark::Pause(seconds) => ("pause ", seconds.to_string()),
        Mark::Speed(rate) => ("speed ", rate.to_string()),
        Mark::Effect(number) => ("effect ", number.to_string()),
        Mark::Glossary(number) => ("glossary ", number.to_string()),
    };
    out.push('{');
    out.push_str(before);
    out.push_str(&value);
    out.push('}');
}

/// The first mark at or after byte `at` that `takes` accepts, with the bytes where it
/// opens and ends. What is between braces and is not taken stays words.
pub fn find<'a>(
    text: &'a str,
    mut at: usize,
    takes: impl Fn(Mark<'a>) -> bool,
) -> Option<(usize, usize, Mark<'a>)> {
    while let Some(open) = text.get(at..).and_then(|rest| rest.find('{')) {
        let open = at + open;
        let found = text.get(open + 1..).and_then(|rest| {
            let close = rest.find('}')?;
            Some((mark(rest.get(..close)?)?, open + close + 2))
        });
        match found {
            Some((mark, end)) if takes(mark) => return Some((open, end, mark)),
            _ => at = open + 1,
        }
    }
    None
}
