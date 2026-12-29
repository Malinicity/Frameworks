//! What the game prints, read from the engine's log while it runs. The engine
//! writes the log itself, so a thread of its own follows the file and hands
//! over what is new; the interface never reads it while the game is running.

use crate::studio::Studio;
use crate::studio::build::Line;
use builder::Level;
use iced::futures::channel::mpsc;
use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// How often the log is looked at.
const PAUSE: Duration = Duration::from_millis(150);
/// How many lines are kept on screen, and so the most that are handed over.
pub(super) const KEPT: usize = 200;
/// The most read in one look, and the longest line that is kept whole.
const READ: u64 = 256 * 1024;
const LONGEST: usize = 4 * 1024;

/// What the game printed since the last time, the newest lines of it.
#[derive(Clone, Debug, Default)]
pub struct Printed {
    lines: VecDeque<String>,
    /// Lines that were replaced by newer ones before they could be shown.
    skipped: usize,
}

impl Printed {
    fn push(&mut self, line: &[u8]) {
        let end = line.len() - usize::from(line.ends_with(b"\r"));
        let line = &line[..end.min(LONGEST)];
        if self.lines.len() == KEPT {
            self.lines.pop_front();
            self.skipped += 1;
        }
        self.lines
            .push_back(String::from_utf8_lossy(line).into_owned());
    }
}

/// Where the reading of a log has got to.
#[derive(Default)]
struct Cursor {
    offset: u64,
    /// The bytes of a line that has not ended yet.
    partial: Vec<u8>,
}

impl Cursor {
    /// Add to `printed` the lines written to `log` since the last look. Says
    /// whether there was anything.
    fn read(&mut self, log: &Path, printed: &mut Printed) -> io::Result<bool> {
        let mut file = File::open(log)?;
        let length = file.metadata()?.len();
        if length < self.offset {
            *self = Self::default();
        }
        if length == self.offset {
            return Ok(false);
        }
        file.seek(SeekFrom::Start(self.offset))?;
        let read = file.take(READ).read_to_end(&mut self.partial)?;
        self.offset += read as u64;
        let mut start = 0;
        while let Some(end) = self.partial[start..].iter().position(|byte| *byte == b'\n') {
            printed.push(&self.partial[start..start + end]);
            start += end + 1;
        }
        self.partial.drain(..start);
        if self.partial.len() > LONGEST {
            printed.push(&self.partial);
            self.partial.clear();
        }
        Ok(true)
    }
}

/// Follow `log` until `ended` is set or nobody is listening.
pub(super) fn follow(log: PathBuf, ended: Arc<AtomicBool>) -> io::Result<mpsc::Receiver<Printed>> {
    let (mut send, receive) = mpsc::channel(1);
    std::thread::Builder::new()
        .name(String::from("engine log"))
        .spawn(move || {
            let mut cursor = Cursor::default();
            let mut printed = Printed::default();
            while !ended.load(Ordering::Acquire) && !send.is_closed() {
                // A log that is not there yet, or cannot be opened right now,
                // is looked at again; what it holds is read at the end anyway.
                let new = matches!(cursor.read(&log, &mut printed), Ok(true));
                if !printed.lines.is_empty() {
                    match send.try_send(std::mem::take(&mut printed)) {
                        Ok(()) => {}
                        // The interface is busy: the lines wait for it.
                        Err(full) => printed = full.into_inner(),
                    }
                }
                if !new {
                    std::thread::sleep(PAUSE);
                }
            }
        })?;
    Ok(receive)
}

impl Studio {
    /// Show what the game printed.
    pub(super) fn printed(&mut self, printed: Printed) {
        let note = |text: String, target| Line {
            level: Level::Note,
            text,
            target,
        };
        if printed.skipped > 0 {
            let lost = [&printed.skipped.to_string(), " lines were not shown"].concat();
            self.run.live.push_back(note(lost, None));
        }
        for line in printed.lines {
            let (text, target) = self.told_at(&line);
            self.run.live.push_back(note(text, target));
        }
        self.keep_newest_lines();
    }

    /// Let go of the oldest lines of the running game past [`KEPT`], whoever
    /// wrote them.
    pub(super) fn keep_newest_lines(&mut self) {
        let over = self.run.live.len().saturating_sub(KEPT);
        self.run.live.drain(..over);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::studio::Message;
    use crate::studio::run::{Msg, NOT_STARTED, PREPARING, Standing};
    use std::io::Write;

    fn texts(printed: &Printed) -> Vec<&str> {
        printed.lines.iter().map(String::as_str).collect()
    }

    #[test]
    fn only_whole_new_lines_are_handed_over() -> io::Result<()> {
        let folder = crate::storage::tests::Scratch::named("engine-log")?;
        let log = folder.file("engine.log");
        let mut file = File::create(&log)?;
        let mut cursor = Cursor::default();
        let mut printed = Printed::default();
        file.write_all(b"first\r\nsec")?;
        cursor.read(&log, &mut printed)?;
        assert_eq!(texts(&printed), ["first"]);
        file.write_all(b"ond\n")?;
        cursor.read(&log, &mut printed)?;
        assert_eq!(texts(&printed), ["first", "second"]);
        assert!(!cursor.read(&log, &mut printed)?);
        // A new run writes the log again from its start.
        File::create(&log)?.write_all(b"again\n")?;
        let mut printed = Printed::default();
        cursor.read(&log, &mut printed)?;
        assert_eq!(texts(&printed), ["again"]);
        Ok(())
    }

    #[test]
    fn what_cannot_be_shown_is_counted() {
        let mut printed = Printed::default();
        for _ in 0..KEPT + 3 {
            printed.push(b"line");
        }
        assert_eq!((printed.lines.len(), printed.skipped), (KEPT, 3));
    }

    #[test]
    fn a_run_says_its_game_started_only_once_the_game_prints()
    -> Result<(), visual::graph::GraphError> {
        let mut studio = Studio::new()?;
        let token = studio.run.token;
        let mut printed = Printed::default();
        printed.push(b"ready");
        (studio.status, studio.run.waited) = (PREPARING, Some("started"));
        let _ = studio.update(Message::Run(Msg::Printed(token, printed.clone())));
        assert_eq!((studio.status, studio.run.waited), ("started", None));
        // A status said meanwhile stays.
        (studio.status, studio.run.waited) = ("paused", Some("started"));
        let _ = studio.update(Message::Run(Msg::Printed(token, printed)));
        assert_eq!(studio.status, "paused");
        // Stopped before it, no game is said to have been ended.
        studio.run.standing = Standing::Running;
        studio.run.waited = Some("started");
        let _ = studio.update(Message::Run(Msg::Stop));
        assert_eq!(studio.status, NOT_STARTED);
        Ok(())
    }

    #[test]
    fn what_the_game_of_this_run_prints_is_shown_and_of_another_is_not()
    -> Result<(), visual::graph::GraphError> {
        let mut studio = Studio::new()?;
        let mut printed = Printed::default();
        printed.push(b"hello");
        let token = studio.run.token;
        let other = token + 1;
        let _ = studio.update(Message::Run(Msg::Printed(other, printed.clone())));
        assert!(studio.run.live.is_empty());
        let _ = studio.update(Message::Run(Msg::Printed(token, printed)));
        let shown = studio.run.live.iter().map(|line| line.text.as_str());
        assert_eq!(shown.collect::<Vec<_>>(), ["hello"]);
        Ok(())
    }
}
