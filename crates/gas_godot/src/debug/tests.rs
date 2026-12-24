use super::pages::{Page, Row, Watched};
use gas_core::identity::{AbilityHandle, EntityId};
use gas_core::tags::{TagDeclarations, TagTable};
use gas_core::values::RandomSource;
use gas_core::world::{
    Ability, AbilityCx, AbilityDefinition, ActivationContext, EntitySetup, Flow, GrantOptions,
    Limits, World, WorldConfig,
};
use std::rc::Rc;

struct Still;

impl RandomSource for Still {
    fn randf(&mut self) -> f32 {
        0.0
    }
}

/// An ability that stays active.
struct Held;

impl Ability for Held {
    fn activate(&self, _: &mut AbilityCx<'_>) -> Flow {
        Flow::Waiting
    }
}

fn granted() -> Option<(World, EntityId, AbilityHandle)> {
    let table = TagTable::build(&TagDeclarations::default()).ok()?;
    let mut world = World::new(WorldConfig {
        limits: Limits {
            entities: 1,
            ..Limits::default()
        },
        table,
        random: Box::new(Still),
    })
    .ok()?;
    let actor = world.spawn(&EntitySetup::default()).ok()?;
    let factory = Rc::new(|| Some(Box::new(Held) as Box<dyn Ability>));
    let mut definition = AbilityDefinition::new(factory);
    definition.name = "Dash".to_owned();
    let handle = world
        .grant(actor, &Rc::new(definition), GrantOptions::default())
        .ok()?;
    Some((world, actor, handle))
}

fn shown(page: Page, world: &World, actor: EntityId) -> Vec<(String, bool)> {
    let watched = Watched::default();
    let seen = world.observe(actor);
    let rows = seen.map(|seen| page.rows(&seen, world, None, &watched));
    let said = |row: &Row| (row.said(), row.notable);
    rows.iter().flatten().map(said).collect()
}

fn row(said: &str, notable: bool) -> Vec<(String, bool)> {
    vec![(said.to_owned(), notable)]
}

#[test]
fn each_live_run_is_a_row_of_the_scopes_page() -> Result<(), &'static str> {
    let (mut world, actor, handle) = granted().ok_or("no rig")?;
    assert!(Page::parse("scopes") == Some(Page::Scopes));
    assert!(shown(Page::Scopes, &world, actor).is_empty());

    let started = world.try_activate(handle, ActivationContext::default());
    assert!(started.is_ok());
    let unpaid = row("Dash | run 1 | not committed | 0 waiting", false);
    assert_eq!(shown(Page::Scopes, &world, actor), unpaid);

    world.commit_ability(handle);
    let paid = row("Dash | run 1 | committed | 0 waiting", false);
    assert_eq!(shown(Page::Scopes, &world, actor), paid);
    Ok(())
}

#[test]
fn an_ability_shows_what_it_was_answered_last() -> Result<(), &'static str> {
    let (mut world, actor, handle) = granted().ok_or("no rig")?;
    let page = Page::Abilities;
    let untried = row("Dash | 1 | ready | ready | -", false);
    assert_eq!(shown(page, &world, actor), untried);

    let started = world.try_activate(handle, ActivationContext::default());
    assert!(started.is_ok());
    let success = row("Dash | 1 | running x1 | ready | SUCCESS", false);
    assert_eq!(shown(page, &world, actor), success);

    let again = world.try_activate(handle, ActivationContext::default());
    assert!(again.is_err());
    let refused = row("Dash | 1 | running x1 | ready | ALREADY_ACTIVE", true);
    assert_eq!(shown(page, &world, actor), refused);
    Ok(())
}
