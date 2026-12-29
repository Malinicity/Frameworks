//! Drives the graphs on one actor and counts what the library asks for.

mod twin;

use gas_core::effects::{Component, DurationPolicy, EffectDefinition};
use gas_core::identity::{AbilityHandle, EntityId};
use gas_core::signals::EventData;
use gas_core::tags::TagId;
use gas_core::world::{ActivationContext, GrantOptions, World};
use gas_godot::{AbilitySystemComponent, library, with_world};
use godot::classes::{INode, Node};
use godot::prelude::*;
use std::rc::Rc;

/// Runs before counting, so that what is kept between runs exists.
const WARMUP: usize = 8;
const MEASURED: usize = 16;

/// What one run of the drill costs its owner.
const HURT: f64 = 40.0;
/// The steps of one run of the drill, counted apart.
const STEPS: usize = 9;
type Asked = [u64; STEPS];

fn say(line: &str) {
    godot::global::print(&[GString::from(line).to_variant()]);
}

/// `ALLOC <graph> <total>`, then the count of each step.
fn said(graph: &str, asked: Asked) {
    let total = asked.iter().sum::<u64>().to_string();
    let steps: Vec<String> = asked.iter().map(u64::to_string).collect();
    say(&["ALLOC ", graph, " ", &total].concat());
    say(&["steps of ", graph, ": ", &steps.join(" ")].concat());
}

#[derive(Clone, Copy)]
struct Rules {
    hero: EntityId,
    strike: TagId,
    braced: TagId,
}

struct Cast {
    rules: Rules,
    hurt: Rc<EffectDefinition>,
    mark: Rc<EffectDefinition>,
}

/// The runs of the ability that are going and what they wait for.
fn waiting(world: &World, handle: AbilityHandle) -> (usize, usize) {
    let scopes = world.activation_scopes(handle);
    scopes.fold((0, 0), |found, scope| (found.0 + 1, found.1 + scope.tasks))
}

fn health(world: &World, who: EntityId) -> f64 {
    let id = library().and_then(|library| library.attribute_id("Health"));
    let held = id.and_then(|id| world.attributes(who)?.current(id));
    held.map_or(f64::NAN, |held| held)
}

/// Run `work` on the world and add what was asked for while it ran to the
/// count of its step.
fn counted<R>(asked: &mut Asked, step: usize, work: impl FnOnce(&mut World) -> R) -> Option<R> {
    let before = crate::native::heap::asked().0;
    let done = with_world(work).ok();
    if let Some(held) = asked.get_mut(step) {
        *held += crate::native::heap::asked().0 - before;
    }
    done
}

#[derive(GodotClass)]
#[class(init, base=Node)]
struct Meter {
    frame: u32,
    base: Base<Node>,
}

impl Meter {
    fn component(&self) -> Option<Gd<AbilitySystemComponent>> {
        self.base()
            .try_get_node_as::<AbilitySystemComponent>("Hero/AbilitySystemComponent")
    }

    fn cast(&self) -> Option<Cast> {
        let hero = self.component()?.bind().entity()?;
        let hurt = Rc::clone(library()?.find_effect("Hurt")?);
        let (strike, braced) = with_world(|world| {
            let table = world.table();
            Some((table.find("Event.Strike")?, table.find("State.Braced")?))
        })
        .ok()
        .flatten()?;
        let mut mark = EffectDefinition::new(DurationPolicy::Infinite);
        mark.components = vec![Component::AssetTags(vec![braced])];
        Some(Cast {
            rules: Rules {
                hero,
                strike,
                braced,
            },
            hurt,
            mark: Rc::new(mark),
        })
    }

    /// `Twin` is the drill by hand, any other name a graph of the game.
    fn grant(&self, hero: EntityId, name: &str) -> Option<AbilityHandle> {
        let definition = if name == "Twin" {
            let library = library()?;
            let health = library.attribute_id("Health")?;
            let hurt = Rc::clone(library.find_effect("Hurt")?);
            let made = with_world(|world| twin::drill(world, health, hurt)).ok()??;
            Rc::new(made)
        } else {
            Rc::clone(library()?.find_ability(name)?)
        };
        let options = GrantOptions {
            level: 1.0,
            ..GrantOptions::default()
        };
        with_world(|world| world.grant(hero, &definition, options).ok())
            .ok()
            .flatten()
    }

