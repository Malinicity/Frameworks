//! What the authoring environment is told in: the name of each part, what a
//! lack means to the author and the text that can be pasted elsewhere.

use builder::{CheckReport, Component, Finding, FindingKind};

/// The name a component has for the author.
pub(in crate::studio) const fn label(component: Component) -> &'static str {
    match component {
        Component::Rustup => "Rustup",
        Component::Rust => "Rust",
        Component::Cargo => "Cargo",
        Component::Msvc => "C++ build tools",
        Component::Sdk => "Windows SDK",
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
            "This graph requires Rust and Cargo 1.100.1 for Windows x64."
        }
        (C::Cargo, K::Unusable) => "Cargo cannot be used as it is configured.",
        (C::Msvc, K::Missing) => {
            "Windows native build tools are missing. Your graph has not been changed."
        }
        (C::Msvc, K::Unusable | K::Incompatible) => {
            "The native linker could not build a test program."
        }
        (C::Sdk, _) => "The Windows SDK needed to link your game library is missing or incomplete.",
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

/// `text` with the user's folder named by its variable, however it is written:
/// Windows takes either separator and any letter case.
pub(in crate::studio) fn without_folder(text: &str, folder: &str) -> String {
    let folded = |held: &str| held.to_ascii_lowercase().replace('/', "\\");
    let (seen, wanted) = (folded(text), folded(folder));
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for (at, found) in seen.match_indices(&wanted) {
        out.extend(text.get(from..at));
        out.push_str("%USERPROFILE%");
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
