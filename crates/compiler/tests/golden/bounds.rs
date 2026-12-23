// The content of the document, as written by the compiler. Do not edit.

pub const HEALTH: gas_core::identity::AttributeId = gas_core::identity::AttributeId::new(1);
pub const MAXHEALTH: gas_core::identity::AttributeId = gas_core::identity::AttributeId::new(2);
pub const ENERGY: gas_core::identity::AttributeId = gas_core::identity::AttributeId::new(3);

pub fn tags(declarations: &mut gas_core::tags::TagDeclarations) -> Option<()> {
    let _ = declarations;
    Some(())
}

pub fn declare(library: &mut gas_core::library::Library, table: &gas_core::tags::TagTable) -> Option<()> {
    let _ = table;
    library.attribute("Health", HEALTH).ok()?;
    library.attribute("MaxHealth", MAXHEALTH).ok()?;
    library.attribute("Energy", ENERGY).ok()?;
    #[derive(Debug)]
    struct Bounded;
    impl Bounded {
        fn kept(id: gas_core::identity::AttributeId, proposed: f64) -> f64 {
            match id {
                    HEALTH => proposed.max(0.0),
                    ENERGY => proposed.clamp(0.0, 6.0),
                    _ => proposed,
            }
        }
    }
    impl gas_core::attributes::AttributeRules for Bounded {
        fn pre_attribute_base_change(&self, id: gas_core::identity::AttributeId, proposed: f64, _: &gas_core::attributes::Attributes) -> f64 {
            Self::kept(id, proposed)
        }
        fn pre_attribute_change(&self, id: gas_core::identity::AttributeId, proposed: f64, _: &gas_core::attributes::Attributes) -> f64 {
            Self::kept(id, proposed)
        }
        fn dependent_upper_bounds(&self) -> &[(gas_core::identity::AttributeId, gas_core::identity::AttributeId)] {
            &[(HEALTH, MAXHEALTH)]
        }
    }
    let set = gas_core::attributes::SetDefinition {
        name: gas_core::attributes::SetId::new(1),
        attributes: vec![
            gas_core::attributes::AttributeDeclaration { id: HEALTH, base: 100.0, meta: false },
            gas_core::attributes::AttributeDeclaration { id: MAXHEALTH, base: 100.0, meta: false },
            gas_core::attributes::AttributeDeclaration { id: ENERGY, base: 0.0, meta: false },
        ],
        rules: std::rc::Rc::new(Bounded),
    };
    library.set("Attribute", set.into()).ok()?;
    Some(())
}
