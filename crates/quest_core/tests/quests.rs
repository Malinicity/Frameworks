//! The guarantees of a quest log: what counts, what unlocks, what fails and
//! that nothing is half done.

use allocation_counter::measure;
use quest_core::{
    Abandon, Book, BookBuilder, BookError, Condition, EventKey, Failure, FlowError, Goal, LevelKey,
    Mode, Notice, ObjectiveDef, ObjectiveId, QuestDef, QuestId, QuestLog, QuestState, RewardId,
    TurnInError,
};
use std::rc::Rc;

const KILL: EventKey = EventKey(0);
const TALK: EventKey = EventKey(1);
const ALARM: EventKey = EventKey(2);
const HERBS: LevelKey = LevelKey(0);
const FAME: LevelKey = LevelKey(1);

fn objective(goal: Goal, target: i32) -> ObjectiveDef {
    ObjectiveDef {
        goal,
        target,
        optional: false,
        hidden: false,
    }
}

fn quest(objectives: Vec<ObjectiveDef>) -> QuestDef {
    QuestDef {
        requires: Vec::new(),
        objectives,
        mode: Mode::All,
        fail_when: Vec::new(),
        time_limit: None,
        abandon: Abandon::Reset,
        repeat_after: None,
        reward: Some(RewardId(7)),
    }
}

fn book(quests: Vec<QuestDef>) -> Option<Rc<Book>> {
    signed(quests, 6)
}

/// Names enough for the quests, the objectives of one and the levels of these tests.
const NAMES: [&str; 16] = [
    "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p",
];

/// A book under a signature, with a name for every quest, objective and level.
fn signed(quests: Vec<QuestDef>, signature: u64) -> Option<Rc<Book>> {
    let mut builder = BookBuilder::new();
    let mut names = Vec::new();
    let mut steps = Vec::new();
    for (def, name) in quests.into_iter().zip(NAMES) {
        let held = NAMES.get(..def.objectives.len())?;
        let id = builder.add(def).ok()?;
        names.push((name, id));
        steps.push((id, held));
    }
    let levels: Vec<(&str, LevelKey)> = NAMES
        .iter()
        .zip(0..)
        .map(|(name, key)| (*name, LevelKey(key)))
        .collect();
    let book = builder.build().ok()?.with_schema(signature);
    let book = book.with_quest_names(&names).ok()?;
    let book = book.with_objective_names(&steps).ok()?;
    Some(Rc::new(book.with_level_names(&levels).ok()?))
}

/// Runs a test body whose steps may find nothing, which fails the test.
fn check(body: impl FnOnce() -> Option<()>) {
    assert_eq!(body(), Some(()));
}

fn notices(log: &mut QuestLog) -> Vec<Notice> {
    let mut seen = Vec::new();
    log.take_notices(&mut seen);
    seen
}

#[test]
fn dag_cycle_is_a_compile_error() {
    let mut builder = BookBuilder::new();
    let needs = |other| QuestDef {
        requires: vec![Condition::Quest(QuestId(other))],
        ..quest(vec![objective(Goal::Event(KILL), 1)])
    };
    assert!(builder.add(needs(1)).is_ok() && builder.add(needs(0)).is_ok());
    assert!(matches!(builder.build().err(), Some(BookError::Cycle(_))));
    let mut lonely = BookBuilder::new();
    let _ = lonely.add(quest(Vec::new()));
    assert_eq!(
        lonely.build().err(),
        Some(BookError::Objectives(QuestId(0)))
    );
    let mut unknown = BookBuilder::new();
    let _ = unknown.add(needs(9));
    assert_eq!(
        unknown.build().err(),
        Some(BookError::UnknownQuest(QuestId(9)))
    );
}

