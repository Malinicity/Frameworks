//! What abilities with cooldown effects, or with costs of the game's own, allocate.

use super::{MARK, Receipts, Unbuilt, paying, ticking};
use allocation_counter::{AllocationInfo, measure};
use gas_core::effects::{Component, DurationPolicy, EffectDefinition};
use gas_core::identity::{AbilityHandle, EntityId};
use gas_core::world::{
    AbilityDefinition, ActivationError, CommitOutcome, CommitResult, CommitStatus, CustomCheck,
    CustomCost, PreparedCost, World,
};
use std::any::Any;
use std::cell::Cell;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq)]
enum Answer {
    Pays,
    ChecksNo,
    PaysNo,
}

/// What the prepared cost of a toll carries.
#[derive(Clone, Copy, PartialEq)]
enum State {
    /// None.
    Empty,
    /// Some, in a box made anew at every commit.
    Anew,
    /// Some, prepared again in the box of a commit before.
    Reused,
}

/// A cost of the game's own.
struct Toll {
    answer: Cell<Answer>,
    state: State,
}

struct Pays;
struct Refuses;

struct Stateful {
    answer: Answer,
    taken: u64,
    reused: bool,
}

fn outcome(answer: Answer) -> CommitOutcome {
    if answer == Answer::PaysNo {
        CommitOutcome::RefusedUnchanged
    } else {
        CommitOutcome::Committed
    }
}

impl PreparedCost for Pays {
    fn commit(&mut self, _: &mut World) -> CommitOutcome {
        outcome(Answer::Pays)
    }

    fn rollback(&mut self, _: &mut World) -> bool {
        true
    }
}

impl PreparedCost for Refuses {
    fn commit(&mut self, _: &mut World) -> CommitOutcome {
        outcome(Answer::PaysNo)
    }

    fn rollback(&mut self, _: &mut World) -> bool {
        true
    }
}

impl PreparedCost for Stateful {
    fn commit(&mut self, _: &mut World) -> CommitOutcome {
        self.taken += 1;
        outcome(self.answer)
    }

    fn rollback(&mut self, _: &mut World) -> bool {
        self.taken = 0;
        true
    }

    fn settle(&mut self) -> bool {
        self.taken = 0;
        self.reused
    }
}

impl CustomCost for Toll {
    fn check(&self, _: &World, _: AbilityHandle, _: f64) -> CustomCheck {
        if self.answer.get() == Answer::ChecksNo {
            CustomCheck::Refused(None)
        } else {
            CustomCheck::Allowed
        }
    }

    fn prepare(&self, _: &mut World, _: AbilityHandle, _: f64) -> Option<Box<dyn PreparedCost>> {
        let answer = self.answer.get();
        // A state of no size takes nothing from the heap.
        Some(match (self.state, answer) {
            (State::Empty, Answer::PaysNo) => Box::new(Refuses),
            (State::Empty, _) => Box::new(Pays),
            (state, _) => Box::new(Stateful {
                answer,
                taken: 0,
                reused: state == State::Reused,
            }),
        })
    }

    fn prepare_in(
        &self,
        world: &mut World,
        handle: AbilityHandle,
        level: f64,
        spare: Option<Box<dyn PreparedCost>>,
    ) -> Option<Box<dyn PreparedCost>> {
        if let Some(mut held) = spare {
            let any: &mut dyn Any = held.as_mut();
            if let Some(own) = any.downcast_mut::<Stateful>() {
                own.answer = self.answer.get();
                return Some(held);
            }
        }
        self.prepare(world, handle, level)
    }
}

/// Where the lines of one scene go.
struct Record<'a> {
    lines: &'a mut Vec<String>,
    scene: &'static str,
    warmth: &'static str,
}

impl Record<'_> {
    fn note(&mut self, name: &str, used: AllocationInfo) {
        self.lines.push(
            [
                self.scene,
                "_",
                name,
                "_",
                self.warmth,
                " allocations=",
                &used.count_total.to_string(),
                " bytes=",
                &used.bytes_total.to_string(),
            ]
            .concat(),
        );
    }
}

struct Scene {
    world: World,
    actor: EntityId,
    handle: AbilityHandle,
    receipts: Rc<Receipts>,
    cooldown: Rc<EffectDefinition>,
}

fn scene(toll: Option<Rc<Toll>>) -> Result<Scene, Unbuilt> {
    let (mut world, actor) = ticking()?;
    let mark = world.table().find(MARK).ok_or(Unbuilt::Tags)?;
    let mut cooldown = EffectDefinition::new(DurationPolicy::Duration);
    cooldown.duration = 5.0;
    cooldown.components = vec![Component::TargetTags(vec![mark])];
    let cooldown = Rc::new(cooldown);
    let mut made: AbilityDefinition = paying(1.0);
    made.cooldown_effect = Some(Rc::clone(&cooldown));
    if let Some(toll) = toll {
        made.custom_costs = vec![toll as Rc<dyn CustomCost>];
    }
    let handle = world
        .grant(actor, &Rc::new(made), Default::default())
        .map_err(|_| Unbuilt::World)?;
    let receipts = Rc::new(Receipts::default());
    world.listen(actor, receipts.clone());
    Ok(Scene {
        world,
        actor,
        handle,
        receipts,
        cooldown,
    })
}

