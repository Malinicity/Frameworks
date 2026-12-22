//! A saved conversation loaded through the engine (8.2): a line, a question, a wait, an event and
//! an offer, each on a runner just made and over another prompt.

use super::{count, made, make, name, yes};
use godot::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

const SIGNALS: [&str; 6] = [
    "line_shown",
    "choices_shown",
    "input_requested",
    "wait_started",
    "event_awaited",
    "dialogue_ended",
];

/// What a runner shows: the line and who says it, the options and the history.
#[derive(Debug, PartialEq)]
struct Screen {
    line: String,
    speaker: Option<i64>,
    options: Vec<(String, bool)>,
    history: Option<i64>,
}

/// A runner of the hero and the signals it has emitted since they were last read.
struct Runner {
    runner: Gd<Object>,
    node: Gd<Node>,
    heard: Rc<RefCell<Vec<&'static str>>>,
}

impl Runner {
    fn new(stall: &mut Gd<Node>) -> Option<Self> {
        let mut node = make("DialogueRunner")?;
        node.set("journal", &NodePath::from("../Ledger").to_variant());
        stall.add_child(&node);
        let mut runner = node.clone().upcast::<Object>();
        let heard = Rc::new(RefCell::new(Vec::new()));
        for signal in SIGNALS {
            let heard = Rc::clone(&heard);
            let listener = Callable::from_fn("hear_screen", move |_| {
                heard.borrow_mut().push(signal);
            });
            runner.connect(signal, &listener);
        }
        Some(Self {
            runner,
            node,
            heard,
        })
    }

    fn ask(&mut self, method: &str, args: &[Variant]) -> Variant {
        self.runner.call(method, args)
    }

    fn told(&self) -> Vec<&'static str> {
        std::mem::take(&mut *self.heard.borrow_mut())
    }

    fn screen(&mut self) -> Screen {
        let many = count(&self.ask("choice_count", &[])).map_or(0, |many| many.max(0));
        let options = (0..many)
            .map(|at| {
                let text = self.ask("choice_text", &[at.to_variant()]).to_string();
                (text, yes(&self.ask("choice_enabled", &[at.to_variant()])))
            })
            .collect();
        Screen {
            line: self.ask("current_line", &[]).to_string(),
            speaker: count(&self.ask("current_speaker", &[])),
            options,
            history: count(&self.ask("history_count", &[])),
        }
    }

    /// A conversation of its own, stopped on a prompt no saved one is: the offer of the smith
    /// with every option open.
    fn elsewhere(stall: &mut Gd<Node>, dialogue: &str) -> Option<Self> {
        let mut other = Self::new(stall)?;
        other.ask("start_dialogue", &[name(dialogue)]);
        other.told();
        Some(other)
    }
}

/// Loads what `from` saves on a runner just made and over another conversation: each shows what
/// `from` shows, told once by `signal`. The one just made comes back, to be answered.
fn loaded(
    stall: &mut Gd<Node>,
    from: &mut Runner,
    signal: &'static str,
    other: &str,
) -> Option<(bool, Runner)> {
    let saved = from.ask("save_session", &[]);
    let shown = from.screen();
    let mut holds = true;
    let mut fresh = Runner::new(stall)?;
    let mut busy = Runner::elsewhere(stall, other)?;
    for runner in [&mut busy, &mut fresh] {
        holds &= yes(&runner.ask("load_session", std::slice::from_ref(&saved)));
        holds &= runner.told() == [signal];
        holds &= runner.screen() == shown;
    }
    busy.node.free();
    Some((holds, fresh))
}

pub(super) fn sessions(owner: Gd<Node>) -> Vec<(&'static str, bool)> {
    made(sessions_probe(owner), "sessions_can_be_loaded")
}

