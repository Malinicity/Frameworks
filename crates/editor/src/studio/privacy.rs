//! What names the user in a text that may leave this computer: the home folder
//! and the user name. The issue report and the copied diagnostics remove both
//! through this one place.

/// Stands for the name of the user.
const USER: &str = "%USERNAME%";

/// The home folder and the name of the user of this session.
pub(in crate::studio) struct Identity {
    home: Option<String>,
    /// The home folder as the temporary folder spells it, which Windows may
    /// give with short names, as `C:\Users\CHRIST~1`.
    short_home: Option<String>,
    name: Option<String>,
}

impl Identity {
    /// What the environment says; an empty variable says nothing.
    pub(in crate::studio) fn of_session() -> Self {
        let set = |name: &str| std::env::var(name).ok().filter(|held| !held.is_empty());
        let home = set("USERPROFILE");
        let short_home = home
            .as_deref()
            .zip(set("TEMP").as_deref())
            .and_then(|(home, temporary)| home_above(temporary, home));
        Self {
            home,
            short_home,
            name: set("USERNAME"),
        }
    }

    #[cfg(test)]
    pub(in crate::studio) fn new(home: &str, name: &str) -> Self {
        Self {
            home: Some(home.to_owned()),
            short_home: None,
            name: Some(name.to_owned()),
        }
    }

    /// `text` with the home folder and the name each written as their variable.
    pub(in crate::studio) fn removed_from(&self, text: &str) -> String {
        let homes = self.home.iter().chain(&self.short_home);
        let out = homes.fold(text.to_owned(), |out, home| without_folder(&out, home));
        match &self.name {
            Some(name) => without_name(&out, name),
            None => out,
        }
    }
}

/// The folder of the user that `temporary` is in, spelled as it is there. It
/// counts only beside `home`: a temporary folder moved elsewhere names nobody.
fn home_above(temporary: &str, home: &str) -> Option<String> {
    let folded = |held: &str| held.to_ascii_lowercase().replace('/', "\\");
    let (seen, home) = (folded(temporary), folded(home));
    let held = seen.split_once(r"\appdata\")?.0;
    let beside = held.rsplit_once('\\')?.0 == home.rsplit_once('\\')?.0;
    let above = temporary.get(..held.len())?;
    (beside && held != home).then(|| above.to_owned())
}

/// `text` with the user's folder named by its variable, however it is written:
/// Windows takes either separator and any letter case.
fn without_folder(text: &str, folder: &str) -> String {
    let folded = |held: &str| held.to_ascii_lowercase().replace('/', "\\");
    let (seen, wanted) = (folded(text), folded(folder));
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for (at, found) in seen.match_indices(&wanted) {
        let end = at + found.len();
        if !text.get(end..).is_some_and(ends_a_name) {
            continue;
        }
        out.extend(text.get(from..at));
        out.push_str("%USERPROFILE%");
        from = end;
    }
    out.extend(text.get(from..));
    out
}

/// Whether a folder name may end where `rest` starts: `C:\Users\Ed` is not the
/// start of `C:\Users\Edward`.
fn ends_a_name(rest: &str) -> bool {
    let mut after = rest.chars();
    match after.next() {
        None => true,
        Some('.' | '-' | '_') => !after.next().is_some_and(char::is_alphanumeric),
        Some(next) => !next.is_alphanumeric(),
    }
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
            without_name("Ed edited C:/x/ED/y", "ed"),
            "%USERNAME% edited C:/x/%USERNAME%/y"
        );
        assert_eq!(without_name("éd ed édé", "ed"), "éd %USERNAME% édé");
    }

    #[test]
    fn a_home_that_starts_another_name_leaves_it_whole() {
        let identity = Identity::new(r"C:\Users\Ed", "Ed");
        assert_eq!(
            identity
                .removed_from(r"C:\Users\Edward\x C:\Users\Ed.old\y C:\Users\Ed\z C:\Users\Ed."),
            r"C:\Users\Edward\x C:\Users\%USERNAME%.old\y %USERPROFILE%\z %USERPROFILE%."
        );
    }

    #[test]
    fn a_home_spelled_short_by_the_temporary_folder_is_removed() {
        use super::home_above;

        let home = r"C:\Users\Christopher";
        let temporary = r"C:\Users\CHRIST~1\AppData\Local\Temp";
        let identity = Identity {
            short_home: home_above(temporary, home),
            ..Identity::new(home, "Christopher")
        };
        assert_eq!(
            identity.removed_from(r"C:\Users\CHRIST~1\AppData\Local\Temp\lib.rs"),
            r"%USERPROFILE%\AppData\Local\Temp\lib.rs"
        );
        assert_eq!(home_above(r"D:\Temp", home), None);
        assert_eq!(home_above(r"D:\AppData\Temp", home), None);
        assert_eq!(home_above(r"C:\Users\christopher\AppData\Temp", home), None);
    }

    #[test]
    fn a_home_outside_ascii_is_removed_with_the_name() {
        let identity = Identity::new(r"C:\Users\josé ñ", "josé");
        assert_eq!(
            identity.removed_from("C:/Users/josé ñ/juego/lib.rs of josé"),
            "%USERPROFILE%/juego/lib.rs of %USERNAME%"
        );
    }
}
