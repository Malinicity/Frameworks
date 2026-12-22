//! What a bundle brings, and that each receipt of it is spent once.
#![cfg(feature = "gas")]

use gas_core::attributes::{
    AttributeDeclaration, AttributeRef, AttributeRules, ModifierOp, SetDefinition, SetId,
};
use gas_core::effects::{Component, DurationPolicy, EffectDefinition, Modifier, StackingType};
use gas_core::identity::{AttributeId, EntityId};
use gas_core::magnitudes::{Magnitude, Scalable};
use gas_core::tags::{Operator, TagDeclarations, TagId, TagQuery, TagQueryExpression, TagTable};
use gas_core::values::RandomSource;
use gas_core::world::{
    Ability, AbilityCx, AbilityDefinition, EntitySetup, Flow, Limits, World, WorldConfig,
};
use inventory_core::equipment::{Bundle, GrantRefusal, Grants, Kind};
use std::rc::Rc;

const POWER: AttributeId = AttributeId::new(0);

struct Still;

impl RandomSource for Still {
    fn randf(&mut self) -> f32 {
        0.0
    }
}

struct Idle;

impl Ability for Idle {
    fn activate(&self, _: &mut AbilityCx<'_>) -> Flow {
        Flow::Returned
    }
}

#[derive(Debug)]
struct Plain;

impl AttributeRules for Plain {}

struct Scene {
    world: World,
    owner: EntityId,
    shiny: TagId,
    absent: TagId,
}

fn scene() -> Option<Scene> {
    let mut declared = TagDeclarations::default();
    for name in ["Gear.Shiny", "Gear.Absent"] {
        declared.add(name).ok()?;
    }
    let mut table = TagTable::build(&declared).ok()?;
    let (shiny, absent) = (
        table.intern("Gear.Shiny").ok()?,
        table.intern("Gear.Absent").ok()?,
    );
    let mut world = World::new(WorldConfig {
        limits: Limits::default(),
        table,
        random: Box::new(Still),
    })
    .ok()?;
    let set = SetDefinition {
        name: SetId::new(0),
        attributes: vec![AttributeDeclaration {
            id: POWER,
            base: 10.0,
            meta: false,
        }],
        rules: Rc::new(Plain),
    };
    let owner = world
        .spawn(&EntitySetup {
            sets: vec![set.into()],
            ..EntitySetup::default()
        })
        .ok()?;
    Some(Scene {
        world,
        owner,
        shiny,
        absent,
    })
}

fn effect(policy: DurationPolicy, amount: f64) -> EffectDefinition {
    let mut effect = EffectDefinition::new(policy);
    effect.modifiers = vec![Modifier {
        attribute: AttributeRef {
            set: None,
            attribute: POWER,
        },
        operation: ModifierOp::Add,
        magnitude: Magnitude::Scalable(Scalable::flat(amount)),
        channel: 0,
        source_requirements: TagQuery::default(),
        target_requirements: TagQuery::default(),
    }];
    effect
}

/// An effect the owner refuses: it asks for a tag the owner does not hold.
fn refused(scene: &Scene) -> EffectDefinition {
    let mut effect = effect(DurationPolicy::Infinite, 1.0);
    let needs = TagQuery::new(TagQueryExpression {
        operator: Operator::AllOf,
        tags: vec![scene.absent],
        expressions: Vec::new(),
    });
    effect.components.push(Component::Requirements {
        application: needs,
        ongoing: TagQuery::default(),
        removal: TagQuery::default(),
    });
    effect
}

fn power(scene: &Scene) -> Option<f64> {
    scene.world.attributes(scene.owner)?.current(POWER)
}

fn bundle<'a>(
    kind: Kind,
    source: &'a Rc<str>,
    tags: &'a [TagId],
    effects: &'a [Rc<EffectDefinition>],
) -> Bundle<'a> {
    Bundle {
        kind,
        source,
        tags,
        abilities: &[],
        effects,
        by_caller: &[],
    }
}

fn check(body: impl FnOnce() -> Option<()>) {
    assert_eq!(body(), Some(()));
}

#[test]
fn a_late_refusal_undoes_the_tag_and_the_effects_before_it() {
    check(|| {
        let mut scene = scene()?;
        let source: Rc<str> = Rc::from("reward");
        let effects = [
            Rc::new(effect(DurationPolicy::Infinite, 5.0)),
            Rc::new(refused(&scene)),
        ];
        let tags = [scene.shiny];
        let before = (
            power(&scene)?,
            scene.world.tags(scene.owner)?.count(scene.shiny),
        );
        let failed = Grants::bring(
            &mut scene.world,
            scene.owner,
            &bundle(Kind::Reward, &source, &tags, &effects),
        );
        assert_eq!(failed.err(), Some(GrantRefusal::Refused));
        let after = (
            power(&scene)?,
            scene.world.tags(scene.owner)?.count(scene.shiny),
        );
        assert_eq!(before, after);
        Some(())
    });
}

