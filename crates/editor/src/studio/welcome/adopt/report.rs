//! `FRAMEWORKS_MIGRATION.md`: the confirmed plan written down. It is history,
//! never read back, and it holds no source and no path outside the project.

use super::plan::{DOCUMENT, Options, Plan};

/// What stands for a text that names a place outside the project.
const OUTSIDE: &str = "(a path outside the project)";
const STEPS: &str = "
## Manual steps

1. Port the behaviour of the scripts to Rust or to AOT graphs.
2. Link the classes in the scenes.
3. Resolve the autoloads and the dependencies.
4. Remove the references that are not compatible.
5. Import or open the project again to repeat the admission.
";

/// Whether some word of `text` is an absolute path of this machine.
fn leaves(text: &str) -> bool {
    let mut before = [' ', ' '];
    let mut after = text.chars();
    while let Some(held) = after.next() {
        let [second, first] = before;
        let drive = held == ':'
            && first.is_ascii_alphabetic()
            && !second.is_alphanumeric()
            && after
                .clone()
                .next()
                .is_some_and(|next| "/\\".contains(next));
        let rooted = "/\\".contains(held) && (first.is_whitespace() || "\"'(=".contains(first));
        if drive || rooted {
            return true;
        }
        before = [first, held];
    }
    false
}

/// `text` as it can stand in a list item or a table cell: relative, on one
/// line, and read as text rather than as Markdown or HTML.
pub(super) fn escaped(text: &str) -> String {
    let relative = text.replace("res://", "");
    if leaves(&relative) {
        return String::from(OUTSIDE);
    }
    let mut out = String::with_capacity(relative.len());
    for held in relative.chars() {
        match held {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\\' | '`' | '*' | '_' | '[' | ']' | '#' | '|' | '~' | '!' => {
                out.push('\\');
                out.push(held);
            }
            held if held.is_control() || matches!(held, '\u{2028}' | '\u{2029}') => out.push(' '),
            held => out.push(held),
        }
    }
    out
}

fn line(out: &mut String, parts: &[&str]) {
    for part in parts {
        out.push_str(part);
    }
    out.push('\n');
}

/// The report of `plan` as `options` confirm it.
pub(super) fn markdown(plan: &Plan, options: Options) -> Vec<u8> {
    let mut out = String::from(
        "# Frameworks migration report\n\nA record of the adoption of this project. Frameworks does not read it, and it decides nothing about what runs.\n\n",
    );
    for held in plan.header() {
        line(&mut out, &["- ", &escaped(held)]);
    }
    let entry = if options.workspace {
        DOCUMENT
    } else {
        "No visual documents"
    };
    line(&mut out, &["- Project file: ", &escaped(plan.manifest())]);
    line(&mut out, &["- Startup document: ", entry]);
    for warning in plan.warnings() {
        line(&mut out, &["- ", &escaped(warning)]);
    }

    out.push_str("\n## Classes created\n\n");
    let skeletons = options.workspace && options.skeletons;
    let made = plan.classes().iter().filter(|_| skeletons);
    for class in made {
        let uses = class.uses.to_string();
        line(
            &mut out,
            &[
                "- ",
                &escaped(&class.name),
                " extends ",
                &escaped(&class.base),
                ", for ",
                &escaped(&class.script),
                " (uses: ",
                &uses,
                ")",
            ],
        );
    }
    if !skeletons || plan.classes().is_empty() {
        line(&mut out, &["None."]);
    }

    let mut section = "";
    for row in plan.rows() {
        if row.section != section {
            section = row.section;
            line(&mut out, &["\n## ", section, "\n"]);
        }
        let mut item = ["- ", &escaped(&row.title)].concat();
        if !row.detail.is_empty() {
            item.push_str(" — ");
            item.push_str(&escaped(&row.detail));
        }
        if let Some(status) = row.status(options) {
            item.push_str(" — ");
            item.push_str(&escaped(status));
        }
        line(&mut out, &[&item]);
    }

    out.push_str("\n## Omitted\n\n");
    out.push_str("- Original scenes, scripts and project settings were not changed.\n");
    out.push_str("- Skeletons hold no migrated behaviour and are attached to no scene.\n");
    if !skeletons {
        out.push_str("- No class skeletons were generated.\n");
    }
    out.push_str(STEPS);
    out.into_bytes()
}
