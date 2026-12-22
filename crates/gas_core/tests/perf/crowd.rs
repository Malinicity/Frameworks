//! One owner among many effects of its own: what a tag change, a stacking application and an
//! immunity cost, each with and without something that matches.

use super::report::{Case, ROUNDS, Report};
use super::{APPLY_P50_NS, done, field_with};
use gas_core::effects::{
    ApplicationStatus, Component, DurationPolicy, EffectDefinition, EffectQuery, Stacking,
    StackingType,
};
use gas_core::identity::EntityId;
use gas_core::tags::{Operator, TagId, TagQuery, TagQueryExpression};
use gas_core::world::World;
use std::rc::Rc;
use std::time::Instant;

/// How many other effects one owner holds.
const DENSITIES: [usize; 3] = [16, 128, 1_000];
const OBSERVATIONS: usize = ROUNDS * 5;
const LIMIT: f64 = APPLY_P50_NS * 5.0;

fn wants(tag: TagId) -> TagQuery {
    TagQuery::new(TagQueryExpression {
        operator: Operator::AnyOf,
        tags: vec![tag],
        expressions: Vec::new(),
    })
}

fn infinite(components: Vec<Component>) -> Rc<EffectDefinition> {
    let mut made = EffectDefinition::new(DurationPolicy::Infinite);
    made.components = components;
    Rc::new(made)
}

fn requiring(ongoing: TagId) -> Rc<EffectDefinition> {
    infinite(vec![Component::Requirements {
        application: TagQuery::default(),
        ongoing: wants(ongoing),
        removal: TagQuery::default(),
    }])
}

/// An owner holding `others` effects, each of a definition of its own made by `of`.
fn owner(
    others: usize,
    of: impl Fn([TagId; 3]) -> Rc<EffectDefinition>,
) -> Result<(World, EntityId, [TagId; 3]), String> {
    let room = u16::try_from(others + 8).map_err(|why| why.to_string())?;
    let mut held = field_with(1, room).ok_or("the world did not build")?;
    let owner = *held.entities.first().ok_or("no owner")?;
    for _ in 0..others {
        let crowd = of(held.spare);
        if held.world.apply(owner, None, &crowd, 1.0).handle.is_none() {
            return Err("the crowd did not fit".to_owned());
        }
    }
    Ok((held.world, owner, held.spare))
}

fn note(report: &mut Report, name: &str, crowd: usize, taken: &[u128]) -> Result<(), String> {
    if taken.len() != OBSERVATIONS {
        return Err([name, ": an operation did not do its work"].concat());
    }
    let case = Case {
        name,
        crowd,
        operations_per_sample: 1,
        taken,
    };
    report.note(case, LIMIT)
}

/// Every effect of the crowd requires a tag that does not change, and one more the tag that does.
#[test]
#[ignore = "timing run; use --release"]
fn tag_changes_among_requiring_effects_stay_in_budget() -> Result<(), String> {
    let mut report = Report::new();
    for others in DENSITIES {
        let (mut world, owner, [wanted, _, nobody]) =
            owner(others, |[_, unrelated, _]| requiring(unrelated))?;
        let dependent = requiring(wanted);
        let waiting = world.apply(owner, None, &dependent, 1.0).handle;
        let waiting = waiting.ok_or("the dependent did not fit")?;
        let waits = |world: &World| world.effect(waiting).map(|one| one.inhibited());
        let (mut flips, mut misses) = (Vec::new(), Vec::new());
        for _ in 0..OBSERVATIONS {
            let started = Instant::now();
            world.add_tag(owner, wanted);
            let spent = started.elapsed().as_nanos();
            flips.extend(done(spent, waits(&world) == Some(false)));
            world.remove_tag(owner, wanted);
            let started = Instant::now();
            world.add_tag(owner, nobody);
            let spent = started.elapsed().as_nanos();
            misses.extend(done(spent, waits(&world) == Some(true)));
            world.remove_tag(owner, nobody);
        }
        // Keeping the file by tag costs on the way in and on the way out.
        let (mut arriving, mut leaving) = (Vec::new(), Vec::new());
        let initial = world.effects(owner).len();
        for _ in 0..OBSERVATIONS {
            let started = Instant::now();
            let handle = world.apply(owner, None, &dependent, 1.0).handle;
            let spent = started.elapsed().as_nanos();
            let handle = handle.ok_or("the second dependent did not apply")?;
            arriving.extend(done(spent, world.effects(owner).len() == initial + 1));
            let started = Instant::now();
            let removed = world.remove_effect(handle, None).is_ok();
            let spent = started.elapsed().as_nanos();
            leaving.extend(done(
                spent,
                removed && world.effects(owner).len() == initial,
            ));
        }
        note(&mut report, "tag_flips_one_dependent", others, &flips)?;
        note(&mut report, "tag_nobody_names", others, &misses)?;
        note(&mut report, "apply_requiring", others, &arriving)?;
        note(&mut report, "remove_requiring", others, &leaving)?;
    }
    report.keep("requirements")
}

