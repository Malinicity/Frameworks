//! What names the user in a text that may leave this computer: the home folder
//! and the user name. The issue report and the copied diagnostics remove both
//! through this one place.

/// Stands for the name of the user.
const USER: &str = "$USER";

/// The home folder and the names of the user of this session.
pub(in crate::studio) struct Identity {
    home: Option<String>,
    names: Vec<String>,
}

impl Identity {
    /// What the environment says; an empty variable says nothing.
    pub(in crate::studio) fn of_session() -> Self {
        let set = |name: &str| std::env::var(name).ok().filter(|held| !held.is_empty());
        // Both name the user, and a session may set them apart.
        let mut names: Vec<String> = ["USER", "LOGNAME"].into_iter().filter_map(set).collect();
        names.dedup();
        Self {
            home: set("HOME"),
            names,
        }
    }

    #[cfg(test)]
    pub(in crate::studio) fn new(home: &str, name: &str) -> Self {
        Self {
            home: Some(home.to_owned()),
            names: vec![name.to_owned()],
        }
    }

    /// `text` with the home folder written as `~` and each name as `$USER`.
    pub(in crate::studio) fn removed_from(&self, text: &str) -> String {
        let mut out = match &self.home {
            Some(home) => without_folder(text, home),
            None => text.to_owned(),
        };
        for name in &self.names {
            out = without_name(&out, name);
        }
        out
    }
}

/// `text` with the user's home folder written as `~`, in any letter case: that
/// hides more than the file system would match, never less.
fn without_folder(text: &str, folder: &str) -> String {
    let folder = folder.trim_end_matches('/');
    // A home that is the root of the file system names nobody.
    if folder.is_empty() {
        return text.to_owned();
    }
    let (seen, wanted) = (text.to_ascii_lowercase(), folder.to_ascii_lowercase());
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for (at, found) in seen.match_indices(&wanted) {
        out.extend(text.get(from..at));
        out.push('~');
        from = at + found.len();
    }
    out.extend(text.get(from..));
    out
}

/// `text` without the name of the user where it stands as a word of its own,
/// in any letter case: a short name leaves the words that hold it whole.
fn without_name(text: &str, name: &str) -> String {
    let (seen, wanted) = (text.to_ascii_lowercase(), name.to_ascii_lowercase());
    let alone = |held: Option<char>| held.is_none_or(|held| !held.is_alphanumeric());
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for (at, found) in seen.match_indices(&wanted) {
        let end = at + found.len();
        let before = text.get(..at).and_then(|held| held.chars().next_back());
        let after = text.get(end..).and_then(|held| held.chars().next());
        if alone(before) && alone(after) {
            out.extend(text.get(from..at));
            out.push_str(USER);
            from = end;
        }
    }
    out.extend(text.get(from..));
    out
}

#[cfg(test)]
mod tests {
    use super::{Identity, without_name};

    #[test]
    fn a_name_is_removed_only_as_a_word() {
        assert_eq!(
            without_name("Ed edited /x/ED/y", "ed"),
            "$USER edited /x/$USER/y"
        );
        assert_eq!(
            without_name("cargo and Rust failed for a", "a"),
            "cargo and Rust failed for $USER"
        );
        assert_eq!(without_name("éd ed édé", "ed"), "éd $USER édé");
    }

    #[test]
    fn a_home_outside_ascii_is_removed() {
        let identity = Identity::new("/home/josé ñ/", "josé");
        assert_eq!(
            identity.removed_from("/home/josé ñ/juego/lib.rs of josé"),
            "~/juego/lib.rs of $USER"
        );
    }
}
