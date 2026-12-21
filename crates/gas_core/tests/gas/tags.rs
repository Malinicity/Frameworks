use gas_core::tags::{
    Operator, Resolution, TagCounts, TagDeclarations, TagError, TagId, TagQuery,
    TagQueryExpression, TagTable, format_tag, is_valid_tag,
};

type Outcome = Result<(), TagError>;

#[test]
fn unknown_tag_name_is_accepted_and_hierarchical() -> Outcome {
    let mut table = TagTable::build(&TagDeclarations::default())?;
    let deep = table.intern("Status.Stunned.Hard")?;
    let parent = table.intern("Status.Stunned")?;
    let root = table.intern("Status")?;
    assert_eq!(table.intern("Status.Stunned.Hard")?, deep);
    assert_eq!(table.name(parent), Some("Status.Stunned"));
    assert!(table.is_a(deep, root) && table.is_a(deep, parent) && table.is_a(deep, deep));
    assert!(!table.is_a(root, deep));
    let longer = table.intern("Status.Stunning")?;
    assert!(!table.is_a(longer, parent), "a prefix is not a parent");
    assert_eq!(table.intern(""), Err(TagError::Empty));
    Ok(())
}

#[test]
fn redirect_resolves_chain() {
    let mut declared = TagDeclarations::default();
    declared.redirect("Old", "New");
    declared.redirect("New", "Newer");
    declared.redirect("Into", "Loop");
    declared.redirect("Loop", "Back");
    declared.redirect("Back", "Loop");
    let table = [
        ("Old", Resolution::Renamed("Newer")),
        ("New", Resolution::Renamed("Newer")),
        ("Other", Resolution::Unchanged("Other")),
        ("Loop", Resolution::Cyclic("Loop")),
        ("Into", Resolution::Cyclic("Into")),
    ];
    for (name, expected) in table {
        assert_eq!(declared.resolve(name), expected, "{name}");
    }
}

#[test]
fn redirect_past_the_limit_is_not_followed() {
    let chain = |hops: usize| {
        let mut declared = TagDeclarations::default();
        for step in 0..hops {
            let from = ["T", &step.to_string()].concat();
            let to = ["T", &(step + 1).to_string()].concat();
            declared.redirect(&from, &to);
        }
        declared
    };
    assert_eq!(chain(64).resolve("T0").name(), "T64");
    let past = chain(65);
    assert_eq!(past.resolve("T0"), Resolution::TooDeep("T0"));
}

#[test]
fn an_old_name_is_interned_as_the_new_one() -> Outcome {
    let mut declared = TagDeclarations::default();
    declared.redirect("Status.Old", "Status.New");
    let mut table = TagTable::build(&declared)?;
    assert_eq!(table.intern("Status.Old")?, table.intern("Status.New")?);
    Ok(())
}

#[test]
fn declarations_format_refuse_and_list() -> Outcome {
    assert_eq!(
        format_tag("event.damage.critChance"),
        "Event.Damage.CritChance"
    );
    assert_eq!(format_tag("a..b"), "A..B");
    let mut declared = TagDeclarations::default();
    assert_eq!(
        declared.add("  status.stunned "),
        Ok(String::from("Status.Stunned"))
    );
    let refused = [
        ("", TagError::Empty),
        ("   ", TagError::Empty),
        ("1Leading", TagError::Malformed),
        ("has space", TagError::Malformed),
        ("has-dash", TagError::Malformed),
        ("a..b", TagError::Malformed),
        ("status.stunned", TagError::Duplicate),
    ];
    for (name, error) in refused {
        assert_eq!(declared.add(name), Err(error), "{name:?}");
    }
    assert!(!is_valid_tag("status"), "the validator repairs nothing");
    declared.add("Status.Burning")?;
    declared.add("Statuses")?;
    assert!(declared.has("Status.Stunned") && !declared.has("Status"));
    let children: Vec<&str> = declared.children("Status").collect();
    assert_eq!(children, ["Status.Burning", "Status.Stunned"]);
    assert!(declared.remove("Status.Burning") && !declared.remove("Status.Burning"));
    Ok(())
}