/// A stacking effect applied with nothing to join and again with the one to join at the end of the
/// list, among effects of other definitions, and an effect that does not stack as the control.
#[test]
#[ignore = "timing run; use --release"]
fn applying_and_stacking_among_unrelated_effects_stays_in_budget() -> Result<(), String> {
    let mut report = Report::new();
    let mut stacking = EffectDefinition::new(DurationPolicy::Infinite);
    stacking.stacking = Stacking {
        kind: StackingType::AggregateByTarget,
        ..Stacking::default()
    };
    let stacking = Rc::new(stacking);
    let plain = infinite(Vec::new());
    for others in DENSITIES {
        let (mut world, owner, _) = owner(others, |_| infinite(Vec::new()))?;
        let initial = world.effects(owner).len();
        let (mut misses, mut hits) = (Vec::new(), Vec::new());
        let (mut leaving, mut controls) = (Vec::new(), Vec::new());
        for _ in 0..OBSERVATIONS {
            let started = Instant::now();
            let first = world.apply(owner, None, &stacking, 1.0).handle;
            let spent = started.elapsed().as_nanos();
            let first = first.ok_or("the stack did not start")?;
            misses.extend(done(spent, world.effects(owner).len() == initial + 1));
            let started = Instant::now();
            let again = world.apply(owner, None, &stacking, 1.0).handle;
            let spent = started.elapsed().as_nanos();
            // A hit joins the effect of the miss: one effect with two stacks.
            let joined = again == Some(first)
                && world.effects(owner).len() == initial + 1
                && world.effect(first).map(|one| one.stack_count()) == Some(2);
            hits.extend(done(spent, joined));
            let started = Instant::now();
            let removed = world.remove_effect(first, None).is_ok();
            let spent = started.elapsed().as_nanos();
            leaving.extend(done(
                spent,
                removed && world.effects(owner).len() == initial,
            ));
            let started = Instant::now();
            let control = world.apply(owner, None, &plain, 1.0).handle;
            let spent = started.elapsed().as_nanos();
            let removed = control.is_some_and(|one| world.remove_effect(one, None).is_ok());
            controls.extend(done(
                spent,
                removed && world.effects(owner).len() == initial,
            ));
        }
        note(&mut report, "stack_miss", others, &misses)?;
        note(&mut report, "stack_hit_at_end", others, &hits)?;
        note(&mut report, "apply_without_stacking", others, &controls)?;
        note(&mut report, "remove_stacking", others, &leaving)?;
    }
    report.keep("density")
}

/// One ward among the crowd: an effect that carries the tag it names is kept out, one that carries
/// another is let in.
#[test]
#[ignore = "timing run; use --release"]
fn immunity_with_and_without_a_match_stays_in_budget() -> Result<(), String> {
    let mut report = Report::new();
    for others in DENSITIES {
        let (mut world, owner, [wanted, unrelated, _]) = owner(others, |_| infinite(Vec::new()))?;
        let ward = infinite(vec![Component::Immunity(EffectQuery {
            asset_tags: wants(wanted),
            ..EffectQuery::default()
        })]);
        if world.apply(owner, None, &ward, 1.0).handle.is_none() {
            return Err("the ward did not fit".to_owned());
        }
        let initial = world.effects(owner).len();
        let kept_out = infinite(vec![Component::AssetTags(vec![wanted])]);
        let let_in = infinite(vec![Component::AssetTags(vec![unrelated])]);
        let (mut refused, mut admitted) = (Vec::new(), Vec::new());
        for _ in 0..OBSERVATIONS {
            let started = Instant::now();
            let answer = world.apply(owner, None, &kept_out, 1.0);
            let spent = started.elapsed().as_nanos();
            let held = world.effects(owner).len() == initial;
            refused.extend(done(
                spent,
                answer.status == ApplicationStatus::Immune && held,
            ));
            let started = Instant::now();
            let handle = world.apply(owner, None, &let_in, 1.0).handle;
            let spent = started.elapsed().as_nanos();
            let removed = handle.is_some_and(|one| world.remove_effect(one, None).is_ok());
            admitted.extend(done(
                spent,
                removed && world.effects(owner).len() == initial,
            ));
        }
        note(&mut report, "apply_immune", others, &refused)?;
        note(&mut report, "apply_past_a_ward", others, &admitted)?;
    }
    report.keep("immunity")
}
