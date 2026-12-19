//! Members that Godot shows: what is admitted, kept and let go of.

use crate::support::{Fixture, Made, Outcome, port};
use visual::authoring::{Code, Refactor};
use visual::graph::{DataType, Float, Literal, SymbolId};
use visual::semantic::{Exported, Hint, Purity, Range, Scope};

fn class(fixture: &mut Fixture) -> Made<SymbolId> {
    let outcome = fixture.plan_commit(&Refactor::CreateClass)?;
    Ok(outcome.symbol.ok_or("no class")?)
}

fn member(fixture: &mut Fixture, scope: Scope, ty: DataType, name: &str) -> Made<SymbolId> {
    let id = fixture.declare(&Refactor::CreateVariable { scope, ty })?;
    fixture.plan_commit(&Refactor::RenameVariable {
        id,
        name: name.into(),
    })?;
    Ok(id)
}

fn range(min: f64, max: f64, step: f64) -> Made<Hint> {
    let number = |value| Float::new(value).ok_or("not a number");
    Ok(Hint::Range(Range {
        min: number(min)?,
        max: number(max)?,
        step: number(step)?,
        suffix: "px/s".into(),
        below: false,
        above: true,
    }))
}

fn shown(name: &str, hint: Hint) -> Exported {
    Exported {
        hint,
        ..Exported::named(name)
    }
}

fn set(id: SymbolId, export: Exported) -> Refactor {
    Refactor::SetExport {
        id,
        export: Some(Box::new(export)),
    }
}

#[test]
fn how_a_member_is_shown_is_kept_whole_and_undone() -> Outcome {
    let mut fixture = Fixture::new()?;
    let class = class(&mut fixture)?;
    let speed = member(&mut fixture, Scope::Class(class), DataType::Float, "speed")?;
    let schema = fixture.snapshot()?.schema();
    let export = Exported {
        group: Some("Movement".into()),
        subgroup: Some("Ground \"fast\"".into()),
        help: "How fast it walks.\nOn the ground.".into(),
        ..shown("speed", range(0.0, 600.0, 0.5)?)
    };
    fixture.plan_commit(&set(speed, export.clone()))?;
    let data = fixture.snapshot()?;
    assert!(data.schema() >= schema);
    assert_eq!(fixture.reopened()?, data);
    let held = |fixture: &Fixture| {
        let symbols = fixture.authoring.symbols();
        symbols.variable(speed).and_then(|held| held.export.clone())
    };
    assert_eq!(held(&fixture), Some(Box::new(export)));
    // Scenes keep the name Godot knows when the member is called otherwise.
    fixture.plan_commit(&Refactor::RenameVariable {
        id: speed,
        name: "pace".into(),
    })?;
    assert!(held(&fixture).is_some_and(|export| &*export.name == "speed"));
    fixture.undo()?;
    fixture.undo()?;
    assert_eq!(held(&fixture), None);
    Ok(())
}

#[test]
fn what_godot_could_not_show_is_refused() -> Outcome {
    let mut fixture = Fixture::new()?;
    let class = class(&mut fixture)?;
    let own = Scope::Class(class);
    let speed = member(&mut fixture, own, DataType::Float, "speed")?;
    let title = member(&mut fixture, own, DataType::Text, "title")?;
    let loose = member(&mut fixture, Scope::Member, DataType::Float, "loose")?;
    fixture.plan_commit(&set(title, shown("title", Hint::Multiline)))?;
    for (id, export) in [
        (speed, shown("speed", range(0.0, 10.0, 0.0)?)),
        (speed, shown("speed", range(10.0, 0.0, 1.0)?)),
        (speed, shown("speed", Hint::Multiline)),
        (speed, shown("walk speed", Hint::None)),
        (speed, shown("Title", Hint::None)),
        (loose, shown("loose", Hint::None)),
    ] {
        assert!(
            fixture.plan(&set(id, export.clone())).is_err(),
            "{export:?}"
        );
    }
    Ok(())
}

#[test]
fn a_member_lets_go_of_what_no_longer_serves_it() -> Outcome {
    let mut fixture = Fixture::new()?;
    let class = class(&mut fixture)?;
    let level = member(
        &mut fixture,
        Scope::Class(class),
        DataType::Integer,
        "level",
    )?;
    let reads = fixture.declare(&Refactor::CreateFunction)?;
    let owner = Some(class);
    fixture.plan_commit(&Refactor::SetOwner { id: reads, owner })?;
    let mut export = shown("level", range(0.0, 9.0, 1.0)?);
    export.accessors.get = Some(reads);
    let asked = set(level, export);
    assert!(fixture.plan(&asked).is_err(), "it gives nothing");
    let outputs = |value| Refactor::SetSignature {
        id: reads,
        inputs: Vec::new(),
        outputs: vec![port(None, "value", value)],
    };
    fixture.plan_commit(&outputs(Literal::Integer(0)))?;
    assert!(fixture.plan(&asked).is_err(), "it may change something");
    let purity = Purity::Pure;
    fixture.plan_commit(&Refactor::SetPurity { id: reads, purity })?;
    fixture.plan_commit(&asked)?;

    // The function gives something else now: that is told, not dropped.
    fixture.plan_commit(&outputs(Literal::Boolean(false)))?;
    let told = |fixture: &Fixture| {
        let findings = fixture.authoring.diagnostics();
        findings
            .iter()
            .any(|held| held.code == Code::UnservedProperty)
    };
    assert!(told(&fixture));
    fixture.undo()?;
    assert!(!told(&fixture));

    let held = |fixture: &Fixture| {
        let symbols = fixture.authoring.symbols();
        let export = symbols
            .variable(level)
            .and_then(|held| held.export.as_deref());
        export.map(|export| (export.hint.clone(), export.accessors.get))
    };
    fixture.plan_commit(&Refactor::DeleteFunction(reads))?;
    assert!(held(&fixture).is_some_and(|(_, get)| get.is_none()));
    fixture.plan_commit(&Refactor::RetypeVariable {
        id: level,
        ty: DataType::Boolean,
    })?;
    assert_eq!(held(&fixture), Some((Hint::None, None)));
    Ok(())
}
