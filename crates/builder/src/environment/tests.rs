//! What the tools say and what the disk holds, read without running anything.

use super::check::{kept, lacking_templates, room};
use super::config::{changes_the_build, conflicting, home};
use super::disk::free;
use super::msvc::{
    Vars, batch, installations, launcher, libraries, microsoft_linker, scripted, variables,
};
use super::toolchain::{listed, pinned};
use super::tools::Tools;
use super::{CheckReport, Component, Finding, FindingKind, Purpose, Refusal, system};
use crate::run::{Failure, capture};
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

type Outcome = Result<(), Box<dyn std::error::Error>>;

#[test]
fn the_pinned_release_for_this_host_is_the_only_one_taken() {
    let told = |release: &str, host: &str| {
        ["rustc x\nrelease: ", release, "\nhost: ", host, "\n"].concat()
    };
    let host = "x86_64-pc-windows-msvc";
    assert_eq!(pinned(&told("1.100.1", host)), Ok(()));
    for (release, host) in [
        ("1.100.0", host),
        ("1.101.0-nightly", host),
        ("1.100.1", "x86_64-pc-windows-gnu"),
    ] {
        let taken = pinned(&told(release, host));
        assert_eq!(taken, Err(FindingKind::Incompatible), "{release} {host}");
    }
    assert_eq!(pinned("not a compiler"), Err(FindingKind::Unusable));
}

#[test]
fn a_toolchain_is_listed_only_by_its_whole_name() {
    let held = "stable-x86_64-pc-windows-msvc (default)\n\
        1.100.1-x86_64-pc-windows-msvc (active)\n";
    assert!(listed(held));
    for other in [
        "1.100.10-x86_64-pc-windows-msvc\n",
        "1.100.1-x86_64-pc-windows-gnu\n",
        "stable-x86_64-pc-windows-msvc (default)\n",
        "no installed toolchains\n",
    ] {
        assert!(!listed(other), "{other}");
    }
}

#[test]
fn installations_are_tried_newest_first_and_then_by_path() {
    let entry = |path: &str, version: &str| {
        [
            r#"{"installationPath":"C:\\"#,
            path,
            r#"","installationVersion":""#,
            version,
            r#""}"#,
        ]
        .concat()
    };
    let told = [
        "[",
        &entry("C", "17.9.1"),
        ",",
        &entry("A", "17.14.36717.8"),
        ",{\"installationVersion\":\"18.0\"},",
        &entry("B", "17.9.1"),
        "]",
    ]
    .concat();
    let paths: Option<Vec<PathBuf>> = installations(&told);
    let expected = ["C:\\A", "C:\\B", "C:\\C"].map(PathBuf::from).to_vec();
    assert_eq!(paths, Some(expected));
    assert_eq!(installations("[]"), Some(Vec::new()));
    assert_eq!(installations("[{"), None);
}

#[test]
fn a_path_the_shell_would_rewrite_is_never_put_in_a_command() {
    let held = batch(Path::new("C:\\Program Files\\Visual Studio\\Común"));
    assert!(
        held.as_deref()
            .is_some_and(|text| text.ends_with("Común\\VC\\Auxiliary\\Build\\vcvars64.bat")),
        "{held:?}"
    );
    for refused in [
        "C:\\a%b", "C:\\a\"b", "C:\\a&b", "C:\\a^b", "C:\\a!b", "C:\\a\nb",
    ] {
        assert_eq!(batch(Path::new(refused)), None, "{refused:?}");
    }
}

#[test]
fn only_the_needed_variables_of_a_developer_prompt_are_kept() {
    let text = "=C:=C:\\x\r\nPath=a;b\r\nAPI_TOKEN=abc\r\nINCLUDE=i=j\r\nWindowsSdkDir=k\\\r\n";
    let told: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let held = variables(&told);
    assert_eq!(held.get("PATH"), Some(OsStr::new("a;b")));
    assert_eq!(held.get("include"), Some(OsStr::new("i=j")));
    assert_eq!(held.get("WindowsSdkDir"), Some(OsStr::new("k\\")));
    assert_eq!(held.get("API_TOKEN"), None);
    assert_eq!(held.iter().count(), 3);
}

