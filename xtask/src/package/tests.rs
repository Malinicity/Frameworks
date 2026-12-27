use super::{COPIED, crates_of, inspect, manual, packaged, portable, quoted, sums};
use std::path::{Path, PathBuf};

type Outcome = Result<(), Box<dyn std::error::Error>>;

fn scratch(case: &str) -> std::io::Result<PathBuf> {
    let name = [
        "frameworks-package-",
        case,
        "-",
        &std::process::id().to_string(),
    ]
    .concat();
    let folder = std::env::temp_dir().join(name);
    std::fs::create_dir_all(&folder)?;
    Ok(folder)
}

#[test]
fn a_program_that_needs_more_than_the_system_is_not_packaged() -> Outcome {
    let folder = scratch("inspect")?;
    let file = folder.join("program");
    let root = Path::new("/no such folder");
    let told = |needed: &[&str]| -> std::io::Result<std::io::Result<()>> {
        let program = portable::tests::Elf {
            needed,
            ..portable::tests::Elf::default()
        };
        std::fs::write(&file, program.bytes())?;
        Ok(inspect(&file, root))
    };
    let system = told(&["libc.so.6"])?;
    let other = told(&["libc.so.6", "libssl.so.3"])?;
    std::fs::remove_dir_all(&folder)?;
    system?;
    let why = other
        .err()
        .ok_or("a library of this machine was let through")?;
    assert!(why.to_string().contains("libssl.so.3"), "{why}");
    Ok(())
}

#[test]
fn a_crate_of_this_repository_is_not_one_of_a_registry() {
    let listed = "editor v0.1.0 (/home/ada/frameworks/crates/editor)|MPL-2.0\n\
                  serde v1.0.0 (proc-macro)|MIT (*)\n";
    let crates: Vec<_> = crates_of(listed).into_iter().collect();
    let held = (String::from("serde"), String::from("1.0.0"));
    assert_eq!(crates, [(held, String::from("MIT"))]);
}

#[test]
fn every_file_of_the_repository_is_there_and_listed_from_its_folder() -> Outcome {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    for (from, _) in COPIED {
        assert!(root.join(from).is_file(), "{from}");
    }
    let mut found = Vec::new();
    packaged(&root.join("xtask"), "", &mut found)?;
    assert!(found.iter().any(|name| name == "package/UPGRADE.txt"));
    Ok(())
}

#[test]
fn the_sums_name_every_file_an_empty_one_too() -> Outcome {
    let folder = scratch("sums")?;
    std::fs::create_dir_all(folder.join("docs"))?;
    std::fs::write(folder.join("docs").join("empty"), "")?;
    std::fs::write(folder.join("a file"), "a")?;
    let told = sums(&folder);
    std::fs::remove_dir_all(&folder)?;
    let told = told?;
    let lines: Vec<_> = told.lines().collect();
    assert_eq!(
        lines,
        [
            "ca978112ca1bbdcafac231b39a23dc4da786eff8147c4e72b9807785afee48bb *a file",
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855 *docs/empty",
        ]
    );
    Ok(())
}

#[test]
fn a_pinned_channel_is_read() {
    let held = "[toolchain]\nchannel = \"1.2.3\"\n";
    assert_eq!(quoted(held, "channel"), Some("1.2.3"));
    assert_eq!(quoted(held, "profile"), None);
}

#[test]
fn the_manual_goes_into_the_package_with_its_pictures() -> Result<(), Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let name = ["frameworks-manual-", &std::process::id().to_string()].concat();
    let out = std::env::temp_dir().join(name);
    std::fs::create_dir_all(&out)?;
    let copied = manual(&root, &out);
    let folder = out.join("docs").join("manual");
    let page = folder.join("index.html").is_file();
    let pictures = std::fs::read_dir(folder.join("img"));
    let pictured = pictures.is_ok_and(|mut held| held.next().is_some());
    std::fs::remove_dir_all(&out)?;
    copied?;
    assert!(page && pictured);
    Ok(())
}
