// The content of the document, as written by the compiler. Do not edit.

pub const HEALTH: gas_core::identity::AttributeId = gas_core::identity::AttributeId::new(1);
pub const MANA: gas_core::identity::AttributeId = gas_core::identity::AttributeId::new(2);

pub fn tags(declarations: &mut gas_core::tags::TagDeclarations) -> Option<()> {
    declarations.add("State.Poisoned").ok()?;
    declarations.add("Event.Strike").ok()?;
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
    library.attribute("Mana", MANA).ok()?;
    #[derive(Debug)]
    struct Free;
    impl gas_core::attributes::AttributeRules for Free {}
    let set = gas_core::attributes::SetDefinition {
        name: gas_core::attributes::SetId::new(1),
        attributes: vec![
            gas_core::attributes::AttributeDeclaration { id: HEALTH, base: 100.0, meta: false },
            gas_core::attributes::AttributeDeclaration { id: MANA, base: 50.0, meta: false },
        ],
        rules: std::rc::Rc::new(Free),
    };
    library.set("Attribute", set.into()).ok()?;
    let mut effect = gas_core::effects::EffectDefinition::new(gas_core::effects::DurationPolicy::Instant);
    effect.modifiers.push(change(HEALTH, gas_core::attributes::ModifierOp::Add, -25.0));
    library.effect("Damage", effect).ok()?;
    let mut effect = gas_core::effects::EffectDefinition::new(gas_core::effects::DurationPolicy::Duration);
    effect.duration = 3.0;
    effect.period = 1.0;
    effect.modifiers.push(change(HEALTH, gas_core::attributes::ModifierOp::Add, -5.0));
    effect.components = vec![gas_core::effects::Component::TargetTags(vec![table.find("State.Poisoned")?])];
    library.effect("Poison", effect).ok()?;
    {
        let applied = std::rc::Rc::clone(library.find_effect("Damage")?);
        let cues = vec![table.find("Event.Strike")?, table.find("State.Poisoned")?];
        let factory = std::rc::Rc::new(move || {
            Some(Box::new(Applies { effect: std::rc::Rc::clone(&applied), cues: cues.clone() }) as Box<dyn gas_core::world::Ability>)
        });
        let mut made = gas_core::world::AbilityDefinition::new(factory);
        made.name = "Strike".to_owned();
        made.requires_event_target = true;
        made.costs = vec![gas_core::world::Cost {
            mode: gas_core::world::CostMode::Absolute,
            target: MANA,
            reference: None,
            amount: gas_core::magnitudes::Scalable::flat(20.0),
        }];
        let mut cooldown = gas_core::effects::EffectDefinition::new(gas_core::effects::DurationPolicy::Duration);
        cooldown.duration = 2.0;
        cooldown.components = vec![gas_core::effects::Component::TargetTags(vec![table.find("Event.Strike")?])];
        made.cooldown_effect = Some(std::rc::Rc::new(cooldown));
        library.ability("Strike", made).ok()?;
    }
    {
        let applied = std::rc::Rc::clone(library.find_effect("Damage")?);
        let cues = vec![];
        let factory = std::rc::Rc::new(move || {
            Some(Box::new(Applies { effect: std::rc::Rc::clone(&applied), cues: cues.clone() }) as Box<dyn gas_core::world::Ability>)
        });
        let mut made = gas_core::world::AbilityDefinition::new(factory);
        made.name = "Mend".to_owned();
        made.requires_event_target = false;
        library.ability("Mend", made).ok()?;
    }
    {
        let applied = std::rc::Rc::clone(library.find_effect("Damage")?);
        let cues = vec![];
        let factory = std::rc::Rc::new(move || {
            Some(Box::new(Applies { effect: std::rc::Rc::clone(&applied), cues: cues.clone() }) as Box<dyn gas_core::world::Ability>)
        });
        let mut made = gas_core::world::AbilityDefinition::new(factory);
        made.name = "Bolt".to_owned();
        made.requires_event_target = false;
        made.costs = vec![gas_core::world::Cost {
            mode: gas_core::world::CostMode::Absolute,
            target: MANA,
            reference: None,
            amount: gas_core::magnitudes::Scalable::by_level(&[8.0, 12.0, 16.0]),
        }];
        let mut cooldown = gas_core::effects::EffectDefinition::new(gas_core::effects::DurationPolicy::Duration);
        cooldown.duration = 1.4;
        cooldown.duration_magnitude = Some(gas_core::magnitudes::Magnitude::Scalable(gas_core::magnitudes::Scalable::by_level(&[1.4, 1.5, 1.6])));
        cooldown.components = vec![gas_core::effects::Component::TargetTags(vec![table.find("State.Poisoned")?])];
        made.cooldown_effect = Some(std::rc::Rc::new(cooldown));
        library.ability("Bolt", made).ok()?;
    }
    Some(())
}
