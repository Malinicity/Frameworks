//! What the authoring environment is told in: the name of each part, what a
//! lack means to the author and the text that can be pasted elsewhere.

use builder::{CheckReport, Component, Finding, FindingKind};

/// The name a component has for the author.
pub(in crate::studio) const fn label(component: Component) -> &'static str {
    match component {
        Component::Rustup => "Rustup",
        Component::Rust => "Rust",
        Component::Cargo => "Cargo",
        Component::Linker => "C/C++ linker",
        Component::SystemLibraries => "C runtime development files",
        Component::Godot => "Godot",
        Component::Disk => "Disk space",
        Component::ExportTemplates => "Export templates",
        Component::Dependencies => "Dependencies",
    }
}

/// What a lack means to the author.
pub(in crate::studio) fn message(finding: &Finding) -> &'static str {
    use Component as C;
    use FindingKind as K;
    match (finding.component, finding.kind) {
        (C::Rustup | C::Rust | C::Cargo, K::Missing) => {
            "Rust is required to turn your graph into a native library."
        }
        (C::Rust | C::Cargo, K::Incompatible) => {
            "This graph requires Rust and Cargo 1.100.1 for Linux x86_64."
        }
        (C::Cargo, K::Unusable) => "Cargo cannot be used as it is configured.",
        (C::Linker, K::Missing) => {
            "The C compiler and linker are missing: install gcc with your package manager. Your graph has not been changed."
        }
        (C::Linker, K::Unusable | K::Incompatible) => {
            "The native linker could not build a test program."
        }
        (C::SystemLibraries, _) => {
            "The C runtime development files needed to link your game library are missing or incomplete: install glibc with your package manager."
        }
        (C::Godot, K::Missing | K::Incompatible | K::Unusable) => {
            "Select a Godot 4.8 stable editor executable."
        }
        (C::Dependencies, _) => "Required build dependencies are not available offline.",
        (C::Disk, K::InsufficientSpace) => "There is not enough free space for authoring.",
        (C::Disk, _) => "The free space for authoring could not be measured.",
        (C::ExportTemplates, _) => "Export templates for this Godot version are missing.",
        _ => "The native build failed. Your last working library is unchanged.",
    }
}

/// `text` without the credentials of any address in it.
fn without_credentials(text: &str) -> String {
    let mut parts = text.split("://");
    let mut out: String = parts.next().into_iter().collect();
    for part in parts {
        out.push_str("://");
        let ends = |held: char| held.is_whitespace() || "/`'\"".contains(held);
        let authority = part.split(ends).next();
        match authority.and_then(|held| held.rsplit_once('@')) {
            Some((secret, _)) => {
                out.push_str("***");
                out.extend(part.get(secret.len()..));
            }
            None => out.push_str(part),
        }
    }
    out
}

/// `text` with the user's home folder written as `~`, in any letter case: that
/// hides more than the file system would match, never less.
pub(in crate::studio) fn without_folder(text: &str, folder: &str) -> String {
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

/// A report as text to paste elsewhere, without the user's folder or any
/// credential in it.
pub(in crate::studio) fn diagnostics(report: &CheckReport, user: Option<&str>) -> String {
    let mut text = String::from("Frameworks authoring environment\n");
    for (component, version) in &report.versions {
        text.extend([label(*component), ": ", version, "\n"]);
    }
    for finding in report.findings.iter().chain(&report.warnings) {
        text.extend([
            label(finding.component),
            " · ",
            message(finding),
            "\n  ",
            &finding.detail,
            "\n",
        ]);
    }
    let text = without_credentials(&text);
    match user.filter(|user| !user.is_empty()) {
        Some(user) => without_folder(&text, user),
        None => text,
    }
}