impl Scene {
    fn activate(&mut self) {
        assert!(
            self.world
                .try_activate(self.handle, Default::default())
                .is_ok()
        );
        self.receipts.take();
    }

    /// Commit, measured, and say what was answered.
    fn commit(&mut self, record: &mut Record<'_>, name: &str) -> Option<Rc<CommitResult>> {
        let mut committed = None;
        let used = measure(|| committed = Some(self.world.commit_ability(self.handle)));
        record.note(name, used);
        self.receipts.take();
        committed
    }

    fn wait_out(&mut self) {
        self.world.advance(self.actor, 10.0, None);
        assert!(self.world.check_cooldown(self.handle).is_ok());
        self.receipts.take();
    }
}

fn cooling(lines: &mut Vec<String>) -> Result<(), Unbuilt> {
    let mut scene = scene(None)?;
    let mut first = None;
    for warmth in ["cold", "warm"] {
        let mut record = Record {
            lines: &mut *lines,
            scene: "cooldown",
            warmth,
        };
        let mut over = None;
        let used = measure(|| over = Some(scene.world.check_cooldown(scene.handle)));
        assert_eq!(over, Some(Ok(())));
        record.note("check", used);
        let mut started = None;
        let used = measure(|| {
            started = Some(scene.world.try_activate(scene.handle, Default::default()));
        });
        assert!(started.is_some_and(|result| result.is_ok()));
        record.note("activate_accepted", used);
        scene.receipts.take();
        let committed = scene.commit(&mut record, "commit_with_receipt_kept");
        assert!(committed.as_deref().is_some_and(|receipt| {
            receipt.status == CommitStatus::Success && receipt.cooldowns.len() == 1
        }));
        first = first.or(committed);
        scene.world.end_ability(scene.handle, true);
        scene.receipts.take();
        // What a cooldown bar asks every frame.
        let used = measure(|| {
            let clock = scene.world.cooldown_clock(scene.handle);
            assert!(clock.active && clock.seconds_remaining > 0.0 && clock.duration > 0.0);
        });
        assert_eq!(used.count_total, 0);
        record.note("clock_read", used);
        let mut refused = None;
        let used = measure(|| {
            refused = Some(scene.world.try_activate(scene.handle, Default::default()));
        });
        assert!(matches!(refused, Some(Err(ActivationError::OnCooldown))));
        record.note("activate_refused", used);
        let used = measure(|| {
            scene.world.advance(scene.actor, 10.0, None);
        });
        record.note("expiry", used);
        scene.wait_out();
        // A run that started before someone else put it on cooldown.
        scene.activate();
        let (actor, cooldown) = (scene.actor, Rc::clone(&scene.cooldown));
        assert!(scene.world.apply(actor, None, &cooldown, 1.0).is_ok());
        scene.receipts.take();
        let denied = scene.commit(&mut record, "commit_refused");
        assert!(denied.is_some_and(|receipt| receipt.status == CommitStatus::OnCooldown));
        scene.world.end_ability(scene.handle, true);
        scene.wait_out();
    }
    assert!(first.is_some_and(|receipt| {
        receipt.status == CommitStatus::Success && receipt.cooldowns.len() == 1
    }));
    Ok(())
}

fn tolled(lines: &mut Vec<String>, name: &'static str, state: State) -> Result<(), Unbuilt> {
    let toll = Rc::new(Toll {
        answer: Cell::new(Answer::Pays),
        state,
    });
    let mut scene = scene(Some(Rc::clone(&toll)))?;
    for warmth in ["cold", "warm"] {
        let mut record = Record {
            lines: &mut *lines,
            scene: name,
            warmth,
        };
        for (answer, case, expected) in [
            (
                Answer::Pays,
                "commit_with_receipt_kept",
                CommitStatus::Success,
            ),
            (
                Answer::ChecksNo,
                "commit_refused_by_check",
                CommitStatus::InsufficientResources,
            ),
            // The cooldown has started by then, and is taken back.
            (
                Answer::PaysNo,
                "commit_rolled_back",
                CommitStatus::CostApplicationFailed,
            ),
        ] {
            toll.answer.set(answer);
            scene.activate();
            let committed = scene.commit(&mut record, case);
            assert_eq!(committed.map(|receipt| receipt.status), Some(expected));
            scene.world.end_ability(scene.handle, true);
            scene.wait_out();
        }
    }
    Ok(())
}

pub fn lines() -> Result<Vec<String>, Unbuilt> {
    let mut lines = Vec::new();
    cooling(&mut lines)?;
    tolled(&mut lines, "custom_stateless", State::Empty)?;
    tolled(&mut lines, "custom_reused", State::Reused)?;
    tolled(&mut lines, "custom_boxed_anew", State::Anew)?;
    Ok(lines)
}
