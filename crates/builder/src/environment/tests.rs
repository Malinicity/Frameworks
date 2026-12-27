//! What the tools say and what the disk holds.

use super::check::{data_home, kept, lacking_templates, room};
use super::config::{changes_the_build, conflicting, home};
use super::findings::{Refusal, both};
use super::linker::{TARGET, driver, release};
use super::toolchain::{listed, pinned};
use super::tools::Tools;
use super::{CheckReport, Component, Finding, FindingKind, Purpose, Step, TOOLCHAIN};
use crate::run::capture;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;

mod driver;

type Outcome = Result<(), Box<dyn std::error::Error>>;

#[test]
fn the_pinned_release_for_this_host_is_the_only_one_taken() {
    let told = |release: &str, host: &str| {
        ["rustc x\nrelease: ", release, "\nhost: ", host, "\n"].concat()
    };
    let host = "x86_64-unknown-linux-gnu";
    assert_eq!(pinned(&told("1.100.1", host)), Ok(()));
    for (release, host) in [
        ("1.100.0", host),
        ("1.101.0-nightly", host),
        ("1.100.1", "x86_64-unknown-linux-musl"),
    ] {
        let taken = pinned(&told(release, host));
        assert_eq!(taken, Err(FindingKind::Incompatible), "{release} {host}");
    }
    assert_eq!(pinned("not a compiler"), Err(FindingKind::Unusable));
}

#[test]
fn a_toolchain_is_listed_only_by_its_whole_name() {
    let held = "stable-x86_64-unknown-linux-gnu (default)\n\
        1.100.1-x86_64-unknown-linux-gnu (active)\n";
    assert!(listed(held));
    for other in [
        "1.100.10-x86_64-unknown-linux-gnu\n",
        "1.100.1-x86_64-unknown-linux-musl\n",
        "stable-x86_64-unknown-linux-gnu (default)\n",
        "no installed toolchains\n",
    ] {
        assert!(!listed(other), "{other}");
    }
}

#[test]
fn what_is_run_to_set_up_names_the_toolchain_and_the_target() {
    let toolchain = [TOOLCHAIN, "-", TARGET].concat();
    assert!(Step::Toolchain.command_line().contains(&toolchain));
    assert!(Step::Dependencies.command_line().ends_with(TARGET));
}

#[test]
fn a_driver_is_taken_only_when_it_makes_programs_for_this_system() {
    let told = |target: &str, version: &str| ["Target: ", target, "\n", version, "\n"].concat();
    for (target, said) in [
        ("x86_64-pc-linux-gnu", "gcc version 16.2.1 20261122 (GCC) "),
        ("x86_64-linux-gnu", "gcc version 16.2.1 (Debian)"),
        ("x86_64-redhat-linux", "gcc version 16.2.1 (GCC)"),
        ("x86_64-pc-linux-gnu", "clang version 16.2.1"),
        ("x86_64-pc-linux-gnu", "Debian clang version 16.2.1 (3)"),
    ] {
        assert_eq!(driver(&told(target, said)), Ok("16.2.1"), "{target} {said}");
    }
    for target in [
        "aarch64-linux-gnu",
        "x86_64-alpine-linux-musl",
        "x86_64-linux-gnux32",
        "x86_64-w64-mingw32",
    ] {
        let said = told(target, "gcc version 16.2.1");
        let taken = driver(&said);
        assert_eq!(taken, Err(FindingKind::Incompatible), "{target}");
    }
    for other in ["GNU ld (GNU Binutils) 2.45", "tcc version 0.9.27"] {
        let said = told("x86_64-linux-gnu", other);
        let taken = driver(&said);
        assert_eq!(taken, Err(FindingKind::Unusable), "{other}");
    }
}

#[test]
fn the_c_library_says_its_version() {
    let told = "GNU C Library (GNU libc) stable release version 2.44.\nCopyright";
    assert_eq!(release(told), Some("2.44"));
    let debian = "GNU C Library (Debian GLIBC 2.41-3) stable release version 2.41.\n";
    assert_eq!(release(debian), Some("2.41"));
    assert_eq!(release("musl libc (x86_64)\nVersion 1.2.5\n"), None);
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
            "[target.'cfg(unix)']\nlinker = \"ld.lld\"\n",
            "target.cfg(unix).linker",
        ),
        ("[env]\nLIBRARY_PATH = \"x\"\n", "env.LIBRARY_PATH"),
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
    let base = Path::new("/work");
    let user = || Some("/home/x".into());
    let of = |told: &str| home(base, Some(told.into()), user());
    assert_eq!(of("held"), Some(base.join("held")));
    assert_eq!(of("/srv/cargo"), Some(PathBuf::from("/srv/cargo")));
    // Cargo takes an empty variable as none.
    let own = Some(Path::new("/home/x").join(".cargo"));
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
        "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER",
        "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER",
        "LIBRARY_PATH",
        "COMPILER_PATH",
        "GCC_EXEC_PREFIX",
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
    // Where and how fast to build stays the user's, and a name written
    // otherwise is another variable.
    for name in [
        "CARGO_BUILD_JOBS",
        "CARGO_BUILD_INCREMENTAL",
        "CARGO_BUILD_TARGET_DIR",
        "CARGO_TARGET_DIR",
        "PATH",
        "rustflags",
    ] {
        assert!(!left_out(name), "{name}");
    }
}