#[test]
fn events_count_only_for_active_quests_and_stop_at_the_target() {
    check(|| {
        let mut log = QuestLog::new(book(vec![quest(vec![objective(Goal::Event(KILL), 3)])])?);
        let first = QuestId(0);
        assert_eq!(log.state(first), Some(QuestState::Available));
        log.hear(KILL, 1);
        assert_eq!(log.progress(first, ObjectiveId(0)), Some(0));
        log.accept(first).ok()?;
        notices(&mut log);
        log.hear(KILL, 2);
        assert!(!log.ready(first));
        log.hear(KILL, 5);
        assert_eq!(log.progress(first, ObjectiveId(0)), Some(3));
        assert!(log.ready(first));
        let seen = notices(&mut log);
        assert_eq!(
            seen.iter()
                .filter(|notice| matches!(notice, Notice::Ready(_)))
                .count(),
            1
        );
        assert_eq!(log.count(QuestState::Active), 1);
        Some(())
    });
}

#[test]
fn sequential_and_optional_objectives() {
    check(|| {
        let optional = ObjectiveDef {
            optional: true,
            ..objective(Goal::Event(ALARM), 1)
        };
        let def = QuestDef {
            mode: Mode::Sequential,
            ..quest(vec![
                objective(Goal::Event(TALK), 1),
                optional,
                objective(Goal::Event(KILL), 2),
            ])
        };
        let mut log = QuestLog::new(book(vec![def])?);
        let id = QuestId(0);
        log.accept(id).ok()?;
        log.hear(KILL, 2);
        assert_eq!(log.progress(id, ObjectiveId(2)), Some(0));
        log.hear(TALK, 1);
        log.hear(KILL, 2);
        assert!(log.ready(id));
        assert_eq!(log.progress(id, ObjectiveId(1)), Some(0));
        Some(())
    });
}

#[test]
fn item_objective_follows_the_level_unless_latched() {
    check(|| {
        let follow = objective(
            Goal::Level {
                key: HERBS,
                latch: false,
            },
            3,
        );
        let kept = objective(
            Goal::Level {
                key: FAME,
                latch: true,
            },
            2,
        );
        let mut log = QuestLog::new(book(vec![quest(vec![follow, kept])])?);
        let id = QuestId(0);
        log.set_level(HERBS, 5);
        log.set_level(FAME, 2);
        log.accept(id).ok()?;
        assert!(log.ready(id));
        log.set_level(HERBS, 1);
        log.set_level(FAME, 0);
        assert_eq!(log.progress(id, ObjectiveId(0)), Some(1));
        assert_eq!(log.progress(id, ObjectiveId(1)), Some(2));
        assert!(!log.ready(id));
        log.set_level(HERBS, 3);
        assert!(log.ready(id));
        Some(())
    });
}

#[test]
fn a_level_objective_waits_for_the_earlier_ones_of_a_sequence() {
    check(|| {
        let kept = Goal::Level {
            key: FAME,
            latch: true,
        };
        let def = QuestDef {
            mode: Mode::Sequential,
            ..quest(vec![
                objective(Goal::Event(TALK), 1),
                objective(kept, 2),
                objective(Goal::Event(KILL), 1),
            ])
        };
        let mut log = QuestLog::new(book(vec![def])?);
        let id = QuestId(0);
        log.set_level(FAME, 2);
        log.accept(id).ok()?;
        assert_eq!(log.progress(id, ObjectiveId(1)), Some(0));
        log.set_level(FAME, 0);
        log.hear(TALK, 1);
        assert_eq!(log.progress(id, ObjectiveId(1)), Some(0));
        log.set_level(FAME, 2);
        log.set_level(FAME, 0);
        assert_eq!(log.progress(id, ObjectiveId(1)), Some(2));
        log.hear(KILL, 1);
        assert!(log.ready(id));
        Some(())
    });
}

