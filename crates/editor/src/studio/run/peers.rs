//! The games of one run: several instances of the game started on this
//! computer, such as a server and two clients, each with a session of its own.
//!
//! One of them is selected, and [`State`](super::State) holds what is its own:
//! everything that reads or drives the run reads that one. The others are kept
//! aside and take the front only to hear what their own session reports, so
//! nothing said of one game, or asked of it, reaches another.

use super::judge::Rules;
use super::traced::Traced;
use super::worker::{Event, Handle};
use super::{Held, Msg, Place, Standing, instances};
use crate::graph::Lit;
use crate::studio::build::{Line, Target};
use crate::studio::{Message, Studio};
use debugger::Stop;
use iced::Task;
use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

/// The most games one Run starts.
pub(in crate::studio) const GAMES: usize = 8;

/// The status once a game that is not the selected one is held.
const ANOTHER_HELD: &str = "Another game is held · select it in the Debugger";

/// What one game that is not selected holds; the fields of the same names in
/// [`State`](super::State) are those of the selected one.
#[derive(Default)]
pub(super) struct Peer {
    number: u32,
    standing: Standing,
    token: u64,
    worker: Option<Handle>,
    stopped: Option<Place>,
    held: Held,
    lit: Lit,
    instances: Vec<u64>,
    known: BTreeMap<u64, instances::Known>,
    only: Option<u64>,
    /// The arguments it was started with beside those of every game.
    arguments: String,
    log: PathBuf,
    live: VecDeque<Line>,
    rules: Arc<Mutex<Rules>>,
    logged: VecDeque<Line>,
    ended: Arc<AtomicBool>,
    waited: Option<&'static str>,
    traced: Traced,
}

/// What one game of the run says of its instances.
pub(super) struct Told<'a> {
    pub number: u32,
    pub arguments: &'a str,
    pub instances: &'a [u64],
    pub known: &'a BTreeMap<u64, instances::Known>,
    pub only: Option<u64>,
}

/// A game as the list of games shows it.
pub(in crate::studio) struct Game {
    pub number: u32,
    pub standing: &'static str,
    pub selected: bool,
}

const fn standing_of(standing: Standing) -> &'static str {
    match standing {
        Standing::Idle => "Ended",
        Standing::Building => "Starting",
        Standing::Running => "Running",
        Standing::Stopped => "Stopped",
    }
}

impl super::State {
    /// Put the game kept at `at` in front, and the one in front in its place.
    pub(super) fn exchange(&mut self, at: usize) {
        let Some(peer) = self.parked.get_mut(at) else {
            return;
        };
        // Named one by one, so that a field added to a game cannot be left out.
        let Peer {
            number,
            standing,
            token,
            worker,
            stopped,
            held,
            lit,
            instances,
            known,
            only,
            arguments,
            log,
            live,
            rules,
            logged,
            ended,
            waited,
            traced,
        } = peer;
        std::mem::swap(&mut self.number, number);
        std::mem::swap(&mut self.standing, standing);
        std::mem::swap(&mut self.token, token);
        std::mem::swap(&mut self.worker, worker);
        std::mem::swap(&mut self.stopped, stopped);
        std::mem::swap(&mut self.held, held);
        std::mem::swap(&mut self.lit, lit);
        std::mem::swap(&mut self.instances, instances);
        std::mem::swap(&mut self.known, known);
        std::mem::swap(&mut self.only, only);
        std::mem::swap(&mut self.arguments, arguments);
        std::mem::swap(&mut self.log, log);
        std::mem::swap(&mut self.live, live);
        std::mem::swap(&mut self.rules, rules);
        std::mem::swap(&mut self.logged, logged);
        std::mem::swap(&mut self.ended, ended);
        std::mem::swap(&mut self.waited, waited);
        std::mem::swap(&mut self.traced, traced);
    }

    /// Tell the selected game whether its ability systems are on screen; the
    /// others are not.
    pub(super) fn show_abilities(&self, shown: bool) {
        self.traced.ask(shown, self.only);
        for peer in &self.parked {
            peer.traced.ask(false, peer.only);
        }
    }

    /// Keep the game in front aside and put an unused one, numbered `number`,
    /// there.
    pub(super) fn add_game(&mut self, number: u32) {
        self.parked.push(Peer::default());
        self.exchange(self.parked.len() - 1);
        self.number = number;
    }

    /// Forget the games of the last run but the one in front, which is the
    /// first of the next.
    pub(super) fn forget_games(&mut self) {
        self.parked.clear();
        self.number = 1;
        self.told = false;
    }

    /// A number no session or record of this run has had.
    pub(super) fn issue(&mut self) -> u64 {
        self.issued += 1;
        self.issued
    }

    pub(super) fn several(&self) -> bool {
        !self.parked.is_empty()
    }

    fn kept(&self, is: impl Fn(&Peer) -> bool) -> Option<usize> {
        self.parked.iter().position(is)
    }

    /// Whether a game that is not selected has not ended.
    pub(super) fn others_active(&self) -> bool {
        let mut others = self.parked.iter();
        others.any(|peer| peer.standing != Standing::Idle)
    }

    /// The games of the last run, by their number.
    pub(in crate::studio) fn games(&self) -> Vec<Game> {
        let front = Game {
            number: self.number,
            standing: standing_of(self.standing),
            selected: true,
        };
        let others = self.parked.iter().map(|peer| Game {
            number: peer.number,
            standing: standing_of(peer.standing),
            selected: false,
        });
        let mut games: Vec<Game> = others.chain([front]).collect();
        games.sort_by_key(|game| game.number);
        games
    }