#[test]
fn the_free_space_of_the_store_is_shown_and_warned_about_only_when_short() {
    let mut report = CheckReport::default();
    let root = Path::new("/frameworks/build");
    room(root, |_| Some(100 << 30), &mut report);
    let shown = (Component::Disk, String::from("100 GiB free"));
    assert_eq!(report.versions, [shown]);
    assert!(report.warnings.is_empty());

    let mut report = CheckReport::default();
    room(root, |_| Some(1 << 30), &mut report);
    assert_eq!(report.versions.len(), 1);
    let short = |held: &Finding| held.kind == FindingKind::InsufficientSpace;
    assert!(report.warnings.iter().any(short), "{:?}", report.warnings);
    assert!(report.ready(), "a warning blocked the build");
}

#[test]
fn the_data_of_the_user_is_where_the_system_says_or_under_the_home() {
    let of = |told: Option<&str>| data_home(told.map(Into::into), Some("/home/x".into()));
    let own = Some(PathBuf::from("/home/x/.local/share"));
    assert_eq!(of(Some("/srv/data")), Some(PathBuf::from("/srv/data")));
    // A relative one is not taken, nor is an empty one.
    assert_eq!(of(Some("data")), own);
    assert_eq!(of(Some("")), own);
    assert_eq!(of(None), own);
    assert_eq!(data_home(None, None), None);
}

#[test]
fn export_templates_are_asked_for_only_by_export() -> std::io::Result<()> {
    let name = ["frameworks-templates-", &std::process::id().to_string()].concat();
    let data = std::env::temp_dir().join(name);
    let engine = data.join("godot-engine");
    let of = |purpose| {
        let held = kept(&engine, Some(data.clone()));
        lacking_templates(purpose, "4.8.stable.arch_linux.x", held)
            .map(|held| (held.component, held.kind))
    };
    let missing = Some((Component::ExportTemplates, FindingKind::Missing));
    assert_eq!(of(Purpose::Build), None);
    assert_eq!(of(Purpose::Export), missing);
    let folder = data.join("godot/export_templates/4.8.stable");
    fs::create_dir_all(&folder)?;
    for file in ["linux_debug.x86_64", "linux_release.x86_64"] {
        fs::write(folder.join(file), "")?;
    }
    assert_eq!(of(Purpose::Export), None);
    // An engine that keeps its data beside itself looks nowhere else.
    fs::write(data.join("._sc_"), "")?;
    assert_eq!(of(Purpose::Export), missing);
    fs::rename(data.join("godot"), data.join("editor_data"))?;
    assert_eq!(of(Purpose::Export), None);
    fs::remove_dir_all(&data)
}

/// The libraries the standard library asks the linker for, as rustc says.
fn asked(rustc: &Path, dir: &Path) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    fs::write(dir.join("empty.rs"), "")?;
    let mut command = Command::new(rustc);
    command.current_dir(dir).args([
        "--target",
        TARGET,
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
        .filter_map(|asked| asked.strip_prefix("-l").map(String::from))
        .collect())
}

#[test]
fn the_identity_names_what_compiles_and_what_is_linked() -> Outcome {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/builder-unit-tools");
    fs::create_dir_all(&root)?;
    let tools = Tools::detect(&root, &AtomicBool::new(false)).map_err(|_| "no tools")?;
    let named = &tools.text;
    // The compiler itself, not only the program that loads it, the standard
    // library linked into every game, and both linkers.
    for wanted in [
        "librustc_driver-",
        "libLLVM",
        "libstd-",
        "libcore-",
        "/rust-lld ",
        "/cc ",
        "linked by LLD ",
    ] {
        assert!(named.contains(wanted), "{wanted} is not identified");
    }
    let libraries = asked(&tools.rust.rustc, &root)?;
    assert!(libraries.iter().any(|name| name == "c"), "{libraries:?}");
    for library in libraries {
        let found = ["so", "a"]
            .iter()
            .any(|kind| named.contains(&["/lib", &library, ".", kind, " "].concat()));
        assert!(found, "{library} is not identified");
    }
    Ok(())
}

#[test]
fn a_machine_that_lacks_two_things_is_told_both() {
    let lacking = |component| Finding::new(component, FindingKind::Missing, "").into();
    let told = both::<(), ()>(
        Err(lacking(Component::Rust)),
        Err(lacking(Component::Linker)),
    );
    let named = match told {
        Err(Refusal::Lacks(found)) => found.iter().map(|held| held.component).collect(),
        _ => Vec::new(),
    };
    assert_eq!(named, [Component::Rust, Component::Linker]);
}

/// What is shown before consenting is what runs, and it updates nothing the
/// user already had: rustup updates itself on an install unless told not to.
#[test]
fn installing_the_toolchain_leaves_the_users_rustup_as_it_is() {
    let shown = super::Step::Toolchain.command_line();
    let wanted = ["rustup toolchain install ", &super::toolchain::name()].concat();
    assert_eq!(
        shown,
        [&wanted, " --profile minimal --no-self-update"].concat()
    );
}
