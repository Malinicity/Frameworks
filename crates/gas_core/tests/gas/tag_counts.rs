use gas_core::tags::{
    Match, TagChange, TagCounts, TagDeclarations, TagError, TagId, TagNotice, TagTable,
};

type Outcome = Result<(), TagError>;

struct Held {
    table: TagTable,
    stunned: TagId,
    burning: TagId,
    status: TagId,
}

fn held() -> Result<Held, TagError> {
    let mut table = TagTable::build(&TagDeclarations::default())?;
    Ok(Held {
        stunned: table.intern("State.Stunned")?,
        burning: table.intern("State.Burning")?,
        status: table.intern("State")?,
        table,
    })
}

#[test]
fn counted_holds_stay_until_last_release() -> Outcome {
    let Held { table, stunned, .. } = held()?;
    let mut counts = TagCounts::with_capacity(4);
    assert_eq!(counts.remove(&table, stunned), TagChange::None);
    assert_eq!(counts.add(&table, stunned), TagChange::Added);
    assert_eq!(counts.add(&table, stunned), TagChange::Incremented);
    assert_eq!(counts.remove(&table, stunned), TagChange::Decremented);
    assert!(counts.has(stunned, Match::Exact));
    assert_eq!(counts.remove(&table, stunned), TagChange::Removed);
    assert!(!counts.has(stunned, Match::Hierarchical));
    counts.add(&table, stunned);
    counts.add(&table, stunned);
    let before = counts.revision();
    assert_eq!(counts.clear(&table, stunned), TagChange::Removed);
    assert_eq!(counts.clear(&table, stunned), TagChange::None);
    assert_eq!(
        counts.revision(),
        before + 1,
        "only a change moves the revision"
    );
    counts.clear_all();
    assert_eq!(counts.revision(), before + 2);
    Ok(())
}

#[test]
fn hierarchical_counts_match_multiset() -> Outcome {
    let Held {
        table,
        stunned,
        burning,
        status,
    } = held()?;
    let mut counts = TagCounts::with_capacity(4);
    counts.add(&table, stunned);
    counts.add(&table, stunned);
    counts.add(&table, burning);
    assert_eq!((counts.count_exact(status), counts.count(status)), (0, 3));
    assert_eq!((counts.count_exact(stunned), counts.count(stunned)), (2, 2));
    assert!(counts.has(status, Match::Hierarchical) && !counts.has(status, Match::Exact));
    assert!(counts.has_all(&[]) && !counts.has_any(&[]));
    assert!(counts.has_all(&[stunned, status]) && counts.has_any(&[status]));
    counts.clear(&table, stunned);
    assert_eq!(counts.count(status), 1);
    let order: Vec<(TagId, u32)> = counts.tags().collect();
    assert_eq!(order, [(burning, 1)]);
    Ok(())
}

fn announced(counts: &mut TagCounts, table: &TagTable, tag: TagId, add: bool) -> Vec<TagNotice> {
    let change = if add {
        counts.add(table, tag)
    } else {
        counts.remove(table, tag)
    };
    let mut notices = Vec::new();
    counts.announce(table, tag, change, |notice| notices.push(notice));
    notices
}

/// The order observed from the original component in Godot 4.8.
#[test]
fn change_order_matches_original() -> Outcome {
    use TagNotice::{
        Added, CountChanged, FamilyCountChanged as Family, FamilyPresenceChanged as Presence,
        Removed,
    };
    let Held {
        table,
        stunned,
        burning,
        status,
    } = held()?;
    let mut counts = TagCounts::with_capacity(4);
    assert_eq!(
        announced(&mut counts, &table, stunned, true),
        [
            Added(stunned),
            CountChanged(stunned, 1),
            Family(stunned, 1),
            Presence(stunned, true),
            Family(status, 1),
            Presence(status, true),
        ]
    );
    assert_eq!(
        announced(&mut counts, &table, stunned, true),
        [
            CountChanged(stunned, 2),
            Family(stunned, 2),
            Family(status, 2)
        ]
    );
    assert_eq!(
        announced(&mut counts, &table, burning, true),
        [
            Added(burning),
            CountChanged(burning, 1),
            Family(burning, 1),
            Presence(burning, true),
            Family(status, 3),
        ]
    );
    announced(&mut counts, &table, stunned, false);
    assert_eq!(
        announced(&mut counts, &table, stunned, false),
        [
            Removed(stunned),
            Family(stunned, 0),
            Presence(stunned, false),
            Family(status, 1),
        ]
    );
    assert_eq!(announced(&mut counts, &table, stunned, false), []);
    Ok(())
}

#[test]
fn an_exact_count_is_reached_one_step_at_a_time() -> Outcome {
    let Held { table, stunned, .. } = held()?;
    let mut counts = TagCounts::with_capacity(4);
    let mut steps = Vec::new();
    assert!(counts.set_exact(&table, stunned, 3, |counts, change| {
        steps.push((change, counts.count_exact(stunned)));
    }));
    assert!(counts.set_exact(&table, stunned, 1, |counts, change| {
        steps.push((change, counts.count_exact(stunned)));
    }));
    assert_eq!(
        steps,
        [
            (TagChange::Added, 1),
            (TagChange::Incremented, 2),
            (TagChange::Incremented, 3),
            (TagChange::Decremented, 2),
            (TagChange::Decremented, 1),
        ]
    );
    Ok(())
}

#[test]
fn a_full_container_refuses_and_changes_nothing() -> Outcome {
    let Held {
        table,
        stunned,
        burning,
        status,
    } = held()?;
    let mut counts = TagCounts::with_capacity(1);
    counts.add(&table, stunned);
    let before = counts.revision();
    assert_eq!(counts.add(&table, burning), TagChange::Refused);
    assert!(!counts.set_exact(&table, burning, 2, |_, _| {}));
    assert_eq!((counts.revision(), counts.count(status)), (before, 1));
    assert_eq!(counts.add(&table, stunned), TagChange::Incremented);
    Ok(())
}
