//! The draft of a report of an issue: a local file that its author reads and
//! sends wherever they choose. It names no user, no home folder and no address.

use crate::studio::Studio;
use crate::studio::privacy::Identity;

/// Stands for an address that was in the text.
const ADDRESS: &str = "<address>";

/// `text` with every address replaced, with whatever it carried.
fn without_addresses(text: &str) -> String {
    let ends = |held: char| held.is_whitespace() || "`'\"()<>".contains(held);
    let mut out = String::with_capacity(text.len());
    for part in text.split_inclusive(ends) {
        let word = part.trim_end_matches(ends);
        if word.contains("://") {
            out.push_str(ADDRESS);
            out.extend(part.get(word.len()..));
        } else {
            out.push_str(part);
        }
    }
    out
}

/// What may leave this computer of `text`.
fn private(text: &str) -> String {
    Identity::of_session().removed_from(&without_addresses(text))
}

impl Studio {
    pub(super) fn issue_report(&self) -> String {
        let mut text = String::from(
            "# Frameworks issue report\n\n## What happened\n\n\n## Steps to reproduce\n\n\n\
             ## Environment\n\n",
        );
        let mut line = |parts: &[&str]| {
            text.push_str("- ");
            text.extend(parts.iter().copied());
            text.push('\n');
        };
        line(&["Frameworks ", env!("CARGO_PKG_VERSION")]);
        line(&[
            "System: ",
            std::env::consts::OS,
            " ",
            std::env::consts::ARCH,
        ]);
        line(&[self.build.profile_text()]);
        match crate::studio::run::project::engine(self.prefs.engine.as_deref()) {
            Ok(engine) => {
                let name = engine.file_name().map(|name| name.to_string_lossy());
                // A path with no file name is said as it is.
                let name = name.as_deref().map_or("not a file", |name| name);
                line(&["Godot: ", name]);
            }
            Err(why) => line(&["Godot: ", why]),
        }
        for (name, held) in builder::tools_in_use().into_iter().flatten() {
            line(&[name, ": ", &held]);
        }
        text.push_str("\n## Diagnostics\n\n");
        for finding in self.declarations.findings() {
            text.extend([
                "- ",
                finding.code.id(),
                " ",
                finding.code.severity().label(),
                ": ",
                finding.code.message(),
                "\n",
            ]);
        }
        text.push_str("\n## Output\n\n```text\n");
        for held in &self.build.lines {
            text.extend([held.text.as_str(), "\n"]);
        }
        text.extend(["```\n\n## Status\n\n", self.status, "\n"]);
        private(&text)
    }
}

#[cfg(test)]
mod tests {
    use super::without_addresses;

    #[test]
    fn an_address_is_removed_whole() {
        assert_eq!(
            without_addresses("see 'https://a:b@host/x' now"),
            "see '<address>' now"
        );
    }
}
