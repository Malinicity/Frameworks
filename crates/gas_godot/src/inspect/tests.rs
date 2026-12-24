use super::page::Page;
use super::read;
use super::receipts::Receipts;
use gas_core::attributes::{AttributeDeclaration, SetDefinition, SetId};
use gas_core::effects::{Component, DurationPolicy, EffectDefinition};
use gas_core::identity::{AbilityHandle, AttributeId, EntityId};
use gas_core::tags::{TagDeclarations, TagTable};
use gas_core::values::RandomSource;
use gas_core::world::{
    Ability, AbilityCx, AbilityDefinition, ActivationContext, EntitySetup, Flow, GrantOptions,
    Limits, Listener, Notice, World, WorldConfig,
};
use std::cell::RefCell;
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

#[derive(Default)]
struct Ear(RefCell<Receipts>);

impl Listener for Ear {
    fn notify(&self, world: &mut World, entity: EntityId, notice: &Notice) {
        self.0.borrow_mut().heard(world, None, entity, notice);
    }
}

struct Rig {
    world: World,
    actor: EntityId,
    dash: AbilityHandle,
    ear: Rc<Ear>,
}

fn rig() -> Option<Rig> {
    let mut table = TagTable::build(&TagDeclarations::default()).ok()?;
    let mark = table.intern("Cooldown.Dash").ok()?;
    let mut world = World::new(WorldConfig {
        limits: Limits::default(),
        table,
        random: Box::new(Still),
    })
    .ok()?;
    let health = AttributeDeclaration {
        id: AttributeId::new(3),
        base: 100.0,
        meta: false,
    };
    let set = SetDefinition {
        name: SetId::new(0),
        attributes: vec![health],
        rules: Rc::new(Unruled),
    };
    let actor = world
        .spawn(&EntitySetup {
            sets: vec![set.into()],
            ..EntitySetup::default()
        })
        .ok()?;
    let ear = Rc::new(Ear::default());
    world.listen(actor, ear.clone());
    let mut cooldown = EffectDefinition::new(DurationPolicy::Duration);
    cooldown.duration = 5.0;
    cooldown.components = vec![Component::TargetTags(vec![mark])];
    let factory = Rc::new(|| Some(Box::new(Held) as Box<dyn Ability>));
    let mut definition = AbilityDefinition::new(factory);
    definition.name = "Dash".to_owned();
    definition.cooldown_effect = Some(Rc::new(cooldown));
    let dash = world
        .grant(actor, &Rc::new(definition), GrantOptions::default())
        .ok()?;
    Some(Rig {
        world,
        actor,
        dash,
        ear,
    })
}

#[derive(Debug)]
struct Unruled;

impl gas_core::attributes::AttributeRules for Unruled {}

fn read(rig: &Rig, capacity: usize) -> String {
    let mut page = Page::new(capacity);
    let receipts = rig.ear.0.borrow().of(rig.actor);
    read::lists(&mut page, &rig.world, None, rig.actor, receipts);
    page.into_text()
}

/// The rows of the list `code`, their cells apart at bars.
fn rows(text: &str, code: &str) -> Vec<String> {
    let held = text.lines().filter_map(|line| line.split_once('\t'));
    let of_code = held.filter(|(found, _)| *found == code);
    of_code.map(|(_, cells)| cells.replace('\t', "|")).collect()
}

#[test]
fn a_reading_says_what_a_system_holds_and_was_answered() -> Result<(), &'static str> {
    let mut rig = rig().ok_or("no rig")?;
    let started = rig
        .world
        .try_activate(rig.dash, ActivationContext::default());
    assert!(started.is_ok());
    rig.world.commit_ability(rig.dash);
    let again = rig
        .world
        .try_activate(rig.dash, ActivationContext::default());
    assert!(again.is_err());

    let text = read(&rig, 4096);
    assert_eq!(rows(&text, "A"), ["3|100|100"]);
    assert_eq!(rows(&text, "G"), ["Dash|1|running x1|5s|ALREADY_ACTIVE"]);
    assert_eq!(rows(&text, "C"), ["Dash|5s|Cooldown.Dash"]);
    assert_eq!(rows(&text, "W"), ["Dash|run 1|committed|0 waiting"]);
    assert_eq!(rows(&text, "E").len(), 1);
    let tag = rows(&text, "T");
    assert!(tag.iter().any(|row| row.starts_with("Cooldown.Dash|1|")));
    let receipts = rows(&text, "R");
    assert_eq!(
        receipts.first().map(String::as_str),
        Some("activation refused|Dash|ALREADY_ACTIVE")
    );
    assert!(receipts.iter().any(|row| row == "commit|Dash|paid"));
    assert!(receipts.iter().any(|row| row == "activated|Dash|run 1"));
    assert!(rows(&text, "+").is_empty(), "{text}");
    Ok(())
}

#[test]
fn what_does_not_fit_is_counted_and_the_reading_stays_within_its_room() {
    let many = (0..40).map(|number| vec![number.to_string(), "x".repeat(20)]);
    let mut page = Page::new(256);
    page.list("A", 1, 64, 40, many);
    let text = page.into_text();
    assert!(text.len() <= 256, "{}", text.len());
    let kept = rows(&text, "A").len();
    assert!(kept > 0 && kept < 40, "{kept}");
    assert_eq!(
        rows(&text, "+"),
        [["A|", &(40 - kept).to_string()].concat()]
    );
}

#[test]
fn a_cell_neither_breaks_its_row_nor_grows_without_end() {
    let mut page = Page::new(1024);
    let cells = vec!["a\tb\nc".to_owned(), "é".repeat(100)];
    page.list("R", 1, 4, 1, [cells]);
    let text = page.into_text();
    let expected = ["a b c|", &"é".repeat(48), "…"].concat();
    assert_eq!(rows(&text, "R"), [expected]);
}

#[test]
fn only_the_newest_receipts_are_kept_and_all_are_counted() -> Result<(), &'static str> {
    let mut rig = rig().ok_or("no rig")?;
    for _ in 0..40 {
        // The first runs, the rest are refused: each is answered.
        let _ = rig
            .world
            .try_activate(rig.dash, ActivationContext::default());
    }
    let text = read(&rig, 8192);
    let kept = rows(&text, "R").len();
    assert_eq!(kept, 32);
    let (total, newest) = rig.ear.0.borrow().of(rig.actor);
    assert_eq!(newest.len(), 32);
    let left = ["R|", &(total - 32).to_string()].concat();
    assert!(rows(&text, "+").contains(&left), "{text}");
    Ok(())
}
