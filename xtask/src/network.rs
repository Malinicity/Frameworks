//! The exported sample played by two processes on this machine: one is the
//! authority, the other joins it, and both must end holding the same values.

use crate::native::validate_output;
use crate::process::{Runner, failure};
use std::fs::{self, File};
use std::io;
use std::net::UdpSocket;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// What the authority prints once it serves.
const SERVING: [&str; 2] = ["ok wire_opened", "ok entities_shared"];
/// What each side must have printed by the end.
const AUTHORITY: &str = "ok action_sample_passed";
const REPLICA: &str = "ok client_converged_over_enet";
const STATE: &str = "STATE ";
/// The foe before anything happened to it: two sides that agree on this prove nothing.
const UNTOUCHED: &str = "STATE foe_health=100 ";
const LIMIT: Duration = Duration::from_secs(60);
/// How long both sides must go on agreeing.
const SETTLED: Duration = Duration::from_secs(2);

/// One running game. It is ended when it is dropped, so that no check leaves a process.
struct Side {
    child: Child,
    log: PathBuf,
}

impl Side {
    fn start(game: &Path, log: PathBuf, part: &str, port: &str) -> io::Result<Self> {
        let sink = File::create(&log)?;
        let port = ["--port=", port].concat();
        let mut command = Command::new(game);
        if let Some(folder) = game.parent() {
            command.current_dir(folder);
        }
        let child = command
            .args(["--headless", "--max-fps", "60", "--", part, &port])
            .stdin(Stdio::null())
            .stdout(sink.try_clone()?)
            .stderr(sink)
            .spawn()?;
        Ok(Self { child, log })
    }

    /// The whole lines printed so far.
    fn said(&self) -> io::Result<String> {
        let bytes = fs::read(&self.log)?;
        let mut said = String::from_utf8_lossy(&bytes).replace("\r\n", "\n");
        let whole = said.rfind('\n').map_or(0, |at| at + 1);
        said.truncate(whole);
        Ok(said)
    }

    /// A side that failed a receipt, or ended on its own, fails the check.
    fn check(&mut self, name: &str) -> io::Result<String> {
        let said = self.said()?;
        if let Some(line) = said.lines().find(|line| line.starts_with("FAIL ")) {
            return Err(failure([name, ": ", line].concat()));
        }
        if let Some(status) = self.child.try_wait()? {
            return Err(failure(
                [name, ": ended early, ", &status.to_string(), "\n", &said].concat(),
            ));
        }
        Ok(said)
    }

    fn stop(&mut self) -> io::Result<()> {
        self.child.kill()?;
        self.child.wait()?;
        Ok(())
    }
}

impl Drop for Side {
    fn drop(&mut self) {
        // Already ended on the good path; there is nothing to do with an error here.
        let _result = self.child.kill();
        let _result = self.child.wait();
    }
}

fn last_state(said: &str) -> Option<&str> {
    said.lines().rev().find(|line| line.starts_with(STATE))
}

/// The state both sides hold, once the authority has told its story and the
/// replica has seen it change.
fn agreed<'a>(authority: &'a str, replica: &str) -> Option<&'a str> {
    let has = |said: &str, wanted: &str| said.lines().any(|line| line == wanted);
    if !has(authority, AUTHORITY) || !has(replica, REPLICA) {
        return None;
    }
    let held = last_state(authority)?;
    (last_state(replica) == Some(held) && !held.starts_with(UNTOUCHED)).then_some(held)
}

fn free_port() -> io::Result<String> {
    let socket = UdpSocket::bind(("127.0.0.1", 0))?;
    Ok(socket.local_addr()?.port().to_string())
}

/// Play `game` as authority and replica until both settle on one state.
pub fn play(runner: &mut Runner, name: &str, game: &Path) -> io::Result<()> {
    let folder = game.parent().ok_or_else(|| failure("game has no folder"))?;
    let port = free_port()?;
    let names = [[name, "-host"].concat(), [name, "-join"].concat()];
    let [host, join] = &names;
    let began = Instant::now();
    let limit = |what: &str, said: &str| {
        if began.elapsed() < LIMIT {
            return Ok(());
        }
        Err(failure([what, ": no end in time\n", said].concat()))
    };
    let mut authority = Side::start(game, folder.join("host.log"), "--host", &port)?;
    loop {
        let said = authority.check(host)?;
        if SERVING
            .iter()
            .all(|wanted| said.lines().any(|line| line == *wanted))
        {
            break;
        }
        limit(host, &said)?;
        thread::sleep(Duration::from_millis(50));
    }
    let mut replica = Side::start(game, folder.join("join.log"), "--join", &port)?;
    let mut held: Option<(String, Instant)> = None;
    let state = loop {
        let told = authority.check(host)?;
        let seen = replica.check(join)?;
        match (agreed(&told, &seen), &held) {
            (Some(state), Some((was, since))) if state == was => {
                if since.elapsed() >= SETTLED {
                    break state.to_string();
                }
            }
            (Some(state), _) => held = Some((state.to_string(), Instant::now())),
            (None, _) => held = None,
        }
        limit(name, &[told.as_str(), "--- replica\n", &seen].concat())?;
        thread::sleep(Duration::from_millis(100));
    };
    replica.stop()?;
    authority.stop()?;
    for (side, held) in [(&authority, host), (&replica, join)] {
        let said = side.said()?;
        runner.note(&said)?;
        validate_output(held, &said, &SERVING)?;
    }
    runner.note(&["FRAMEWORKS_NETWORK_PASS ", name, " ", &state].concat())
}

#[cfg(test)]
mod tests {
    use super::agreed;

    #[test]
    fn only_one_changed_state_on_both_sides_is_agreement() {
        let host =
            "STATE foe_health=100 mana=50\nok action_sample_passed\nSTATE foe_health=25 mana=10\n";
        let seen = "ok client_converged_over_enet\nSTATE foe_health=25 mana=10\n";
        assert_eq!(agreed(host, seen), Some("STATE foe_health=25 mana=10"));
        let behind = "ok client_converged_over_enet\nSTATE foe_health=50 mana=10\n";
        assert_eq!(agreed(host, behind), None);
        assert_eq!(agreed(host, "STATE foe_health=25 mana=10\n"), None);
        let still = "ok action_sample_passed\nSTATE foe_health=100 mana=50\n";
        let same = "ok client_converged_over_enet\nSTATE foe_health=100 mana=50\n";
        assert_eq!(agreed(still, same), None);
    }
}
