//! How the process under the debugger is started.

#![cfg(all(windows, target_arch = "x86_64"))]

use debugger::{Launch, Session, Stop};
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// Windows gives a process started by a debugger its debugging heap unless the
/// variable says otherwise, and the engine then takes seconds longer to start.
#[test]
fn the_debugged_process_keeps_the_normal_heap() -> Result<(), Box<dyn std::error::Error>> {
    let system = std::env::var_os("SystemRoot").ok_or("no system folder")?;
    let name = [
        "frameworks-launch-",
        &std::process::id().to_string(),
        ".log",
    ]
    .concat();
    let log = std::env::temp_dir().join(name);
    let launch = Launch {
        program: PathBuf::from(system).join("System32\\cmd.exe"),
        arguments: ["/d", "/c", "set", "_NO_DEBUG_HEAP"]
            .map(OsString::from)
            .to_vec(),
        log: log.clone(),
        library: None,
        symbols: Vec::new(),
        pause: Arc::new(AtomicBool::new(false)),
    };
    let stop = Session::launch(&launch)?.run(Duration::from_secs(30))?;
    let told = std::fs::read_to_string(&log)?;
    std::fs::remove_file(&log)?;
    assert_eq!(told.trim(), "_NO_DEBUG_HEAP=1");
    assert!(matches!(stop, Stop::Exited(0)), "{stop:?}");
    Ok(())
}