    /// What the selected game says of its instances.
    pub(super) fn told_here(&self) -> Told<'_> {
        Told {
            number: self.number,
            arguments: &self.arguments,
            instances: &self.instances,
            known: &self.known,
            only: self.only,
        }
    }

    /// The same of every game of the run, by their number.
    pub(super) fn told_by_games(&self) -> Vec<Told<'_>> {
        let others = self.parked.iter().map(|peer| Told {
            number: peer.number,
            arguments: &peer.arguments,
            instances: &peer.instances,
            known: &peer.known,
            only: peer.only,
        });
        let mut games: Vec<Told<'_>> = others.chain([self.told_here()]).collect();
        games.sort_by_key(|game| game.number);
        games
    }

    /// Put game `number` in front, when it is one of them.
    pub(super) fn choose(&mut self, number: u32) -> bool {
        match self.kept(|peer| peer.number == number) {
            Some(at) => {
                self.exchange(at);
                true
            }
            None => false,
        }
    }

    /// End every game that has not ended, without a word about any.
    pub(super) fn end_all(&mut self) {
        for at in 0..self.parked.len() {
            self.exchange(at);
            if self.active_here() {
                self.end();
            }
            self.exchange(at);
        }
        self.end();
    }
}

impl Studio {
    /// Do `work` with game `at` of those kept in front, and put it back.
    pub(super) fn on_kept<T>(&mut self, at: usize, work: impl FnOnce(&mut Self) -> T) -> T {
        self.run.exchange(at);
        let out = work(self);
        self.run.exchange(at);
        out
    }

    /// Hand `event` to the game whose session has `token`. A game that comes
    /// to a stop is selected, unless the selected one is held itself.
    pub(super) fn heard_of(&mut self, token: u64, event: Event) -> Task<Message> {
        if token == self.run.token {
            return match self.run.worker {
                Some(_) => self.heard(event),
                None => Task::none(),
            };
        }
        let found = self
            .run
            .kept(|peer| peer.token == token && peer.worker.is_some());
        let Some(at) = found else {
            return Task::none();
        };
        let held = matches!(
            &event,
            Event::Stopped { stop, .. } if !matches!(stop, Stop::Exited(_))
        );
        if held && !self.run.stopped_now() {
            self.run.exchange(at);
            return self.heard(event);
        }
        // What the user is looking at stays as it is.
        let (status, dock, view) = (self.status, self.dock, self.run.view);
        self.on_kept(at, |studio| drop(studio.heard(event)));
        (self.dock, self.run.view) = (dock, view);
        if held {
            self.status = ANOTHER_HELD;
        } else if self.run.stopped_now() {
            self.status = status;
        }
        Task::none()
    }

    /// Do `work` on the game that `is` answers for, the selected one or not.
    fn for_game(&mut self, is: impl Fn(u64, &Traced) -> bool, work: impl FnOnce(&mut Self)) {
        if is(self.run.token, &self.run.traced) {
            work(self);
        } else if let Some(at) = self.run.kept(|peer| is(peer.token, &peer.traced)) {
            self.on_kept(at, work);
        }
    }

    /// Do `work` on the game whose session has `token`.
    pub(super) fn for_session(&mut self, token: u64, work: impl FnOnce(&mut Self)) {
        self.for_game(|held, _| held == token, work);
    }

    /// Take what the game whose record has `token` left. A game that was
    /// stopped still sends what it read last.
    pub(super) fn traced_of(&mut self, token: u64) {
        self.for_game(
            |_, traced| traced.token == token,
            |studio| {
                studio.run.traced.take(&studio.run.sites);
                studio.take_logged();
            },
        );
    }

    /// Select game `number` and show where it is stopped, if it is.
    pub(super) fn select_game(&mut self, number: u32) -> Task<Message> {
        if !self.run.choose(number) {
            return Task::none();
        }
        let Some(place) = &self.run.stopped else {
            self.status = "Another game is selected";
            return Task::none();
        };
        self.status = place.held();
        let go = place.targets.first().copied().map(Target::message);
        go.filter(|_| self.files.dialog.is_none())
            .map_or_else(Task::none, Task::done)
    }

    /// End every game of the run.
    pub(super) fn stop_games(&mut self) {
        if !self.run.active() {
            return;
        }
        let waited = self.run.waited.is_some();
        for at in 0..self.run.parked.len() {
            self.on_kept(at, |studio| {
                if studio.run.active_here() {
                    studio.stop_here();
                }
            });
        }
        if self.run.active_here() {
            self.stop_here();
        }
        self.status = if waited {
            super::NOT_STARTED
        } else {
            "Stopped · the game was ended · see Output"
        };
    }

    /// End the selected game and no other.
    pub(super) fn stop_game(&mut self) -> Task<Message> {
        if !self.run.several() {
            return self.run_message(Msg::Stop);
        }
        if self.run.active_here() {
            self.stop_here();
            self.status = "The selected game was ended · see Output";
        }
        Task::none()
    }

    fn stop_here(&mut self) {
        self.run.end();
        let note = match self.run.waited.take() {
            Some(_) => "The run was stopped before the game started",
            None => "The game was stopped",
        };
        self.said(note);
    }
}

/// The arguments written in `text`, apart at spaces; quotes hold spaces.
pub(super) fn arguments(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut held: Option<String> = None;
    let mut quoted = false;
    for symbol in text.chars() {
        match symbol {
            '"' => {
                quoted = !quoted;
                held.get_or_insert_default();
            }
            symbol if symbol.is_whitespace() && !quoted => found.extend(held.take()),
            symbol => held.get_or_insert_default().push(symbol),
        }
    }
    found.extend(held);
    found
}

#[cfg(test)]
#[path = "peers/tests.rs"]
mod tests;