/// The event that completes the earlier objective opens the level one at once, and a level
/// objective stops counting when an earlier one that follows its level is no longer done.
#[test]
fn a_level_objective_counts_only_while_it_is_open() {
    check(|| {
        let follow = |key| Goal::Level { key, latch: false };
        let def = QuestDef {
            mode: Mode::Sequential,
            ..quest(vec![
                objective(Goal::Event(TALK), 1),
                objective(follow(HERBS), 1),
                objective(follow(FAME), 1),
            ])
        };
        let mut log = QuestLog::new(book(vec![def])?);
        let id = QuestId(0);
        log.set_level(HERBS, 1);
        log.set_level(FAME, 1);
        log.accept(id).ok()?;
        notices(&mut log);
        log.hear(TALK, 1);
        assert!(log.ready(id));
        assert_eq!(notices(&mut log).last(), Some(&Notice::Ready(id)));
        log.set_level(HERBS, 0);
        assert_eq!(log.progress(id, ObjectiveId(2)), Some(0));
        log.set_level(HERBS, 1);
        assert!(log.ready(id));
        Some(())
    });
}

/// A level that fails a quest does so however late the quest is taken.
#[test]
fn accepting_with_a_failing_level_already_met_fails_the_quest() {
    check(|| {
        let def = QuestDef {
            fail_when: vec![Failure::Level {
                key: FAME,
                at_least: 3,
            }],
            ..quest(vec![objective(Goal::Event(KILL), 1)])
        };
        let mut log = QuestLog::new(book(vec![def])?);
        let id = QuestId(0);
        log.set_level(FAME, 3);
        assert_eq!(log.state(id), Some(QuestState::Available));
        log.accept(id).ok()?;
        assert_eq!(log.state(id), Some(QuestState::Failed));
        assert_eq!(
            notices(&mut log),
            [
                Notice::State(id, QuestState::Active),
                Notice::State(id, QuestState::Failed)
            ]
        );
        Some(())
    });
}

#[test]
fn locked_quest_unlocks_on_a_quest_and_on_a_level() {
    check(|| {
        let second = QuestDef {
            requires: vec![
                Condition::Quest(QuestId(0)),
                Condition::Level {
                    key: FAME,
                    at_least: 5,
                },
            ],
            ..quest(vec![objective(Goal::Event(KILL), 1)])
        };
        let mut log = QuestLog::new(book(vec![
            quest(vec![objective(Goal::Event(TALK), 1)]),
            second,
        ])?);
        let (a, b) = (QuestId(0), QuestId(1));
        assert_eq!(
            (log.state(a), log.state(b)),
            (Some(QuestState::Available), Some(QuestState::Locked))
        );
        log.accept(a).ok()?;
        log.hear(TALK, 1);
        log.turn_in(a, |_| Ok::<(), ()>(())).ok()?;
        assert_eq!(log.state(b), Some(QuestState::Locked));
        log.set_level(FAME, 5);
        assert_eq!(log.state(b), Some(QuestState::Available));
        log.set_level(FAME, 4);
        assert_eq!(log.state(b), Some(QuestState::Locked));
        Some(())
    });
}

#[test]
fn failure_timer_and_abandon() {
    check(|| {
        let timed = QuestDef {
            time_limit: Some(10.0),
            fail_when: vec![Failure::Event(ALARM)],
            ..quest(vec![objective(Goal::Event(KILL), 2)])
        };
        let stubborn = QuestDef {
            abandon: Abandon::Forbidden,
            ..quest(vec![objective(Goal::Event(TALK), 1)])
        };
        let keeping = QuestDef {
            abandon: Abandon::Keep,
            ..quest(vec![objective(Goal::Event(TALK), 3)])
        };
        let mut log = QuestLog::new(book(vec![timed, stubborn, keeping])?);
        let (timed, stubborn, keeping) = (QuestId(0), QuestId(1), QuestId(2));
        log.accept(timed).ok()?;
        log.tick(9.0);
        assert_eq!(log.state(timed), Some(QuestState::Active));
        log.tick(2.0);
        assert_eq!(log.state(timed), Some(QuestState::Failed));
        log.accept(stubborn).ok()?;
        assert_eq!(log.abandon(stubborn), Err(FlowError::Forbidden));
        log.accept(keeping).ok()?;
        log.hear(TALK, 2);
        log.abandon(keeping).ok()?;
        assert_eq!(log.state(keeping), Some(QuestState::Abandoned));
        log.accept(keeping).ok()?;
        assert_eq!(log.progress(keeping, ObjectiveId(0)), Some(2));
        assert_eq!(log.accept(timed), Err(FlowError::NotAvailable));
        let alarm = QuestDef {
            fail_when: vec![Failure::Event(ALARM)],
            ..quest(vec![objective(Goal::Event(KILL), 1)])
        };
        let mut other = QuestLog::new(book(vec![alarm])?);
        other.accept(QuestId(0)).ok()?;
        other.hear(ALARM, 1);
        assert_eq!(other.state(QuestId(0)), Some(QuestState::Failed));
        Some(())
    });
}

