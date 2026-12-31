//! A pure function of the documents is the calculation of a change or the
//! execution of an effect when the tables of the rules name it.

#[path = "calculations/author.rs"]
mod author;
#[path = "cases/support.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod support;
#[path = "tables/mod.rs"]
mod tables;

use author::{Body, Named, functions};
use compiler::{Generated, Input, compile};
use support::{Fixture, Made, Outcome};
use tables::{seconds, text};
use visual::authoring::{Authoring, Refactor};
use visual::semantic::Purity;

fn written<'g>(generated: &'g Generated, path: &str) -> Made<&'g str> {
    let found = generated.files.iter().find(|file| file.path == path);
    Ok(&found.ok_or("no such file")?.text)
}

fn built(authoring: &Authoring) -> Made<Result<Generated, String>> {
    let input = Input::capture(authoring, |_| None)?;
    Ok(compile(&input).map_err(|refused| refused.to_string()))
}

fn authored() -> Made<Fixture> {
    let mut fixture = Fixture::new(0x6A1)?;
    functions(&mut fixture)?;
    Ok(fixture)
}

#[test]
fn the_tables_name_functions_as_calculation_and_execution() -> Outcome {
    let fixture = authored()?;
    let authoring = author::tables(&fixture.authoring, &Named::default())?;
    let generated = built(&authoring)??;
    let content = written(&generated, "src/content.rs")?;
    for line in [
        "crate::calculations::magnitude(\"strike\", table)?, 1.0, 0.0));",
        "crate::calculations::magnitude(\"rally\", table)?, 2.0, 1.0));",
        "effect.executions = vec![crate::calculations::execution(\"drain\", table)?];",
    ] {
        assert!(content.contains(line), "{line}\n{content}");
    }
    let code = written(&generated, "src/calculations.rs")?;
    for line in [
        "impl gas_core::magnitudes::MagnitudeCalculation for",
        "impl gas_core::effects::ExecutionCalculation for",
        "crate::content::ATTACK",
        "table.find(\"Damage.Bonus\")?",
        "map_or(3.0,",
        "output.add(crate::content::HEALTH,",
        "output.add(crate::content::MANA,",
    ] {
        assert!(code.contains(line), "{line}\n{code}");
    }
    assert!(written(&generated, "src/lib.rs")?.contains("mod calculations;"));
    Ok(())
}

/// `authoring` with a table of the game whose column `Source` names attributes.
fn derived(authoring: &Authoring, health: &str) -> Made<Authoring> {
    let mut data = authoring.snapshot().map_err(|error| error.message())?;
    let rows = [
        ("Health", vec![("Source", text(health))]),
        ("Mana", vec![("Source", text("Attack"))]),
    ];
    let columns = [("Source", text(""))];
    tables::add(&mut data.symbols, 90_600, "Derived", &columns, &rows);
    // A structure is named apart from its table.
    let held = data.symbols.structures.last_mut().ok_or("no structure")?;
    held.name = "DerivedRow".into();
    Ok(Authoring::restore(&data).map_err(|error| error.message())?)
}

#[test]
fn an_input_captures_the_attribute_a_table_cell_names() -> Outcome {
    for (source, health, expected) in [
        ("SourceCell_Derived__Health__Source", "Armor", Ok("ARMOR")),
        (
            "SourceCell_Derived__Health__Source",
            "Nowhere",
            Err("table cell"),
        ),
        (
            "SourceCell_Derived__Stamina__Source",
            "Armor",
            Err("table cell"),
        ),
    ] {
        let mut fixture = authored()?;
        let inputs = [(source, 0.0), ("TargetCell_Derived__Mana__Source", 0.0)];
        let mut body = Body::pure(&mut fixture, "backed", &inputs, &["amount"])?;
        let given = body.input(0)?;
        body.gives(&[given])?;
        let named = Named {
            strike: Some("backed"),
            ..Named::default()
        };
        let authoring = derived(&author::tables(&fixture.authoring, &named)?, health)?;
        match (built(&authoring)?, expected) {
            (Ok(generated), Ok(constant)) => {
                let code = written(&generated, "src/calculations.rs")?;
                for (actor, attribute) in [("Source", constant), ("Target", "ATTACK")] {
                    let line = [
                        "capture(gas_core::effects::CaptureActor::",
                        actor,
                        ", crate::content::",
                        attribute,
                        ")",
                    ]
                    .concat();
                    assert!(code.contains(&line), "{line}\n{code}");
                }
            }
            (Err(refused), Err(why)) => assert!(refused.contains(why), "{why}\n{refused}"),
            (Ok(_), Err(_)) => return Err(["built: ", source, " ", health].concat().into()),
            (Err(refused), Ok(_)) => return Err(refused.into()),
        }
    }
    Ok(())
}