fn sessions_probe(mut owner: Gd<Node>) -> Option<Vec<(&'static str, bool)>> {
    let mut stall = Node::new_alloc();
    owner.add_child(&stall);
    let mut ledger = make("QuestJournal")?;
    ledger.set_name("Ledger");
    stall.add_child(&ledger);
    let mut ledger = ledger.upcast::<Object>();

    // Each prompt of the greeter, loaded and then answered on the loaded runner.
    let mut talk = Runner::new(&mut stall)?;
    talk.ask("start_dialogue", &[name("Greeter")]);
    let (line, mut talk) = loaded(&mut stall, &mut talk, "line_shown", "Smith")?;
    talk.ask("continue_dialogue", &[]);
    let (question, mut talk) = loaded(&mut stall, &mut talk, "input_requested", "Greeter")?;
    let text = GString::from("Ada").to_variant();
    let answered = yes(&talk.ask("submit_text", std::slice::from_ref(&text)));
    let (wait, mut talk) = loaded(&mut stall, &mut talk, "wait_started", "Smith")?;
    let waited = yes(&talk.ask("continue_dialogue", &[]));
    let named = talk.screen().line.starts_with("Well met, Ada.");
    talk.ask("continue_dialogue", &[]);
    let (called, mut talk) = loaded(&mut stall, &mut talk, "line_shown", "Greeter")?;
    talk.ask("continue_dialogue", &[]);
    let (event, mut talk) = loaded(&mut stall, &mut talk, "event_awaited", "Smith")?;
    talk.told();
    let held = talk.screen();
    let refused = !yes(&talk.ask("submit_text", std::slice::from_ref(&text)))
        && !yes(&talk.ask("continue_dialogue", &[]))
        && !yes(&talk.ask("hear_event", &[8_i64.to_variant()]))
        && talk.screen() == held
        && talk.told().is_empty()
        && yes(&talk.ask("is_running", &[]));
    let heard = yes(&talk.ask("hear_event", &[7_i64.to_variant()]));
    let ended = talk.told() == ["dialogue_ended"] && !yes(&talk.ask("is_running", &[]));

    // Nothing answers a conversation that has ended, and its end is told no second time.
    let silent = !yes(&talk.ask("continue_dialogue", &[]))
        && !yes(&talk.ask("cancel_dialogue", &[]))
        && !yes(&talk.ask("submit_text", std::slice::from_ref(&text)))
        && !yes(&talk.ask("choose", &[0.to_variant()]))
        && !yes(&talk.ask("hear_event", &[7_i64.to_variant()]))
        && talk.told().is_empty();
    let finished = talk.ask("save_session", &[]);
    let mut over = Runner::elsewhere(&mut stall, "Smith")?;
    let cleared = yes(&over.ask("load_session", std::slice::from_ref(&finished)))
        && over.told() == ["dialogue_ended"]
        && !yes(&over.ask("is_running", &[]))
        && over.screen().line.is_empty();

    // An offer with one option hidden, others gray and others open.
    ledger.call("accept_quest", &[name("gather_herbs")]);
    let mut smith = Runner::new(&mut stall)?;
    smith.ask("start_dialogue", &[name("Smith")]);
    smith.ask("continue_dialogue", &[]);
    let offered = smith.screen().options;
    // What is saved is what was offered, whatever the quest says when it is loaded.
    ledger.call("abandon_quest", &[name("gather_herbs")]);
    let (offer, mut smith) = loaded(&mut stall, &mut smith, "choices_shown", "Greeter")?;
    smith.told();
    let menu = smith.screen();
    let kept = !yes(&smith.ask("continue_dialogue", &[]))
        && !yes(&smith.ask("submit_text", std::slice::from_ref(&text)))
        && !yes(&smith.ask("choose", &[0.to_variant()]))
        && smith.screen() == menu
        && smith.told().is_empty()
        && yes(&smith.ask("is_running", &[]));
    let chosen = yes(&smith.ask("choose", &[1.to_variant()]))
        && smith.screen().line == "Wolves hunt at night.";
    stall.free();
    Some(vec![
        ("a_saved_line_is_shown_once_where_it_is_loaded", line),
        (
            "a_saved_question_is_asked_once_and_takes_its_answer",
            question && answered,
        ),
        (
            "a_saved_wait_is_started_once_and_goes_on",
            wait && waited && named,
        ),
        ("a_saved_line_of_a_called_dialogue_returns", called),
        (
            "a_saved_event_is_awaited_once_and_hears_its_own",
            event && heard && ended,
        ),
        ("an_event_refuses_every_other_answer", refused),
        (
            "a_saved_offer_keeps_hidden_gray_and_open_options",
            offer && offered.len() == 4 && offered.iter().any(|(_, open)| !open) && chosen,
        ),
        ("an_offer_refuses_what_it_does_not_ask_for", kept),
        ("an_ended_conversation_is_told_of_its_end_once", silent),
        ("a_saved_end_clears_the_screen", cleared),
    ])
}
