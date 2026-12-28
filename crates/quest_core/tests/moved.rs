//! A journal names its quests and objectives, so it is taken by content that changed since.

use quest_core::{
    Abandon, Book, BookBuilder, Condition, EventKey, Goal, LevelKey, LoadError, Mode, ObjectiveDef,
    ObjectiveId, QuestDef, QuestId, QuestLog, QuestState,
};
use snapshot::{SnapshotError, Writer};
use std::rc::Rc;

/// A test whose steps may find nothing fails when one does.
fn check(body: impl FnOnce() -> Option<()>) {
    assert_eq!(body(), Some(()));
}

/// An objective by name, event key and target.
type Step = (&'static str, u32, i32);
/// A quest by name, its objectives and the quest it asks for.
type Row = (&'static str, &'static [Step], Option<&'static str>);

const HUNT: Row = ("Hunt", &[("Wolves", 1, 3), ("Bears", 2, 2)], None);
const REPORT: Row = ("Report", &[("Talk", 3, 1)], Some("Hunt"));

#[derive(Default)]
struct Moved<'a> {
    quests: &'a [(&'a str, &'a str)],
    objectives: &'a [(&'a str, &'a str)],
}

fn book(rows: &[Row], levels: &[&str], signature: u64, moved: &Moved<'_>) -> Option<Rc<Book>> {
    let mut builder = BookBuilder::new();
    let at = |name: &str| rows.iter().position(|row| row.0 == name);
    let mut names = Vec::new();
    let mut steps = Vec::new();
    for (name, objectives, after) in rows {
        let requires = match after {
            Some(other) => vec![Condition::Quest(QuestId(u32::try_from(at(other)?).ok()?))],
            None => Vec::new(),
        };
        let id = builder
            .add(QuestDef {
                requires,
                objectives: objectives
                    .iter()
                    .map(|(_, key, target)| ObjectiveDef {
                        goal: Goal::Event(EventKey(*key)),
                        target: *target,
                        optional: false,
                        hidden: false,
                    })
                    .collect(),
                mode: Mode::All,
                fail_when: Vec::new(),
                time_limit: None,
                abandon: Abandon::Keep,
                repeat_after: None,
                reward: None,
            })
            .ok()?;
        names.push((*name, id));
        steps.push((id, objectives.iter().map(|step| step.0).collect::<Vec<_>>()));
    }
    // A level objective makes each level key one the log keeps.
    let keys = u32::try_from(levels.len()).ok()?;
    let watched = builder
        .add(QuestDef {
            requires: (0..keys)
                .map(|key| Condition::Level {
                    key: LevelKey(key),
                    at_least: 100,
                })
                .collect(),
            objectives: vec![ObjectiveDef {
                goal: Goal::Event(EventKey(99)),
                target: 1,
                optional: false,
                hidden: false,
            }],
            mode: Mode::All,
            fail_when: Vec::new(),
            time_limit: None,
            abandon: Abandon::Keep,
            repeat_after: None,
            reward: None,
        })
        .ok()?;
    names.push(("Gate", watched));
    steps.push((watched, vec!["Never"]));
    let steps: Vec<(QuestId, &[&str])> = steps
        .iter()
        .map(|(id, held)| (*id, held.as_slice()))
        .collect();
    let levels: Vec<(&str, LevelKey)> = levels
        .iter()
        .zip(0..)
        .map(|(name, key)| (*name, LevelKey(key)))
        .collect();
    let book = builder.build().ok()?.with_schema(signature);
    let book = book.with_quest_names(&names).ok()?;
    let book = book.with_objective_names(&steps).ok()?;
    let book = book.with_level_names(&levels).ok()?;
    Some(Rc::new(
        book.with_moved_quests(moved.quests)
            .with_moved_objectives(moved.objectives),
    ))
}

fn quest(book: &Book, name: &str) -> Option<QuestId> {
    (0..u32::try_from(book.len()).ok()?)
        .map(QuestId)
        .find(|id| book.quest_name(*id) == Some(name))
}

/// A quest's state and the count of each of its objectives.
fn standing(log: &QuestLog, name: &str) -> Option<(QuestState, Vec<i32>)> {
    let id = quest(log.book(), name)?;
    let counts = (0..16)
        .map_while(|at| log.progress(id, ObjectiveId(at)))
        .collect();
    Some((log.state(id)?, counts))
}

/// Hunt under way: two wolves of three, both bears, and seven coins.
fn under_way() -> Option<Vec<u8>> {
    let book = book(&[HUNT, REPORT], &["Coins"], 1, &Moved::default())?;
    let mut log = QuestLog::new(Rc::clone(&book));
    log.accept(quest(&book, "Hunt")?).ok()?;
    log.hear(EventKey(1), 2);
    log.hear(EventKey(2), 2);
    log.set_level(LevelKey(0), 7);
    log.to_bytes().ok()
}

#[test]
fn rows_added_at_the_front_keep_every_quest() {
    check(|| {
        let bytes = under_way()?;
        let extra: Row = ("Errand", &[("Bread", 4, 1)], None);
        let hunt: Row = (
            "Hunt",
            &[("Boars", 5, 4), ("Wolves", 1, 3), ("Bears", 2, 2)],
            None,
        );
        let newer = book(
            &[extra, hunt, REPORT],
            &["Health", "Coins"],
            2,
            &Moved::default(),
        )?;
        let log = QuestLog::from_bytes(newer, &bytes).ok()?;
        assert_eq!(standing(&log, "Hunt")?, (QuestState::Active, vec![0, 2, 2]));
        assert_eq!(standing(&log, "Errand")?.0, QuestState::Available);
        assert_eq!(standing(&log, "Report")?.0, QuestState::Locked);
        assert_eq!(log.level(LevelKey(1)), 7);
        Some(())
    });
}

#[test]
fn progress_is_cut_to_a_lower_target_and_what_was_done_stays_done() {
    check(|| {
        let bytes = under_way()?;
        let changed: Row = ("Hunt", &[("Wolves", 1, 1), ("Bears", 2, 9)], None);
        let newer = book(&[changed, REPORT], &["Coins"], 2, &Moved::default())?;
        let log = QuestLog::from_bytes(newer, &bytes).ok()?;
        assert_eq!(standing(&log, "Hunt")?, (QuestState::Active, vec![1, 9]));
        assert!(log.ready(quest(log.book(), "Hunt")?));
        Some(())
    });
}

#[test]
fn a_completed_quest_stays_completed_and_opens_what_asks_for_it() {
    check(|| {
        let old = book(&[HUNT], &[], 1, &Moved::default())?;
        let mut log = QuestLog::new(Rc::clone(&old));
        let hunt = quest(&old, "Hunt")?;
        log.accept(hunt).ok()?;
        log.hear(EventKey(1), 3);
        log.hear(EventKey(2), 2);
        log.turn_in(hunt, |_| Ok::<(), ()>(())).ok()?;
        let bytes = log.to_bytes().ok()?;
        let longer: Row = (
            "Hunt",
            &[("Wolves", 1, 3), ("Bears", 2, 2), ("Boars", 5, 4)],
            None,
        );
        let newer = book(&[REPORT, longer], &[], 2, &Moved::default())?;
        let log = QuestLog::from_bytes(newer, &bytes).ok()?;
        assert_eq!(
            standing(&log, "Hunt")?,
            (QuestState::Completed, vec![3, 2, 0])
        );
        assert_eq!(standing(&log, "Report")?.0, QuestState::Available);
        Some(())
    });
}

#[test]
fn what_the_content_lost_refuses_the_whole_journal_unless_a_row_says_where_it_went() {
    check(|| {
        let bytes = under_way()?;
        let chase: Row = ("Chase", &[("Hounds", 1, 3)], None);
        let newer = book(&[chase], &[], 2, &Moved::default())?;
        let refused = QuestLog::from_bytes(newer, &bytes).err()?;
        let LoadError::Unknown(missing) = &refused else {
            return None;
        };
        assert_eq!(missing, &["quest Hunt", "level Coins"]);
        assert!(refused.to_string().contains("quest Hunt"), "{refused}");
        let partial = Moved {
            quests: &[("Hunt", "Chase")],
            objectives: &[],
        };
        let newer = book(&[chase], &["Coins"], 2, &partial)?;
        assert_eq!(
            QuestLog::from_bytes(newer, &bytes).err()?,
            LoadError::Unknown(vec![
                String::from("objective Hunt/Wolves"),
                String::from("objective Hunt/Bears")
            ])
        );
        let whole = Moved {
            quests: &[("Hunt", "Chase")],
            objectives: &[("Wolves", "Hounds"), ("Bears", "")],
        };
        let newer = book(&[chase], &["Coins"], 2, &whole)?;
        let log = QuestLog::from_bytes(newer, &bytes).ok()?;
        assert_eq!(standing(&log, "Chase")?, (QuestState::Active, vec![2]));
        let gone = Moved {
            quests: &[("Hunt", "")],
            objectives: &[],
        };
        let newer = book(&[chase], &["Coins"], 2, &gone)?;
        let log = QuestLog::from_bytes(newer, &bytes).ok()?;
        assert_eq!(standing(&log, "Chase")?.0, QuestState::Available);
        Some(())
    });
}

/// The form before names: every quest by row number.
fn signed_record(signature: u64, quests: usize) -> Option<Vec<u8>> {
    let mut writer = Writer::new(u32::from_le_bytes(*b"QST1"), 2);
    writer.u64(signature);
    writer.u64(0);
    writer.u32(u32::try_from(quests).ok()?);
    for quest in 0..quests {
        // The first quest is under way with two of its first objective.
        writer.u8(if quest == 0 { 2 } else { 0 });
        for at in 0..16 {
            writer.i64(if quest == 0 && at == 0 { 2 } else { 0 });
        }
        writer.u16(0);
        writer.u64(f64::INFINITY.to_bits());
        writer.bool(false);
    }
    writer.u32(0);
    writer.finish().ok()
}

#[test]
fn a_signed_journal_is_taken_only_under_its_signature_and_rewritten_by_name() {
    check(|| {
        // Hunt, Report and the gate of the levels, which there are none of.
        let old = signed_record(1, 3)?;
        let other = book(&[HUNT, REPORT], &[], 2, &Moved::default())?;
        assert_eq!(
            QuestLog::from_bytes(other, &old).err()?,
            LoadError::Signature
        );
        let same = book(&[HUNT, REPORT], &[], 1, &Moved::default())?;
        let log = QuestLog::from_bytes(same, &old).ok()?;
        let rewritten = log.to_bytes().ok()?;
        let newer = book(&[REPORT, HUNT], &[], 3, &Moved::default())?;
        let log = QuestLog::from_bytes(newer, &rewritten).ok()?;
        assert_eq!(standing(&log, "Hunt")?, (QuestState::Active, vec![2, 0]));
        Some(())
    });
}

#[test]
fn a_damaged_journal_is_refused_and_content_without_names_cannot_save() {
    check(|| {
        let bytes = under_way()?;
        let same = book(&[HUNT, REPORT], &["Coins"], 1, &Moved::default())?;
        for at in 0..bytes.len() {
            let mut damaged = bytes.clone();
            *damaged.get_mut(at)? ^= 0x55;
            let refused = QuestLog::from_bytes(Rc::clone(&same), &damaged).err()?;
            assert!(matches!(refused, LoadError::Record(_)), "{at} {refused:?}");
            assert!(QuestLog::from_bytes(Rc::clone(&same), bytes.get(..at)?).is_err());
        }
        let mut builder = BookBuilder::new();
        builder
            .add(QuestDef {
                requires: Vec::new(),
                objectives: vec![ObjectiveDef {
                    goal: Goal::Event(EventKey(1)),
                    target: 1,
                    optional: false,
                    hidden: false,
                }],
                mode: Mode::All,
                fail_when: Vec::new(),
                time_limit: None,
                abandon: Abandon::Keep,
                repeat_after: None,
                reward: None,
            })
            .ok()?;
        let unnamed = Rc::new(builder.build().ok()?);
        let mut log = QuestLog::new(Rc::clone(&unnamed));
        log.accept(QuestId(0)).ok()?;
        assert_eq!(log.to_bytes(), Err(SnapshotError::Content));
        assert_eq!(
            QuestLog::from_bytes(unnamed, &bytes).err()?,
            LoadError::Unnamed
        );
        Some(())
    });
}
