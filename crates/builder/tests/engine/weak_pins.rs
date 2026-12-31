//! The crate emitted for weak references wired to and from objects builds.

use crate::launch::{clear, godot};
use crate::support::{Fixture, Outcome};
use crate::weak;
use builder::{Profile, Store};
use compiler::{Input, compile};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

#[test]
fn weak_wires_of_script_and_counted_classes_build() -> Outcome {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("weak-pins-store");
    clear(&root)?;
    let store = Store::open(&root)?.with_engine(godot()?);
    let cancel = AtomicBool::new(false);

    let mut fixture = Fixture::new(93)?;
    let hero = fixture.class("Hero")?;
    weak::used(&mut fixture, hero)?;
    let input = Input::capture(&fixture.authoring, |_| None)?;
    store.build(&compile(&input)?, Profile::Debug, &cancel)?;

    let mut fixture = Fixture::new(94)?;
    let (catalog, curve) = weak::counted(&mut fixture)?;
    weak::used(&mut fixture, curve)?;
    let input = Input::capture(&fixture.authoring, |_| None)?;
    let generated = compile(&input.against(Some(&catalog)))?;
    store.build(&generated, Profile::Debug, &cancel)?;
    Ok(())
}
