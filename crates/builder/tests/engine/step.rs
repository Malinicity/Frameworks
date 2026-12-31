//! Move and Slide 3D walks a body up a step no higher than it is told, and no higher.

use crate::support::{Fixture, Outcome};
use crate::wrap::Wrap;
use crate::{TURN, catalog, expect, launch, lint, repository, run, store_of};
use builder::{Profile, install};
use compiler::{Input, compile};
use std::sync::atomic::AtomicBool;
use visual::authoring::Refactor;
use visual::graph::{Kind, Service, Space};

#[test]
fn a_body_walks_up_a_step_no_higher_than_it_is_told() -> Outcome {
    let engine = catalog::catalog()?;
    let mut fixture = Fixture::new(0x57e9)?;
    let offer = engine.offer_class("CharacterBody3D").ok_or("no class")?;
    let base = fixture.declare(&Refactor::Take(Box::new(offer)))?;
    let class = fixture.class("Climber")?;
    fixture.commit(&Refactor::Reparent {
        class,
        base: Some(base),
    })?;
    let mut wrap = Wrap {
        fixture: &mut fixture,
        of: class,
    };
    let slide = Kind::Service(Service::Slide(Space::Solid), None);
    wrap.add("walk", slide, &[])?;

    let input = Input::capture(&fixture.authoring, |_| None)?;
    let made = compile(&input.against(None))?;
    let project = match std::env::var_os("FRAMEWORKS_TEST_PROJECTS") {
        None => repository().join("target/game-project-step"),
        Some(folder) => std::path::PathBuf::from(folder).join("step"),
    };
    {
        let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
        let store = store_of(Profile::Debug)?;
        let built = store.build(&made, Profile::Debug, &AtomicBool::new(false))?;
        launch::clear(&project)?;
        install(&built.generation, &project)?;
        lint::clean(&repository().join("target/game-store-debug"))?;
    }
    let printed = run(&project, "steps")?;
    // Heights after walking into: a step within reach, one out of reach, and the first again with
    // no step height. The body starts 0.9 above the floor and the steps are 0.3 and 0.6.
    expect(&printed, &["STEPS 1.2 0.9 0.9"]);
    Ok(())
}