#[test]
fn an_execution_reads_tags_and_rolls_and_asks_for_an_effect() -> Outcome {
    let fixture = authored()?;
    let authoring = author::tables(&fixture.authoring, &Named::default())?;
    let generated = built(&authoring)??;
    let code = written(&generated, "src/calculations.rs")?;
    for line in [
        "context.source_has(self.t0)",
        "context.target_has(self.t1)",
        "fn rolls(&self) -> usize {\n        2\n    }",
        "let &[a2, a3] = context.rolls else {",
        "gas_core::identity::DefinitionId::from_path(\"Marked\")?",
        "output.conditional.push(gas_core::effects::EffectLink::Named(self.e1));",
    ] {
        assert!(code.contains(line), "{line}\n{code}");
    }
    Ok(())
}

#[test]
fn a_port_that_names_no_row_or_rolls_for_a_magnitude_is_refused() -> Outcome {
    for (name, input, output, why) in [
        ("lost", "SourceTag_Nowhere", "Health", "Level, Stacks"),
        ("gone", "Level", "Apply_Nowhere", "named like an attribute"),
        ("lucky", "Roll", "amount", "Level, Stacks"),
    ] {
        let mut fixture = authored()?;
        let mut body = Body::pure(&mut fixture, name, &[(input, 0.0)], &[output])?;
        let given = body.input(0)?;
        body.gives(&[given])?;
        let magnitude = output == "amount";
        let named = Named {
            strike: magnitude.then_some(name),
            drain: (!magnitude).then_some(name),
            ..Named::default()
        };
        let authoring = author::tables(&fixture.authoring, &named)?;
        let Err(refused) = built(&authoring)? else {
            return Err(["built: ", name].concat().into());
        };
        assert!(refused.contains(why), "{why}\n{refused}");
    }
    Ok(())
}

#[test]
fn what_cannot_be_a_calculation_is_refused() -> Outcome {
    let fixture = authored()?;
    let refused = |named: Named<'_>, why: &str| -> Outcome {
        let authoring = author::tables(&fixture.authoring, &named)?;
        let Err(refused) = built(&authoring)? else {
            return Err(["built: ", why].concat().into());
        };
        assert!(refused.contains(why), "{why}\n{refused}");
        Ok(())
    };
    let strike = |name| Named {
        strike: Some(name),
        ..Named::default()
    };
    refused(strike("missing"), "names one pure function")?;
    refused(strike("drain"), "gives one number")?;
    let drain = Named {
        drain: Some("rally"),
        ..Named::default()
    };
    refused(drain, "named like an attribute")?;
    let lasting = Named {
        effect: vec![("Period", seconds(0.0))],
        ..Named::default()
    };
    refused(lasting, "an instant effect or a Period")?;
    for (column, value) in [("SourceAttribute", "Attack"), ("Caller", "Damage.Bonus")] {
        let both = Named {
            change: vec![(column, text(value))],
            ..Named::default()
        };
        refused(both, "only one of them")?;
    }
    let none = Named {
        change: vec![("Coefficient", seconds(0.0))],
        ..Named::default()
    };
    refused(none, "a Coefficient other than 0")
}

#[test]
fn a_function_with_an_input_that_reads_nothing_or_that_is_not_pure_is_refused() -> Outcome {
    for (name, input, pure, why) in [
        ("odd", "Source_Nowhere", true, "Level, Stacks"),
        ("stacked", "Stacks", true, "Level, Stacks"),
        ("loud", "Level", false, "names one pure function"),
    ] {
        let mut fixture = authored()?;
        let mut body = Body::pure(&mut fixture, name, &[(input, 0.0)], &["amount"])?;
        let given = body.input(0)?;
        body.gives(&[given])?;
        let id = body.function.id;
        if !pure {
            fixture.commit(&Refactor::SetPurity {
                id,
                purity: Purity::Impure,
            })?;
        }
        let named = Named {
            strike: Some(name),
            ..Named::default()
        };
        let authoring = author::tables(&fixture.authoring, &named)?;
        let Err(refused) = built(&authoring)? else {
            return Err(["built: ", name].concat().into());
        };
        assert!(refused.contains(why), "{why}\n{refused}");
    }
    Ok(())
}

#[test]
fn source_written_beside_no_functions_refuses_to_name_one() -> Outcome {
    let fixture = authored()?;
    let authoring = author::tables(&fixture.authoring, &Named::default())?;
    let Err(why) = compiler::content(authoring.symbols()) else {
        return Err("content naming a function was written".into());
    };
    assert!(why.contains("only in the built game"), "{why}");
    Ok(())
}