#[test]
fn restriction_refuses_tag() -> Outcome {
    let mut declared = TagDeclarations::default();
    declared.restrict("Lyra", "LyraPlugin");
    declared.restrict("Lyra.Ability", "TheAbilityTeam");
    let owners = [
        ("Lyra", Some("LyraPlugin")),
        ("Lyra.Camera", Some("LyraPlugin")),
        ("Lyra.Ability.Dash", Some("TheAbilityTeam")),
        ("Lyrate", None),
    ];
    for (name, owner) in owners {
        assert_eq!(declared.owner_of(name), owner, "{name}");
    }
    assert_eq!(
        declared.add("Lyra.Ability.Sprint"),
        Err(TagError::Owned(String::from("TheAbilityTeam")))
    );
    assert!(!declared.has("Lyra.Ability.Sprint"));
    Ok(())
}

struct Letters {
    table: TagTable,
    ids: [TagId; 4],
}

fn letters() -> Result<Letters, TagError> {
    let mut table = TagTable::build(&TagDeclarations::default())?;
    let ids = [
        table.intern("A")?,
        table.intern("B")?,
        table.intern("C")?,
        table.intern("D")?,
    ];
    Ok(Letters { table, ids })
}

fn node(
    operator: Operator,
    tags: &[TagId],
    children: Vec<TagQueryExpression>,
) -> TagQueryExpression {
    TagQueryExpression {
        operator,
        tags: tags.to_vec(),
        expressions: children,
    }
}

#[test]
fn queries_match_table() -> Outcome {
    let Letters {
        table,
        ids: [a, b, c, d],
    } = letters()?;
    // ((A and B) or C) and not D
    let both = node(Operator::AllOf, &[a, b], Vec::new());
    let either = node(Operator::AnyOf, &[c], vec![both]);
    let without = node(Operator::NoneOf, &[d], Vec::new());
    let query = TagQuery::new(node(Operator::AllOf, &[], vec![either, without]));
    let worked = [
        (vec![a, b], true),
        (vec![c], true),
        (vec![a], false),
        (vec![c, d], false),
    ];
    for (held, expected) in worked {
        assert_eq!(query.matches_tags(&table, &held), expected, "{held:?}");
    }
    let nothing = [
        (Operator::AllOf, true),
        (Operator::AnyOf, false),
        (Operator::NoneOf, true),
    ];
    for (operator, expected) in nothing {
        let query = TagQuery::new(node(operator, &[], Vec::new()));
        assert_eq!(query.matches_tags(&table, &[a]), expected, "{operator:?}");
    }
    let mut counts = TagCounts::with_capacity(4);
    counts.add(&table, c);
    assert!(query.matches(&counts));
    counts.add(&table, d);
    assert!(!query.matches(&counts));
    Ok(())
}

#[test]
fn empty_query_depends_on_context() -> Outcome {
    let Letters { table, .. } = letters()?;
    let empty = TagQuery::default();
    assert!(empty.is_empty());
    assert!(
        empty.matches_tags(&table, &[]),
        "asked directly it matches anything"
    );
    assert!(
        !empty.matches_configured(&TagCounts::with_capacity(1)),
        "unconfigured"
    );
    Ok(())
}

#[test]
fn query_validation_names_the_malformed_tag() -> Outcome {
    let mut table = TagTable::build(&TagDeclarations::default())?;
    let good = table.intern("Good.Tag")?;
    let bad = table.intern("bad tag")?;
    let fine = TagQuery::new(node(Operator::AllOf, &[good], Vec::new()));
    assert_eq!(fine.validate(&table), Ok(()));
    assert_eq!(TagQuery::default().validate(&table), Ok(()));
    let inner = node(Operator::AnyOf, &[bad], Vec::new());
    let nested = TagQuery::new(node(Operator::AllOf, &[good], vec![inner]));
    assert_eq!(nested.validate(&table), Err(bad));
    Ok(())
}
