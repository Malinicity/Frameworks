//! The parts of a dictionary or an array of the engine's text, as written.

/// The pieces of `inner` between the commas outside every text and bracket,
/// trimmed; an empty last one is none.
pub(super) fn parts(inner: &str) -> Vec<&str> {
    let (mut found, mut from) = (Vec::new(), 0);
    let (mut depth, mut open, mut escaped) = (0_usize, false, false);
    for (at, letter) in inner.char_indices() {
        match letter {
            _ if escaped => escaped = false,
            '\\' if open => escaped = true,
            '"' => open = !open,
            _ if open => {}
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                found.push(inner.get(from..at).map_or("", str::trim));
                from = at + 1;
            }
            _ => {}
        }
    }
    let last = inner.get(from..).map_or("", str::trim);
    if !last.is_empty() {
        found.push(last);
    }
    found
}

/// What stands between `open` and `close`.
pub(super) fn inside(value: &str, open: char, close: char) -> Option<&str> {
    value.trim().strip_prefix(open)?.strip_suffix(close)
}