    /// One whole run of the drill, each wait woken in its turn. None at the
    /// first step that did not leave the run waiting as it should.
    fn drill(
        &self,
        cast: &Cast,
        mut handle: AbilityHandle,
        asked: &mut Asked,
        save: bool,
    ) -> Option<()> {
        let at = |found: (usize, usize), step: &str| {
            if found != (1, 1) {
                say(&[
                    step,
                    ": ",
                    &found.0.to_string(),
                    " runs, ",
                    &found.1.to_string(),
                    " waits",
                ]
                .concat());
            }
            (found == (1, 1)).then_some(())
        };
        let Rules {
            hero,
            strike,
            braced,
        } = cast.rules;
        let before = with_world(|world| health(world, hero)).ok()?;
        at(
            counted(asked, 0, |world| {
                let _ = world.try_activate(handle, ActivationContext::default());
                waiting(world, handle)
            })?,
            "activate",
        )?;
        // Two repetitions, then the wait for an event that it asks for.
        for _ in 0..2 {
            at(
                counted(asked, 1, |world| {
                    world.advance(hero, 0.1, None);
                    waiting(world, handle)
                })?,
                "repeat",
            )?;
        }
        at(
            counted(asked, 2, |world| {
                world.send_event(hero, EventData::new(strike));
                waiting(world, handle)
            })?,
            "event",
        )?;
        if save {
            let mut component = self.component()?;
            let record = component.bind().save_state();
            component.bind_mut().load_state(record).then_some(())?;
            // What was held is granted again, so the run is of a new handle.
            let definition = library()?.find_ability("Drill").map(Rc::clone)?;
            handle = with_world(|world| world.first_grant(hero, &definition))
                .ok()
                .flatten()?;
        }
        at(
            counted(asked, 3, |world| {
                world.add_tag(hero, braced);
                world.advance(hero, 0.1, None);
                waiting(world, handle)
            })?,
            "tag added",
        )?;
        at(
            counted(asked, 4, |world| {
                world.remove_tag(hero, braced);
                world.advance(hero, 0.1, None);
                waiting(world, handle)
            })?,
            "tag removed",
        )?;
        // The attribute changes, and the threshold that follows holds at once.
        at(
            counted(asked, 5, |world| {
                world.apply(hero, Some(hero), &cast.hurt, 1.0);
                world.advance(hero, 0.1, None);
                waiting(world, handle)
            })?,
            "attribute",
        )?;
        let mut marked = None;
        at(
            counted(asked, 6, |world| {
                marked = world.apply(hero, Some(hero), &cast.mark, 1.0).handle;
                world.advance(hero, 0.1, None);
                waiting(world, handle)
            })?,
            "marked",
        )?;
        let over = counted(asked, 7, |world| {
            if let Some(marked) = marked {
                let _ = world.remove_effect(marked, None);
            }
            world.advance(hero, 0.1, None);
            waiting(world, handle)
        })?;
        let after = with_world(|world| health(world, hero)).ok()?;
        // Restoring puts the health of the record back before the run goes on.
        if over != (0, 0) || !(save || (before - after - HURT).abs() < 1e-9) {
            say(&[
                "end: ",
                &over.0.to_string(),
                " runs, ",
                &(before - after).to_string(),
            ]
            .concat());
        }
        (over == (0, 0) && (save || (before - after - HURT).abs() < 1e-9)).then_some(())
    }

    /// Warm, then count, the runs of the graph `name`.
    fn measured(
        &self,
        name: &str,
        mut run: impl FnMut(AbilityHandle, &mut Asked) -> Option<()>,
        hero: EntityId,
    ) -> Option<Asked> {
        let handle = self.grant(hero, name)?;
        let (mut warming, mut asked) = (Asked::default(), Asked::default());
        for _ in 0..WARMUP {
            run(handle, &mut warming)?;
        }
        for _ in 0..MEASURED {
            run(handle, &mut asked)?;
        }
        Some(asked)
    }

    /// A negative number of repetitions runs none and completes.
    fn backwards(&self, hero: EntityId) -> Option<()> {
        let handle = self.grant(hero, "Backwards")?;
        with_world(|world| {
            let before = health(world, hero);
            let _ = world.try_activate(handle, ActivationContext::default());
            for _ in 0..5 {
                world.advance(hero, 0.1, None);
            }
            let lost = before - health(world, hero);
            (waiting(world, handle) == (0, 0) && (lost - 10.0).abs() < 1e-9).then_some(())
        })
        .ok()
        .flatten()
    }

    /// A graph that hands its kept values on runs to its end.
    fn handing(&self, hero: EntityId) -> Option<()> {
        let handle = self.grant(hero, "Handing")?;
        with_world(|world| {
            let _ = world.try_activate(handle, ActivationContext::default());
            for _ in 0..10 {
                world.advance(hero, 0.1, None);
            }
            (waiting(world, handle) == (0, 0)).then_some(())
        })
        .ok()
        .flatten()
    }

    /// The runs of a graph that keeps a text and a list across its repetitions.
    fn keeping(&self, hero: EntityId) -> Option<Asked> {
        let run = |handle, asked: &mut Asked| {
            counted(asked, 0, |world| {
                let _ = world.try_activate(handle, ActivationContext::default());
            })?;
            // The repetitions are counted apart from what the activation reads.
            counted(asked, 1, |world| {
                for _ in 0..3 {
                    world.advance(hero, 0.1, None);
                }
                (waiting(world, handle) == (0, 0)).then_some(())
            })
            .flatten()
        };
        self.measured("Keeping", run, hero)
    }

    fn measure(&mut self) -> Option<()> {
        let cast = self.cast()?;
        let hero = cast.rules.hero;
        match self.backwards(hero) {
            Some(()) => say("backwards completed"),
            None => say("FAIL backwards"),
        }
        match self.handing(hero) {
            Some(()) => say("handed on"),
            None => say("FAIL handing"),
        }
        let drill = self.grant(hero, "Drill")?;
        // Saved while it waits for a tag, restored and finished: cold.
        match self.drill(&cast, drill, &mut Asked::default(), true) {
            Some(()) => say("restored by name"),
            None => say("FAIL restore"),
        }
        for (name, graph) in [("Drill", "drill"), ("Twin", "twin")] {
            let asked = self.measured(
                name,
                |handle, asked| self.drill(&cast, handle, asked, false),
                hero,
            );
            match asked {
                Some(asked) => said(graph, asked),
                None => say(&["FAIL ", graph].concat()),
            }
        }
        match self.keeping(hero) {
            Some(asked) => said("keeping", asked),
            None => say("FAIL keeping"),
        }
        Some(())
    }
}

#[godot_api]
impl INode for Meter {
    fn process(&mut self, _delta: f64) {
        self.frame += 1;
        if self.frame == 3 && self.measure().is_none() {
            say("FAIL setup");
        }
    }
}
