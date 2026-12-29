//! The text of files that is only looked through: where it names what is gone.

/// Whether `name` stands as a whole word in `line`.
fn says(line: &str, name: &str) -> bool {
    let is_part = |held: Option<char>| held.is_some_and(|c| c.is_alphanumeric() || c == '_');
    line.match_indices(name).any(|(at, _)| {
        let (before, rest) = line.split_at(at);
        let after = rest.get(name.len()..).map_or("", |held| held);
        !is_part(before.chars().next_back()) && !is_part(after.chars().next())
    })
}

/// The lines of `text` that name something gone.
pub(in crate::project) fn mentions(file: &str, text: &str, names: &[&str], out: &mut Vec<String>) {
    for (at, line) in text.lines().enumerate() {
        let named = names.iter().find(|name| says(line, name));
        if let Some(name) = named {
            out.push([file, ":", &(at + 1).to_string(), ": ", name].concat());
        }
    }
}
