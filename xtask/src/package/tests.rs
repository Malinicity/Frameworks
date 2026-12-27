use super::{DOCS, inspect, manual, packaged, portable, quoted};
use std::path::Path;

#[test]
fn the_imports_are_read_from_the_program_as_it_was_built() -> Result<(), Box<dyn std::error::Error>>
{
    let program = portable::tests::importing("KERNEL32.dll").ok_or("no program")?;
    let name = ["frameworks-inspect-", &std::process::id().to_string()].concat();
    let file = std::env::temp_dir().join(name);
    std::fs::write(&file, program)?;
    let told = inspect(&file, Path::new(r"C:\no such folder"));
    std::fs::remove_file(&file)?;
    Ok(told?)
}

#[test]
fn every_document_of_the_package_is_there_and_listed_from_its_folder()
-> Result<(), Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    for (from, _) in DOCS {
        assert!(root.join(from).is_file(), "{from}");
    }
    let mut found = Vec::new();
    packaged(&root.join("xtask"), "", &mut found)?;
    assert!(found.iter().any(|name| name == "package/UPGRADE.txt"));
    Ok(())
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

#[test]
fn a_pinned_channel_is_read() {
    let held = "[toolchain]\nchannel = \"1.2.3\"\n";
    assert_eq!(quoted(held, "channel"), Some("1.2.3"));
    assert_eq!(quoted(held, "profile"), None);
}
