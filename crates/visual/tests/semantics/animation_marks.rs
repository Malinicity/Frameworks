//! Notifies and curves of a state machine: what they are on, what follows a
//! change of what is played, what is refused and how they are written.

use super::support::{Fixture, Made, Outcome};
use visual::authoring::Refactor;
use visual::document::{decode, encode};
use visual::graph::{Float, SymbolId};
use visual::semantic::{
    Animation, AnimationEdit, AnimationError, AnimationFault, AnimationMotion, BlendAxes,
    BlendPoint, BlendSpace, CurveKey, PartId,
};

fn machine(fixture: &Fixture, id: SymbolId) -> Made<Animation> {
    let held = fixture.authoring.symbols().content(id);
    let held = held.and_then(|held| held.animation());
    Ok(held.ok_or("no animation")?.clone())
}

fn edit(fixture: &mut Fixture, id: SymbolId, edit: AnimationEdit) -> Made<Option<PartId>> {
    let made = fixture.plan_commit(&Refactor::EditAnimation { id, edit })?;
    Ok(made.part)
}

fn refused(fixture: &Fixture, id: SymbolId, edit: AnimationEdit) -> Option<&'static str> {
    let planned = fixture
        .authoring
        .plan(&Refactor::EditAnimation { id, edit });
    planned.err().map(|error| error.message())
}

fn float(held: f64) -> Made<Float> {
    Ok(Float::new(held).ok_or("not finite")?)
}

fn keys(held: &[(f64, f64)]) -> Made<Vec<CurveKey>> {
    let keys = held.iter().map(|(time, value)| {
        Ok(CurveKey {
            time: float(*time)?,
            value: float(*value)?,
        })
    });
    keys.collect()
}

fn space(clips: &[&str]) -> Made<AnimationMotion> {
    let points = (0..).zip(clips).map(|(at, clip)| {
        Ok(BlendPoint {
            clip: (*clip).into(),
            x: float(f64::from(at))?,
            y: Float::ZERO,
            bound: [None; 2],
        })
    });
    Ok(AnimationMotion::Space(BlendSpace::new(
        BlendAxes::One(None),
        points.collect::<Made<_>>()?,
    )))
}

#[test]
fn marks_stay_with_what_is_played_and_are_written_under_their_schema() -> Outcome {
    let mut fixture = Fixture::new()?;
    let id = fixture.declare(&Refactor::CreateAnimation)?;
    let part = machine(&fixture, id)?.entry;
    let before = encode(&fixture.snapshot()?).map_err(|error| error.problem.message())?;
    let clip = AnimationEdit::SetClip {
        state: part,
        clip: "walk".into(),
    };
    edit(&mut fixture, id, clip)?;
    let what = AnimationEdit::AddNotify {
        part,
        clip: "walk".into(),
        name: "step".into(),
    };
    let notify = edit(&mut fixture, id, what)?.ok_or("no notify")?;
    let what = AnimationEdit::AddCurve {
        part,
        clip: "walk".into(),
        name: "glow".into(),
    };
    let curve = edit(&mut fixture, id, what)?.ok_or("no curve")?;
    let what = AnimationEdit::SetCurve {
        curve,
        clip: "walk".into(),
        name: "glow".into(),
        keys: keys(&[(0.0, 1.0), (0.5, -2.0)])?,
    };
    edit(&mut fixture, id, what)?;

    let data = fixture.snapshot()?;
    let text = encode(&data).map_err(|error| error.problem.message())?;
    assert_eq!(
        decode(&text).map_err(|error| error.problem.message())?,
        data
    );
    assert!(text.starts_with("frameworks-document 17\n"), "{text}");
    assert!(!before.starts_with("frameworks-document 17\n"), "{before}");
    let older = text.replacen("frameworks-document 17", "frameworks-document 16", 1);
    assert!(decode(&older).is_err(), "marks under an older header");

    // A clip that is not played, a time before the start and keys out of order.
    let moved = |clip: &str, time: f64| {
        Ok::<_, Box<dyn std::error::Error>>(AnimationEdit::SetNotify {
            notify,
            clip: clip.into(),
            name: "step".into(),
            time: float(time)?,
        })
    };
    let missing = Some(AnimationError::Missing.message());
    assert_eq!(refused(&fixture, id, moved("run", 0.0)?), missing);
    let mark = Some(AnimationError::Mark.message());
    assert_eq!(refused(&fixture, id, moved("walk", -1.0)?), mark);
    for wrong in [keys(&[])?, keys(&[(0.5, 0.0), (0.5, 1.0)])?] {
        let what = AnimationEdit::SetCurve {
            curve,
            clip: "walk".into(),
            name: "glow".into(),
            keys: wrong,
        };
        assert_eq!(refused(&fixture, id, what), mark);
    }
    let twice = AnimationEdit::AddCurve {
        part,
        clip: "walk".into(),
        name: "glow".into(),
    };
    assert_eq!(
        refused(&fixture, id, twice),
        Some(AnimationError::RepeatedName.message())
    );

    // Renaming the one clip takes them along; removing it leaves them told.
    let set = |motion| AnimationEdit::SetMotion { part, motion };
    edit(
        &mut fixture,
        id,
        set(AnimationMotion::Clip("stride".into())),
    )?;
    let now = machine(&fixture, id)?;
    assert!(now.notifies.iter().all(|held| &*held.clip == "stride"));
    assert!(now.curves.iter().all(|held| &*held.clip == "stride"));
    edit(&mut fixture, id, set(space(&["run", "sprint"])?))?;
    let faults = machine(&fixture, id)?.faults();
    let told = faults
        .iter()
        .filter(|held| **held == AnimationFault::Mark(part));
    assert!(told.count() >= 1, "{faults:?}");
    edit(&mut fixture, id, AnimationEdit::RemoveNotify(notify))?;
    edit(&mut fixture, id, AnimationEdit::RemoveCurve(curve))?;
    let now = machine(&fixture, id)?;
    assert!(now.notifies.is_empty() && now.curves.is_empty());

    // They go with their state or layer.
    let what = AnimationEdit::AddLayer {
        name: "Upper".into(),
    };
    let layer = edit(&mut fixture, id, what)?.ok_or("no layer")?;
    edit(
        &mut fixture,
        id,
        AnimationEdit::SetMotion {
            part: layer,
            motion: AnimationMotion::Clip("aim".into()),
        },
    )?;
    let what = AnimationEdit::AddNotify {
        part: layer,
        clip: "aim".into(),
        name: "aimed".into(),
    };
    edit(&mut fixture, id, what)?;
    edit(&mut fixture, id, AnimationEdit::RemoveLayer(layer))?;
    assert!(machine(&fixture, id)?.notifies.is_empty());
    Ok(())
}