#[test]
fn repeatable_after_cooldown() {
    check(|| {
        let daily = QuestDef {
            repeat_after: Some(60.0),
            ..quest(vec![objective(Goal::Event(KILL), 1)])
        };
        let mut log = QuestLog::new(book(vec![daily])?);
        let id = QuestId(0);
        log.accept(id).ok()?;
        log.hear(KILL, 1);
        log.turn_in(id, |_| Ok::<(), ()>(())).ok()?;
        log.tick(59.0);
        assert_eq!(log.state(id), Some(QuestState::Completed));
        log.tick(2.0);
        assert_eq!(log.state(id), Some(QuestState::Available));
        log.accept(id).ok()?;
        assert_eq!(log.progress(id, ObjectiveId(0)), Some(0));
        Some(())
    });
}

#[test]
fn turn_in_is_all_or_nothing() {
    check(|| {
        let mut log = QuestLog::new(book(vec![quest(vec![objective(Goal::Event(KILL), 1)])])?);
        let id = QuestId(0);
        assert_eq!(
            log.turn_in(id, |_| Ok::<(), ()>(())),
            Err(TurnInError::NotReady)
        );
        log.accept(id).ok()?;
        assert_eq!(
            log.turn_in(id, |_| Ok::<(), ()>(())),
            Err(TurnInError::NotReady)
        );
        log.hear(KILL, 1);
        let before = log.to_bytes().ok()?;
        assert_eq!(
            log.turn_in(id, |_| Err("bag full")),
            Err(TurnInError::Refused("bag full"))
        );
        assert_eq!(log.to_bytes().ok()?, before);
        let mut paid = None;
        log.turn_in(id, |reward| {
            paid = reward;
            Ok::<(), ()>(())
        })
        .ok()?;
        assert_eq!(
            (paid, log.state(id)),
            (Some(RewardId(7)), Some(QuestState::Completed))
        );
        assert_eq!(
            log.turn_in(id, |_| Ok::<(), ()>(())),
            Err(TurnInError::NotReady)
        );
        Some(())
    });
}

#[test]
fn two_owners_have_two_logs() {
    check(|| {
        let shared = book(vec![quest(vec![objective(Goal::Event(KILL), 2)])])?;
        let (mut one, mut two) = (QuestLog::new(Rc::clone(&shared)), QuestLog::new(shared));
        one.accept(QuestId(0)).ok()?;
        two.accept(QuestId(0)).ok()?;
        one.hear(KILL, 2);
        assert!(one.ready(QuestId(0)) && !two.ready(QuestId(0)));
        Some(())
    });
}

#[test]
fn snapshot_round_trip_and_rejects_damage() {
    check(|| {
        let def = QuestDef {
            time_limit: Some(30.0),
            ..quest(vec![
                objective(
                    Goal::Level {
                        key: HERBS,
                        latch: true,
                    },
                    2,
                ),
                objective(Goal::Event(KILL), 4),
            ])
        };
        let shared = book(vec![def, quest(vec![objective(Goal::Event(TALK), 1)])])?;
        let mut log = QuestLog::new(Rc::clone(&shared));
        log.accept(QuestId(0)).ok()?;
        log.set_level(HERBS, 2);
        log.hear(KILL, 3);
        log.tick(4.5);
        let bytes = log.to_bytes().ok()?;
        let back = QuestLog::from_bytes(Rc::clone(&shared), &bytes).ok()?;
        assert_eq!(back.to_bytes().ok()?, bytes);
        assert_eq!(back.progress(QuestId(0), ObjectiveId(1)), Some(3));
        assert_eq!(back.count(QuestState::Active), 1);
        let mut damaged = bytes.clone();
        if let Some(byte) = damaged.get_mut(30) {
            *byte ^= 0x40;
        }
        assert!(QuestLog::from_bytes(Rc::clone(&shared), &damaged).is_err());
        let other = book(vec![quest(vec![objective(Goal::Event(KILL), 1)])])?;
        assert!(QuestLog::from_bytes(other, &bytes).is_err());
        Some(())
    });
}

