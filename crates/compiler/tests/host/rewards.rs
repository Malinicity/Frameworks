//! A reward takes and gives several kinds of item: the columns of its row, and
//! after them its rows of the table `RewardItem`.

use super::{sample, signatures, tables, whole, written};
use tables::{Said, add, text};
use visual::semantic::Symbols;

type Outcome = Result<(), Box<dyn std::error::Error>>;

/// The sample with the rows of `RewardItem` given.
fn with(rows: &[(&str, Said)]) -> Symbols {
    let mut symbols = sample();
    add(
        &mut symbols,
        10,
        "RewardItem",
        &[
            ("Reward", text("")),
            ("Side", text("")),
            ("Item", text("")),
            ("Count", whole(1)),
        ],
        rows,
    );
    symbols
}

fn row<'a>(reward: &str, side: &str, item: &str, count: i64) -> Said<'a> {
    vec![
        ("Reward", text(reward)),
        ("Side", text(side)),
        ("Item", text(item)),
        ("Count", whole(count)),
    ]
}

#[test]
fn the_rows_of_a_reward_are_paid_after_its_columns() -> Outcome {
    let source = written(&with(&[
        ("a", row("paid", "Take", "sword", 1)),
        ("b", row("paid", "Give", "sword", 2)),
        ("c", row("paid", "Give", "herb", 4)),
    ]))?;
    for line in [
        "take: vec![inventory_core::Need { proto: HERB, count: 3 }, inventory_core::Need { proto: SWORD, count: 1 }],",
        "give: vec![stock.offer(POTION, 2)?, stock.offer(SWORD, 2)?, stock.offer(HERB, 4)?],",
    ] {
        assert!(source.contains(line), "{line}\n{source}");
    }
    Ok(())
}

#[test]
fn rows_alone_give_what_the_columns_leave_empty() -> Outcome {
    let mut symbols = with(&[("a", row("paid", "Give", "sword", 1))]);
    for held in &mut symbols.contents {
        if let visual::semantic::Held::Table(table) = &mut held.what
            && &*held.name == "Reward"
            && let Some(paid) = table.rows.first_mut()
            && let visual::graph::Literal::Record { fields, .. } = &mut paid.value
        {
            *fields = Box::default();
        }
    }
    let source = written(&symbols)?;
    for line in [
        "let stock = inventory_core::Inventory::new(",
        "take: Vec::new(),",
        "give: vec![stock.offer(SWORD, 1)?],",
    ] {
        assert!(source.contains(line), "{line}\n{source}");
    }
    Ok(())
}

/// A project with no such rows is written as before, so its saves still load; a row
/// changes what the quest log is signed with, and not what the bag is.
#[test]
fn only_rows_change_what_is_written() -> Outcome {
    assert_eq!(written(&with(&[]))?, written(&sample())?);
    let [items, quests] = signatures(&sample())?;
    let [same, moved] = signatures(&with(&[("a", row("paid", "Give", "sword", 1))]))?;
    assert_eq!(same, items);
    assert_ne!(moved, quests);
    Ok(())
}

#[test]
fn a_row_that_pays_nothing_real_is_refused() {
    for (said, word) in [
        (row("lost", "Give", "sword", 1), "table of rewards"),
        (row("", "Give", "sword", 1), "needs the reward"),
        (row("paid", "Give", "shield", 1), "table of items"),
        (row("paid", "Give", "", 1), "needs the item"),
        (row("paid", "Both", "sword", 1), "Take or Give"),
        (row("paid", "Take", "sword", 0), "from 1"),
        // The column of the reward already says how many potions it gives.
        (row("paid", "Give", "potion", 1), "once"),
    ] {
        let refused = compiler::content(&with(&[("a", said)]));
        assert!(
            matches!(refused, Err(why) if why.contains(word)),
            "{word}: {refused:?}"
        );
    }
    let twice = with(&[
        ("a", row("paid", "Give", "sword", 1)),
        ("b", row("paid", "Give", "sword", 2)),
    ]);
    let refused = compiler::content(&twice);
    assert!(
        matches!(refused, Err(why) if why.contains("once")),
        "{refused:?}"
    );
    let mut bare = with(&[("a", row("paid", "Give", "sword", 1))]);
    bare.contents.retain(|held| &*held.name != "Reward");
    bare.structures.retain(|held| &*held.name != "Reward");
    for held in &mut bare.contents {
        if let visual::semantic::Held::Table(table) = &mut held.what
            && &*held.name == "Quest"
        {
            table.rows.iter_mut().for_each(|row| {
                if let visual::graph::Literal::Record { fields, .. } = &mut row.value {
                    *fields = Box::default();
                }
            });
        }
    }
    let refused = compiler::content(&bare);
    assert!(
        matches!(refused, Err(why) if why.contains("table of rewards")),
        "{refused:?}"
    );
}