/// A toolset and a kit holding only the files a link asks for.
fn kit(name: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/builder-unit-kit")
        .join(name);
    match fs::remove_dir_all(&root) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    for file in [
        "msvc/lib/x64/msvcrt.lib",
        "msvc/lib/x64/vcruntime.lib",
        "kit/lib/10.0.1.0/ucrt/x64/ucrt.lib",
        "kit/lib/10.0.1.0/um/x64/kernel32.lib",
        "kit/lib/10.0.1.0/um/x64/ntdll.lib",
        "kit/lib/10.0.1.0/um/x64/userenv.lib",
        "kit/lib/10.0.1.0/um/x64/ws2_32.lib",
        "kit/lib/10.0.1.0/um/x64/dbghelp.lib",
        "kit/lib/10.0.1.0/um/x64/synchronization.lib",
        "kit/include/10.0.1.0/um/Windows.h",
        "kit/include/10.0.1.0/ucrt/stdio.h",
    ] {
        let path = root.join(file);
        fs::create_dir_all(path.parent().ok_or("no parent")?)?;
        fs::write(path, file)?;
    }
    Ok(root)
}

fn prompt(root: &Path, um: &str) -> Vars {
    let joined = |held: &[&str]| -> String {
        let paths: Vec<String> = held
            .iter()
            .map(|part| root.join(part).display().to_string())
            .collect();
        paths.join(";")
    };
    let um = ["kit/lib/", um, "/um/x64"].concat();
    let lib = joined(&["msvc/lib/x64", "kit/lib/10.0.1.0/ucrt/x64", &um]);
    let include = joined(&["kit/include/10.0.1.0/um", "kit/include/10.0.1.0/ucrt"]);
    let mut vars = Vars::default();
    vars.set("LIB", lib);
    vars.set("INCLUDE", include);
    vars
}

#[test]
fn an_incomplete_kit_says_what_it_lacks_and_versions_are_not_mixed() -> Outcome {
    let root = kit("whole")?;
    let held = libraries(&prompt(&root, "10.0.1.0")).map_err(|found| found.detail)?;
    assert_eq!(held.version, "10.0.1.0");
    assert_eq!(held.files.len(), 9);

    let lacking = |name: &str,
                   file: &str|
     -> Result<(Component, FindingKind, String), Box<dyn std::error::Error>> {
        let root = kit(name)?;
        fs::remove_file(root.join(file))?;
        let found = libraries(&prompt(&root, "10.0.1.0")).err().ok_or("taken")?;
        Ok((found.component, found.kind, found.detail))
    };
    let (component, kind, detail) = lacking("um", "kit/lib/10.0.1.0/um/x64/kernel32.lib")?;
    assert_eq!((component, kind), (Component::Sdk, FindingKind::Missing));
    assert!(detail.contains("kernel32.lib"), "{detail}");
    let (component, _, detail) = lacking("crt", "msvc/lib/x64/msvcrt.lib")?;
    assert_eq!(component, Component::Msvc);
    assert!(detail.contains("msvcrt.lib"), "{detail}");

    let root = kit("mixed")?;
    let other = root.join("kit/lib/10.0.2.0/um/x64");
    fs::create_dir_all(&other)?;
    fs::write(other.join("kernel32.lib"), "other")?;
    let found = libraries(&prompt(&root, "10.0.2.0")).err().ok_or("mixed")?;
    assert_eq!(found.kind, FindingKind::Incompatible);
    Ok(())
}

#[test]
fn a_linker_that_is_not_microsofts_is_refused() {
    assert!(microsoft_linker(
        "Microsoft (R) Incremental Linker Version 14.44.35222.0\r\nCopyright (C) Microsoft"
    ));
    assert!(!microsoft_linker("GNU ld (GNU Binutils) 2.40"));
    assert!(!microsoft_linker("LLD 19.1.0"));
}

#[test]
fn only_configuration_that_cannot_change_the_library_is_inherited() {
    for harmless in [
        "[alias]\nxtask = \"run --locked -p xtask --\"\n",
        "[alias]\nb = [\n  \"build\",\n  \"[env]\",\n]\n[term]\ncolor = 'never' # [env]\n",
        "[build]\njobs = 4\ntarget-dir = \"t\"\n[net]\noffline = true\n",
        "# [env]\n\n[http]\ndebug = false\n",
    ] {
        assert_eq!(changes_the_build(harmless), Ok(None), "{harmless}");
    }
    for (held, named) in [
        (
            "[build]\nrustc-wrapper = \"sccache\"\n",
            "build.rustc-wrapper",
        ),
        (
            "build.rustflags = [\"-Ctarget-cpu=native\"]\n",
            "build.rustflags",
        ),
        ("build = { rustc = \"x\" }\n", "build.rustc"),
        (
            "[target.'cfg(windows)']\nlinker = \"lld-link\"\n",
            "target.cfg(windows).linker",
        ),
        ("[env]\nLIB = \"x\"\n", "env.LIB"),
        (
            "[source.crates-io]\nreplace-with = \"x\"\n",
            "source.crates-io.replace-with",
        ),
        ("include = [\"a.toml\"]\n", "include"),
        ("paths = [\"x\"]\n", "paths"),
        ("[profile.dev]\nopt-level = 1\n", "profile.dev.opt-level"),
    ] {
        let found = changes_the_build(held);
        assert_eq!(found, Ok(Some(String::from(named))), "{held}");
    }
}

