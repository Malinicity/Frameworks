//! Each bound at its exact edge: what a compilation spends is admitted, one
//! less is refused where it happened, and the next compilation is unharmed.

#[path = "../../tests/cases/corpus.rs"]
mod corpus;

use super::{Bound, Budget, DATA, Left, OUTPUT, TREE_DEPTH};
use crate::input::Input;
use crate::ir::Program;
use crate::live::{Live, Skip};
use crate::lower::program_within;
use crate::refusal::{Reason, Refusals};
use crate::structure::tree_within;
use crate::support;
use support::{Made, Outcome};

/// Lower the corpus within `budget`.
fn lowered(budget: &mut Budget) -> Made<Result<Program, Refusals>> {
    let authoring = corpus::document()?;
    let input = Input::capture(&authoring, |_| None)?;
    Ok(program_within(&input, budget))
}

fn refused_with_an_origin(result: Result<Program, Refusals>) -> Outcome {
    let told = result.err().ok_or("it was admitted")?;
    let refusal = told.all().first().ok_or("nothing was said")?;
    assert!(matches!(refusal.reason, Reason::TooLarge(_)), "{refusal}");
    assert!(refusal.origin.is_some(), "{refusal}");
    Ok(())
}

/// What one of the counted bounds spends, and the refusal one short of it.
fn edge(bound: fn(&mut Budget) -> &mut Left) -> Outcome {
    let mut full = Budget::default();
    let initial = bound(&mut full).0;
    lowered(&mut full)??;
    let spent = initial - bound(&mut full).0;
    let mut exact = Budget::default();
    *bound(&mut exact) = Left(spent);
    lowered(&mut exact)??;
    let mut short = Budget::default();
    *bound(&mut short) = Left(spent.checked_sub(1).ok_or("nothing was spent")?);
    refused_with_an_origin(lowered(&mut short)?)?;
    lowered(&mut Budget::default())??;
    Ok(())
}

#[test]
fn blocks_are_admitted_to_the_last_one_and_no_further() -> Outcome {
    edge(|budget| &mut budget.blocks)
}

#[test]
fn locals_are_admitted_to_the_last_one_and_no_further() -> Outcome {
    edge(|budget| &mut budget.locals)
}

#[test]
fn statements_are_admitted_to_the_last_one_and_no_further() -> Outcome {
    edge(|budget| &mut budget.statements)
}

#[test]
fn visits_are_admitted_to_the_last_one_and_no_further() -> Outcome {
    edge(|budget| &mut budget.visits)
}

/// The smallest bound `set` accepts, found by halving, and that one less
/// is refused.
fn smallest(set: fn(&mut Budget, u32), most: u32) -> Outcome {
    let admits = |bound: u32| -> Made<bool> {
        let mut budget = Budget::default();
        set(&mut budget, bound);
        match lowered(&mut budget)? {
            Ok(_) => Ok(true),
            Err(refusal) => {
                refused_with_an_origin(Err(refusal))?;
                Ok(false)
            }
        }
    };
    assert!(admits(most)?);
    let (mut refused, mut admitted) = (0, most);
    assert!(!admits(refused)?);
    while admitted - refused > 1 {
        let middle = refused + (admitted - refused) / 2;
        if admits(middle)? {
            admitted = middle;
        } else {
            refused = middle;
        }
    }
    Ok(())
}

#[test]
fn execution_nodes_nest_to_a_bound() -> Outcome {
    smallest(|budget, bound| budget.control = bound, 512)
}

#[test]
fn macros_nest_to_a_bound() -> Outcome {
    smallest(|budget, bound| budget.macros = bound, 128)
}

#[test]
fn sites_are_numbered_to_a_bound() -> Outcome {
    smallest(|budget, bound| budget.sites = bound as usize, 1 << 16)
}

#[test]
fn the_tree_the_analyses_and_the_output_have_bounds_of_their_own() -> Outcome {
    let program = lowered(&mut Budget::default())??;
    let mut deepest = 0;
    for function in &program.functions {
        let mut depth = 1;
        while tree_within(function, depth, &mut Left(DATA)).is_err() {
            depth += 1;
            assert!(depth <= TREE_DEPTH, "{}", function.name);
        }
        deepest = deepest.max(depth);
        let mut spent = Left(DATA);
        Live::within(function, &Skip::new(), &mut spent)?;
        let spent = DATA - spent.0;
        Live::within(function, &Skip::new(), &mut Left(spent))?;
        if spent > 0 {
            let short = Live::within(function, &Skip::new(), &mut Left(spent - 1));
            let told = Some(Reason::TooLarge(Bound::Analysis));
            assert_eq!(short.err().map(|r| r.reason), told);
        }
    }
    assert!(deepest > 1, "no function nests");
    let written = crate::emit::program_within(&program, OUTPUT)?;
    let bytes: usize = written.files.iter().map(|file| file.text.len()).sum();
    let short = crate::emit::program_within(&program, bytes / 4);
    let refusal = short.err().ok_or("it was admitted")?;
    assert_eq!(refusal.reason, Reason::TooLarge(Bound::Source));
    assert!(refusal.origin.is_some());
    Ok(())
}

/// A number as a message writes it: in groups of three from ten thousand.
fn grouped(number: usize) -> String {
    let digits = number.to_string();
    let mut written = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) && number >= 10_000 {
            written.push(',');
        }
        written.push(digit);
    }
    written
}

#[test]
fn a_bound_says_how_much_it_allows() {
    let budget = Budget::default();
    let held = [
        (Bound::Blocks, budget.blocks.0),
        (Bound::Locals, budget.locals.0),
        (Bound::Statements, budget.statements.0),
        (Bound::Visits, budget.visits.0),
        (Bound::Sites, budget.sites),
        (Bound::Chain, budget.control as usize),
        (Bound::Macros, budget.macros as usize),
        (Bound::Nesting, TREE_DEPTH as usize),
        (Bound::Analysis, DATA),
        (Bound::Source, OUTPUT >> 20),
    ];
    for (bound, most) in held {
        let said = bound.message();
        assert!(said.contains(&grouped(most)), "{most}: {said}");
    }
}
