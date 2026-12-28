// The content of the document, as written by the compiler. Do not edit.

pub const HEALTH: gas_core::identity::AttributeId = gas_core::identity::AttributeId::new(1);
pub const ATTACK: gas_core::identity::AttributeId = gas_core::identity::AttributeId::new(2);

pub fn tags(declarations: &mut gas_core::tags::TagDeclarations) -> Option<()> {
    declarations.add("Cooldown.Jab").ok()?;
    declarations.add("State.Guard").ok()?;
    Some(())
}

fn change(attribute: gas_core::identity::AttributeId, operation: gas_core::attributes::ModifierOp, amount: f64) -> gas_core::effects::Modifier {
    gas_core::effects::Modifier {
        attribute: gas_core::attributes::AttributeRef { set: None, attribute },
        operation,
        magnitude: gas_core::magnitudes::Magnitude::Scalable(gas_core::magnitudes::Scalable::flat(amount)),
        channel: 0,
        source_requirements: gas_core::tags::TagQuery::default(),
        target_requirements: gas_core::tags::TagQuery::default(),
    }
}
fn sourced(attribute: gas_core::identity::AttributeId, operation: gas_core::attributes::ModifierOp, source: gas_core::identity::AttributeId, coefficient: f64, amount: f64) -> gas_core::effects::Modifier {
    let magnitude = gas_core::magnitudes::Magnitude::AttributeBased(Box::new(gas_core::magnitudes::AttributeBased {
        capture: gas_core::effects::CaptureDefinition {
            actor: gas_core::effects::CaptureActor::Source,
            attribute: gas_core::attributes::AttributeRef { set: None, attribute: source },
            value: gas_core::effects::CaptureValue::Current,
            policy: gas_core::effects::CapturePolicy::Snapshot,
        },
        calculation: gas_core::magnitudes::Calculation::Magnitude,
        shape: gas_core::magnitudes::Shape {
            coefficient: Some(gas_core::magnitudes::Scalable::flat(coefficient)),
            pre_add: None,
            post_add: Some(gas_core::magnitudes::Scalable::flat(amount)),
        },
        curve: None,
        source_requirements: gas_core::tags::TagQuery::default(),
        target_requirements: gas_core::tags::TagQuery::default(),
    }));
    gas_core::effects::Modifier { magnitude, ..change(attribute, operation, 0.0) }
}
struct Applies {
    effect: std::rc::Rc<gas_core::effects::EffectDefinition>,
    cues: Vec<gas_core::tags::TagId>,
}

impl gas_core::world::Ability for Applies {
    fn is_stateless(&self) -> bool {
        true
    }

    fn activate(&self, cx: &mut gas_core::world::AbilityCx<'_>) -> gas_core::world::Flow {
        let Some(needs_target) = cx
            .world
            .ability(cx.handle())
            .map(|grant| grant.definition.requires_event_target)
        else {
            return gas_core::world::Flow::Returned;
        };
        let recipient = if needs_target {
            cx.event().and_then(|event| event.target)
        } else {
            Some(cx.entity())
        };
        let Some(who) = recipient.filter(|&id| cx.world.contains(id)) else {
            return gas_core::world::Flow::Returned;
        };
        // A listener of the activation can have removed the target: asked again before paying.
        if cx.is_current()
            && cx.commit().status == gas_core::world::CommitStatus::Success
            && cx.is_current()
            && cx.world.contains(who)
        {
            let (level, source) = (cx.level(), Some(cx.entity()));
            if cx.world.apply(who, source, &self.effect, level).is_ok() {
                for cue in &self.cues {
                    if !cx.is_current() {
                        break;
                    }
                    cx.execute_cue(*cue);
                }
            }
        }
        gas_core::world::Flow::Returned
    }
}

pub fn declare(library: &mut gas_core::library::Library, table: &gas_core::tags::TagTable) -> Option<()> {
    library.attribute("Health", HEALTH).ok()?;
    library.attribute("Attack", ATTACK).ok()?;
    #[derive(Debug)]
    struct Free;
    impl gas_core::attributes::AttributeRules for Free {}
    let set = gas_core::attributes::SetDefinition {
        name: gas_core::attributes::SetId::new(1),
        attributes: vec![
            gas_core::attributes::AttributeDeclaration { id: HEALTH, base: 500.0, meta: false },
            gas_core::attributes::AttributeDeclaration { id: ATTACK, base: 40.0, meta: false },
        ],
        rules: std::rc::Rc::new(Free),
    };
    library.set("Attribute", set.into()).ok()?;
    let mut effect = gas_core::effects::EffectDefinition::new(gas_core::effects::DurationPolicy::Instant);
    effect.modifiers.push(sourced(HEALTH, gas_core::attributes::ModifierOp::Add, ATTACK, -1.0, -150.0));
    library.effect("Punch", effect).ok()?;
    let mut effect = gas_core::effects::EffectDefinition::new(gas_core::effects::DurationPolicy::TurnBased);
    effect.turns = 2;
    effect.components = vec![gas_core::effects::Component::TargetTags(vec![table.find("State.Guard")?])];
    library.effect("Guard", effect).ok()?;
    let mut effect = gas_core::effects::EffectDefinition::new(gas_core::effects::DurationPolicy::TurnBased);
    effect.period = 1.0;
    effect.turns = 3;
    effect.modifiers.push(sourced(HEALTH, gas_core::attributes::ModifierOp::Add, ATTACK, -0.5, 0.0));
    library.effect("Bleed", effect).ok()?;
    {
        let applied = std::rc::Rc::clone(library.find_effect("Punch")?);
        let cues = vec![];
        let factory = std::rc::Rc::new(move || {
            Some(Box::new(Applies { effect: std::rc::Rc::clone(&applied), cues: cues.clone() }) as Box<dyn gas_core::world::Ability>)
        });
        let mut made = gas_core::world::AbilityDefinition::new(factory);
        made.name = "Jab".to_owned();
        made.requires_event_target = true;
        let mut cooldown = gas_core::effects::EffectDefinition::new(gas_core::effects::DurationPolicy::TurnBased);
        cooldown.turns = 2;
        cooldown.components = vec![gas_core::effects::Component::TargetTags(vec![table.find("Cooldown.Jab")?])];
        made.cooldown_effect = Some(std::rc::Rc::new(cooldown));
        library.ability("Jab", made).ok()?;
    }
    Some(())
}