#[test]
fn a_configuration_that_is_not_toml_says_where_it_stops_being_it() {
    let found = changes_the_build("[alias]\nx = \n");
    let told = matches!(&found, Err(cause) if cause.contains("line 2"));
    assert!(told, "{found:?}");
}

#[test]
fn a_relative_cargo_home_is_one_folder_for_the_check_and_for_every_build() {
    let base = Path::new("C:\\work");
    let user = || Some("C:\\Users\\x".into());
    let of = |told: &str| home(base, Some(told.into()), user());
    assert_eq!(of("held"), Some(PathBuf::from("C:\\work\\held")));
    assert_eq!(of("D:\\cargo"), Some(PathBuf::from("D:\\cargo")));
    // Cargo takes an empty variable as none.
    let own = Some(PathBuf::from("C:\\Users\\x\\.cargo"));
    assert_eq!(of(""), own);
    assert_eq!(home(base, None, user()), own);
}

#[test]
fn a_configuration_is_read_the_way_cargo_reads_toml() {
    for harmless in [
        "[build]\n\"j\\u006fbs\" = 4\n",
        "\u{feff}[term]\ncolor = 'never'\n",
        "build = { jobs = 4 }\n",
    ] {
        assert_eq!(changes_the_build(harmless), Ok(None), "{harmless}");
    }
    let escaped = "\"\\u0062uild\".rustflags = []\n";
    assert_eq!(
        changes_the_build(escaped),
        Ok(Some(String::from("build.rustflags")))
    );
}

#[test]
fn variables_that_would_replace_a_validated_tool_are_left_out_of_the_child() {
    let left_out = conflicting;
    for name in [
        "RUSTC",
        "RUSTC_WRAPPER",
        "RUSTC_WORKSPACE_WRAPPER",
        "CARGO_BUILD_RUSTC",
        "CARGO_BUILD_RUSTC_WRAPPER",
        "CARGO_BUILD_TARGET",
        "CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER",
        "CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUNNER",
        "LINK",
        "_LINK_",
        "CL",
        "_CL_",
    ] {
        assert!(left_out(name), "{name}");
    }
    // No compiler flag and no profile setting is inherited, whatever it says.
    for name in [
        "RUSTFLAGS",
        "CARGO_ENCODED_RUSTFLAGS",
        "CARGO_BUILD_RUSTFLAGS",
        "CARGO_PROFILE_DEV_DEBUG",
        "CARGO_PROFILE_RELEASE_OPT_LEVEL",
    ] {
        assert!(left_out(name), "{name}");
    }
    // Where and how fast to build stays the user's.
    for name in [
        "CARGO_BUILD_JOBS",
        "CARGO_BUILD_INCREMENTAL",
        "CARGO_BUILD_TARGET_DIR",
        "CARGO_TARGET_DIR",
        "PATH",
    ] {
        assert!(!left_out(name), "{name}");
    }
}

#[test]
fn the_volume_table_gives_the_free_space_of_a_path() {
    let told = "C\t1000\r\nD\t5\r\nHKLM\t\r\n";
    assert_eq!(free(told, Path::new("D:\\work")), Some(5));
    assert_eq!(free(told, Path::new("\\\\?\\c:\\work")), Some(1000));
    assert_eq!(free(told, Path::new("E:\\")), None);
    assert_eq!(free(told, Path::new("relative")), None);
}

#[test]
fn the_free_space_of_the_store_is_shown_and_warned_about_only_when_short() {
    let mut report = CheckReport::default();
    let root = Path::new("C:\\frameworks\\build");
    room(root, "C\t107374182400\r\nD\t107374182400\r\n", &mut report);
    let shown = (Component::Disk, String::from("100 GiB free"));
    assert_eq!(report.versions, [shown]);
    assert!(report.warnings.is_empty());

    let mut report = CheckReport::default();
    room(root, "C\t1073741824\r\nD\t1073741824\r\n", &mut report);
    assert_eq!(report.versions.len(), 1);
    let short = |held: &Finding| held.kind == FindingKind::InsufficientSpace;
    assert!(report.warnings.iter().any(short), "{:?}", report.warnings);
    assert!(report.ready(), "a warning blocked the build");
}