#[test]
fn a_late_refusal_takes_back_the_ability_granted_before_it() {
    check(|| {
        let mut scene = scene()?;
        let source: Rc<str> = Rc::from("reward");
        let abilities = [Rc::new(AbilityDefinition::new(Rc::new(|| {
            Some(Box::new(Idle) as Box<dyn Ability>)
        })))];
        let effects = [Rc::new(refused(&scene))];
        let brought = Bundle {
            abilities: &abilities,
            ..bundle(Kind::Reward, &source, &[], &effects)
        };
        // Alone, the ability is brought and taken away: the refusal below comes after it.
        let alone = Bundle {
            effects: &[],
            ..brought
        };
        let receipt = Grants::bring(&mut scene.world, scene.owner, &alone).ok()?;
        assert_eq!(scene.world.abilities(scene.owner).count(), 1);
        receipt.undo(&mut scene.world).ok()?;
        let failed = Grants::bring(&mut scene.world, scene.owner, &brought);
        assert_eq!(failed.err(), Some(GrantRefusal::Refused));
        assert_eq!(scene.world.abilities(scene.owner).count(), 0);
        Some(())
    });
}

#[test]
fn an_instant_effect_before_another_step_is_refused_before_anything_changes() {
    check(|| {
        let mut scene = scene()?;
        let source: Rc<str> = Rc::from("reward");
        let effects = [
            Rc::new(effect(DurationPolicy::Instant, 5.0)),
            Rc::new(effect(DurationPolicy::Infinite, 1.0)),
        ];
        let before = power(&scene)?;
        let failed = Grants::bring(
            &mut scene.world,
            scene.owner,
            &bundle(Kind::Reward, &source, &[], &effects),
        );
        assert_eq!(failed.err(), Some(GrantRefusal::InvalidBundle));
        assert_eq!(power(&scene)?, before);
        // One instant effect at the end is a reward that can be paid.
        let effects = [
            Rc::new(effect(DurationPolicy::Infinite, 1.0)),
            Rc::new(effect(DurationPolicy::Instant, 5.0)),
        ];
        let paid = Grants::bring(
            &mut scene.world,
            scene.owner,
            &bundle(Kind::Reward, &source, &[], &effects),
        )
        .ok()?;
        paid.commit_permanent();
        assert_eq!(power(&scene)?, before + 6.0);
        Some(())
    });
}

#[test]
fn what_cannot_be_taken_away_cannot_be_worn_or_merged() {
    check(|| {
        let mut scene = scene()?;
        let source: Rc<str> = Rc::from("kit");
        let mut stacks = effect(DurationPolicy::Infinite, 1.0);
        stacks.stacking.kind = StackingType::AggregateByTarget;
        let mut cued = effect(DurationPolicy::Infinite, 1.0);
        cued.period = 1.0;
        let before = power(&scene)?;
        for what in [
            effect(DurationPolicy::Duration, 1.0),
            effect(DurationPolicy::Instant, 1.0),
            stacks.clone(),
            cued,
        ] {
            let effects = [Rc::new(what)];
            let refused = Grants::bring(
                &mut scene.world,
                scene.owner,
                &bundle(Kind::Worn, &source, &[], &effects),
            );
            assert_eq!(refused.err(), Some(GrantRefusal::InvalidBundle));
        }
        // A reward does not merge into a stack of another source either.
        let effects = [Rc::new(stacks)];
        let refused = Grants::bring(
            &mut scene.world,
            scene.owner,
            &bundle(Kind::Reward, &source, &[], &effects),
        );
        assert_eq!(refused.err(), Some(GrantRefusal::InvalidBundle));
        assert_eq!(power(&scene)?, before);
        Some(())
    });
}

#[test]
fn undoing_one_receipt_leaves_the_other_and_a_tag_both_added_stays_until_the_last() {
    check(|| {
        let mut scene = scene()?;
        let (a, b): (Rc<str>, Rc<str>) = (Rc::from("a"), Rc::from("b"));
        let tags = [scene.shiny];
        let (first, second) = (
            [Rc::new(effect(DurationPolicy::Infinite, 2.0))],
            [Rc::new(effect(DurationPolicy::Infinite, 3.0))],
        );
        let base = power(&scene)?;
        let one = Grants::bring(
            &mut scene.world,
            scene.owner,
            &bundle(Kind::Worn, &a, &tags, &first),
        )
        .ok()?;
        let two = Grants::bring(
            &mut scene.world,
            scene.owner,
            &bundle(Kind::Worn, &b, &tags, &second),
        )
        .ok()?;
        assert_eq!(power(&scene)?, base + 5.0);
        two.undo(&mut scene.world).ok()?;
        assert_eq!(power(&scene)?, base + 2.0);
        assert_eq!(scene.world.tags(scene.owner)?.count(scene.shiny), 1);
        one.undo(&mut scene.world).ok()?;
        assert_eq!(power(&scene)?, base);
        assert_eq!(scene.world.tags(scene.owner)?.count(scene.shiny), 0);
        Some(())
    });
}