#[test]
fn warmed_events_do_not_allocate() {
    check(|| {
        let def = QuestDef {
            time_limit: Some(1.0e9),
            ..quest(vec![
                objective(Goal::Event(KILL), 1_000_000),
                objective(
                    Goal::Level {
                        key: HERBS,
                        latch: false,
                    },
                    9,
                ),
            ])
        };
        let mut log = QuestLog::new(book(vec![def])?);
        log.accept(QuestId(0)).ok()?;
        let mut sink = Vec::with_capacity(4096);
        let used = measure(|| {
            for turn in 0..64 {
                log.hear(KILL, 1);
                log.set_level(HERBS, turn % 10);
                log.tick(0.5);
                sink.clear();
                log.take_notices(&mut sink);
            }
        });
        assert_eq!(used.count_total, 0);
        Some(())
    });
}

/// A log names its quests, so the signature of the content does not bind it.
#[test]
fn a_log_is_bound_to_names_and_not_to_the_signature() {
    let under = |schema| signed(vec![quest(vec![objective(Goal::Event(KILL), 1)])], schema);
    check(|| {
        let shared = under(6)?;
        let mut log = QuestLog::new(Rc::clone(&shared));
        log.accept(QuestId(0)).ok()?;
        let bytes = log.to_bytes().ok()?;
        for schema in [6, 7, 0] {
            let back = QuestLog::from_bytes(under(schema)?, &bytes).ok()?;
            assert_eq!(back.state(QuestId(0)), Some(QuestState::Active));
        }
        Some(())
    });
}

/// The key of an event of the game's own carries a high bit with its row: it must not size the
/// lists of the book by its value, and it must count like any other key, apart from the tags.
#[cfg(feature = "gas")]
#[test]
fn an_event_of_the_game_counts_apart_from_the_tags_and_costs_no_room() {
    check(|| {
        let own = quest_core::gas::Bridge::local_event(1)?;
        assert!(own.is_local());
        let used = measure(|| {
            let _ = book(vec![quest(vec![objective(Goal::Event(own), 2)])]);
        });
        assert!(used.bytes_max < 1_000_000, "{} bytes", used.bytes_max);
        let mut log = QuestLog::new(book(vec![quest(vec![objective(Goal::Event(own), 2)])])?);
        log.accept(QuestId(0)).ok()?;
        // A tag whose number is the row of the event is another event.
        log.hear(EventKey(1), 5);
        assert_eq!(log.progress(QuestId(0), ObjectiveId(0)), Some(0));
        log.hear(own, 2);
        assert!(log.ready(QuestId(0)));
        Some(())
    });
}

#[test]
fn a_hidden_objective_says_so_and_an_unknown_one_does_not() {
    check(|| {
        let secret = ObjectiveDef {
            hidden: true,
            ..objective(Goal::Event(ALARM), 1)
        };
        let shown = objective(Goal::Event(KILL), 1);
        let log = QuestLog::new(book(vec![quest(vec![shown, secret])])?);
        let id = QuestId(0);
        assert!(!log.objective_hidden(id, ObjectiveId(0)));
        assert!(log.objective_hidden(id, ObjectiveId(1)));
        assert!(!log.objective_hidden(id, ObjectiveId(2)));
        assert!(!log.objective_hidden(QuestId(1), ObjectiveId(1)));
        Some(())
    });
}