#[test]
fn an_environment_script_that_fails_is_a_lack_of_the_build_tools() {
    let Ok(system) = system() else {
        return;
    };
    let script = "C:\\no-such-folder\\vcvars64.bat";
    // The interpreter looks in its own folder first for the programs a script
    // names, so it never starts in the folder the editor was opened from.
    let started = launcher(&system, script);
    assert_eq!(started.get_current_dir(), Some(system.as_path()));
    let outcome = scripted(&system, script, &AtomicBool::new(false));
    let lacks = match outcome {
        Err(Refusal::Lacks(lacks)) => lacks,
        _ => Vec::new(),
    };
    let told: Vec<_> = lacks
        .iter()
        .map(|held| (held.component, held.kind))
        .collect();
    assert_eq!(told, [(Component::Msvc, FindingKind::Unusable)]);
}

#[test]
fn a_tool_that_does_not_answer_in_time_is_stopped() {
    let mut command = Command::new("powershell.exe");
    command.args(["-NoProfile", "-Command", "Start-Sleep -Seconds 30"]);
    let started = Instant::now();
    let limit = Duration::from_millis(200);
    let outcome = capture(command, &AtomicBool::new(false), limit);
    let timed_out = |error: &std::io::Error| error.kind() == std::io::ErrorKind::TimedOut;
    assert!(matches!(outcome, Err(Failure::Process(ref error)) if timed_out(error)));
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[test]
fn export_templates_are_asked_for_only_by_export() -> std::io::Result<()> {
    let name = ["frameworks-templates-", &std::process::id().to_string()].concat();
    let data = std::env::temp_dir().join(name);
    let engine = data.join("engine.exe");
    let of = |purpose| {
        let held = kept(&engine, Some(data.clone()));
        lacking_templates(purpose, "4.8.stable.steam.x", held)
            .map(|held| (held.component, held.kind))
    };
    let missing = Some((Component::ExportTemplates, FindingKind::Missing));
    assert_eq!(of(Purpose::Build), None);
    assert_eq!(of(Purpose::Export), missing);
    let folder = data.join("Godot\\export_templates\\4.8.stable");
    std::fs::create_dir_all(&folder)?;
    for profile in ["debug", "release"] {
        let file = ["windows_", profile, "_x86_64.exe"].concat();
        std::fs::write(folder.join(file), "")?;
    }
    assert_eq!(of(Purpose::Export), None);
    // An engine that keeps its data beside itself looks nowhere else.
    std::fs::write(data.join("._sc_"), "")?;
    assert_eq!(of(Purpose::Export), missing);
    std::fs::rename(data.join("Godot"), data.join("editor_data"))?;
    assert_eq!(of(Purpose::Export), None);
    std::fs::remove_dir_all(&data)
}

/// The libraries the standard library asks the linker for, as rustc says.
fn asked(rustc: &Path, dir: &Path) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    fs::write(dir.join("empty.rs"), "")?;
    let mut command = Command::new(rustc);
    command.current_dir(dir).args([
        "--target",
        super::TARGET,
        "--crate-type",
        "staticlib",
        "--print",
        "native-static-libs",
        "empty.rs",
    ]);
    let answer = capture(command, &AtomicBool::new(false), super::LINKING)
        .map_err(|_| "rustc did not answer")?;
    let line = answer
        .stderr
        .lines()
        .find_map(|line| line.split_once("native-static-libs:"))
        .ok_or("no list of libraries")?;
    Ok(line
        .1
        .split_whitespace()
        .map(|asked| match asked.strip_prefix("/defaultlib:") {
            Some(name) => [name, ".lib"].concat(),
            None => asked.to_string(),
        })
        .collect())
}

#[test]
fn the_identity_names_what_compiles_and_what_is_linked() -> Outcome {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/builder-unit-tools");
    fs::create_dir_all(&root)?;
    let tools = Tools::detect(&root, &AtomicBool::new(false)).map_err(|_| "no tools")?;
    let named = tools.text.to_lowercase();
    // The compiler itself, not only the program that loads it, the standard
    // library linked into every game, and what writes its symbols.
    for wanted in ["rustc_driver-", "libstd-", "libcore-", "mspdbcore.dll"] {
        assert!(named.contains(wanted), "{wanted} is not identified");
    }
    for library in asked(&tools.rust.rustc, &root)? {
        let wanted = ["\\", &library.to_lowercase(), " "].concat();
        assert!(named.contains(&wanted), "{library} is not identified");
    }
    Ok(())
}
