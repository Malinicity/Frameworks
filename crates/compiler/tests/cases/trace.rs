//! What a Debug build records of waits and costs, how a Release build carries
//! none of it, and how the map links a wait to what continues it.

use super::corpus;
use super::support::*;
use compiler::{Generated, Input, Origin, compile};

const DEBUG_ONLY: &str = "#[cfg(debug_assertions)]";

fn generated() -> Made<Generated> {
    let authoring = corpus::document()?;
    Ok(compile(&Input::capture(&authoring, |_| None)?)?)
}

fn text<'g>(generated: &'g Generated, path: &str) -> Made<&'g str> {
    let found = generated.files.iter().find(|file| file.path == path);
    Ok(found.map(|file| file.text.as_str()).ok_or("no such file")?)
}

/// How many bytes of `rest` the item, statement or field takes that begins it.
fn item(rest: &str) -> usize {
    let block = rest.trim_start().starts_with("impl");
    let mut depth = 0usize;
    for (at, held) in rest.char_indices() {
        match held {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    // A block that is the value of a statement ends with it.
                    let after = rest.get(at + 1..).map_or("", str::trim_start);
                    if !after.starts_with(';') {
                        return at + 1;
                    }
                }
            }
            ';' | ',' if depth == 0 && !block => return at + 1,
            _ => {}
        }
    }
    rest.len()
}

/// The text a build without debug assertions compiles.
fn release(mut text: &str) -> String {
    let mut out = String::new();
    while let Some((before, after)) = text.split_once(DEBUG_ONLY) {
        out.push_str(before);
        text = after.get(item(after)..).map_or("", |rest| rest);
    }
    out.push_str(text);
    out
}

#[test]
fn a_release_build_has_no_call_no_table_and_no_module_of_the_trace() -> Outcome {
    let generated = generated()?;
    let lib = text(&generated, "src/lib.rs")?;
    assert!(lib.contains("mod trace;"), "{lib}");
    assert!(!release(lib).contains("mod trace"), "{lib}");
    // The module is compiled for no other profile, so nothing may name it
    // once what only Debug compiles is taken away.
    let mut named = 0;
    for file in &generated.files {
        // The other module of a Debug build alone, which names this one.
        let debug_only = ["src/trace.rs", "src/shows.rs"];
        if debug_only.contains(&file.path.as_str()) || !file.path.ends_with(".rs") {
            continue;
        }
        named += file.text.matches("trace::").count();
        let kept = release(&file.text);
        for gone in [
            "trace::",
            "PASSED",
            "WAITED",
            "PROFILE",
            "shows::",
            "_gone",
            "heap::",
            "mod heap",
            "GlobalAlloc",
            "#[global_allocator]",
        ] {
            assert!(!kept.contains(gone), "{gone} in {}:\n{kept}", file.path);
        }
    }
    assert!(named > 10, "nothing is traced: {named}");
    Ok(())
}

#[test]
fn each_function_is_timed_and_the_tables_have_a_place_for_it_and_each_site() -> Outcome {
    let generated = generated()?;
    let functions = text(&generated, "src/functions.rs")?;
    let bodies = functions.matches("\npub fn ").count();
    assert_eq!(functions.matches("crate::trace::enter(").count(), bodies);
    let trace = text(&generated, "src/trace.rs")?;
    let sizes = [
        [
            "pub const SITES: usize = ",
            &generated.map.sites.len().to_string(),
            ";",
        ]
        .concat(),
        ["pub const FUNCTIONS: usize = ", &bodies.to_string(), ";"].concat(),
    ];
    for size in sizes {
        assert!(trace.contains(&size), "{size}");
    }
    Ok(())
}

/// Each use of a macro writes its waits again, and each writing is linked.
#[test]
fn a_wait_inside_a_use_of_a_macro_is_linked_at_any_nesting() -> Outcome {
    let generated = super::napping::program()?;
    let functions = text(&generated, "src/functions.rs")?;
    let armed = functions.matches(".arm(").count();
    assert!(armed >= 4, "{functions}");
    assert_eq!(generated.continuations().len(), armed, "{functions}");
    Ok(())
}

#[test]
fn each_wait_is_linked_to_the_first_line_of_what_continues_it() -> Outcome {
    let generated = generated()?;
    let functions = text(&generated, "src/functions.rs")?;
    let lines: Vec<&str> = functions.lines().collect();
    let line = |number: u32| {
        let at = usize::try_from(number).ok()?.checked_sub(1)?;
        lines.get(at).copied()
    };
    let linked = generated.continuations();
    assert!(!linked.is_empty(), "no wait is linked");
    for held in &linked {
        assert!(held.wait.stop && held.resume.stop);
        // The continuation reaches from its first line to its last.
        assert_eq!(held.end.file, held.resume.file);
        assert!(held.end.line >= held.resume.line);
        let origin = generated.map.sites.get(held.wait.site);
        assert!(matches!(origin, Some(Origin::Node { .. })), "{origin:?}");
        let armed = line(held.wait.line).ok_or("no wait line")?;
        assert!(armed.contains(".arm"), "{armed}");
        // What continues is the first line of a continuation, a function of
        // its own: a wait in a loop continues where it already was.
        let resume = usize::try_from(held.resume.line)?;
        let mut before = lines.iter().take(resume).rev();
        let head = before.find(|held| held.starts_with("pub fn "));
        let head = head.ok_or("a line of no function")?;
        assert!(head.contains("_r"), "{head}");
        let before = line(held.resume.line - 1).ok_or("no line before")?;
        assert!(!before.contains("crate::trace::passed("), "{before}");
    }
    Ok(())
}
