//! How the process under the debugger is started.

use debugger::{Launch, Session, Stop};
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// The game gets the environment of the editor with nothing added, and what it
/// writes reaches the log.
#[test]
fn the_debugged_process_gets_no_added_environment_and_writes_to_the_log()
-> Result<(), Box<dyn std::error::Error>> {
    let name = [
        "frameworks-launch-",
        &std::process::id().to_string(),
        ".log",
    ]
    .concat();
    let log = std::env::temp_dir().join(name);
    let launch = Launch {
        program: PathBuf::from("/usr/bin/env"),
        arguments: vec!["-0".into()],
        log: log.clone(),
        library: None,
        symbols: Vec::new(),
        pause: Arc::new(AtomicBool::new(false)),
    };
    let stop = Session::launch(&launch)?.run(Duration::from_secs(30))?;
    let told = std::fs::read(&log)?;
    std::fs::remove_file(&log)?;
    let told = told
        .split(|byte| *byte == 0)
        .filter(|held| !held.is_empty());
    let mut told: Vec<Vec<u8>> = told.map(<[u8]>::to_vec).collect();
    let own = std::env::vars_os().map(|(name, value)| {
        let mut held = name.into_vec();
        held.push(b'=');
        held.extend(value.into_vec());
        held
    });
    let mut own: Vec<Vec<u8>> = own.collect();
    told.sort();
    own.sort();
    assert_eq!(told, own);
    assert!(matches!(stop, Stop::Exited(0)), "{stop:?}");
    Ok(())
}
