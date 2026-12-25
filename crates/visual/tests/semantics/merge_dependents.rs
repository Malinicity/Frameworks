//! A merge asks about a deletion when the other side came to hold what cannot
//! stand without what was deleted, and every choice can be read back.

use crate::merge_needs::{Choice, asked, loads};
use crate::merging::{proposal, version};
use crate::support::{Fixture, Made, Outcome, field};
use visual::authoring::{CaseDraft, Inherited, Refactor};
use visual::document::{DocumentData, Loss, MergeError, Reason, Side, Subject};
use visual::graph::{DataType, Literal, SymbolId};
use visual::semantic::{ClassSort, Scope};

/// The addition stays with what it needs, or goes with it and is listed.
fn taken_along(gone: SymbolId, left: &[Choice]) {
    for choice in left {
        assert!(choice.used.symbols.declares(gone));
        assert!(choice.used.symbols.declares(choice.holder));
        assert!(!choice.deleted.symbols.declares(gone));
        assert!(!choice.deleted.symbols.declares(choice.holder));
        let lost = Loss::Content(Subject::Declaration(choice.holder));
        assert!(choice.lost.contains(&lost), "{:?}", choice.lost);
    }
}

fn a_class() -> Made<(DocumentData, SymbolId)> {
    let mut fixture = Fixture::new()?;
    let class = fixture.declare(&Refactor::CreateClass)?;
    Ok((fixture.snapshot()?, class))
}

#[test]
fn deleting_a_class_that_was_given_a_variable_is_asked_about() -> Outcome {
    let (base, class) = a_class()?;
    let add = Refactor::CreateVariable {
        scope: Scope::Class(class),
        ty: DataType::Integer,
    };
    let left = asked(&base, class, &Refactor::Delete(class), |f| f.declare(&add))?;
    taken_along(class, &left);
    Ok(())
}

#[test]
fn deleting_a_class_that_was_given_a_function_is_asked_about() -> Outcome {
    let (base, class) = a_class()?;
    let add = Refactor::CreateMethod(class);
    let left = asked(&base, class, &Refactor::Delete(class), |f| f.declare(&add))?;
    taken_along(class, &left);
    for choice in &left {
        assert_eq!(choice.used.graphs.len(), 2);
        assert_eq!(choice.deleted.graphs.len(), 1);
    }
    Ok(())
}

#[test]
fn deleting_a_class_that_was_given_a_signal_is_asked_about() -> Outcome {
    let (base, class) = a_class()?;
    let add = Refactor::CreateSignal { owner: Some(class) };
    let left = asked(&base, class, &Refactor::Delete(class), |f| f.declare(&add))?;
    taken_along(class, &left);
    Ok(())
}

#[test]
fn deleting_a_class_that_was_given_a_subclass_is_asked_about() -> Outcome {
    let (base, class) = a_class()?;
    let left = asked(&base, class, &Refactor::Delete(class), |f| {
        let derived = f.declare(&Refactor::CreateClass)?;
        f.plan_commit(&Refactor::Reparent {
            class: derived,
            base: Some(class),
        })?;
        Ok(derived)
    })?;
    taken_along(class, &left);
    Ok(())
}

#[test]
fn keeping_a_deleted_class_keeps_what_was_deleted_with_it() -> Outcome {
    let mut fixture = Fixture::new()?;
    let class = fixture.declare(&Refactor::CreateClass)?;
    let method = fixture.declare(&Refactor::CreateMethod(class))?;
    let base = fixture.snapshot()?;
    let add = Refactor::CreateSignal { owner: Some(class) };
    let left = asked(&base, class, &Refactor::Delete(class), |f| f.declare(&add))?;
    taken_along(class, &left);
    for choice in &left {
        assert!(choice.used.symbols.declares(method));
        assert_eq!(choice.used.graphs, base.graphs);
        assert!(!choice.deleted.symbols.declares(method));
        assert_eq!(choice.deleted.graphs.len(), 1);
    }
    Ok(())
}

#[test]
fn deleting_a_structure_a_new_variable_is_of_is_asked_about() -> Outcome {
    let mut fixture = Fixture::new()?;
    let of = fixture.declare(&Refactor::CreateStructure)?;
    let base = fixture.snapshot()?;
    let add = Refactor::CreateVariable {
        scope: Scope::Member,
        ty: DataType::Struct(of),
    };
    for choice in asked(&base, of, &Refactor::Delete(of), |f| f.declare(&add))? {
        // A missing type is diagnosed, so the variable stays either way.
        assert!(choice.used.symbols.declares(of));
        assert!(!choice.deleted.symbols.declares(of));
        assert!(choice.deleted.symbols.declares(choice.holder));
        assert!(choice.lost.is_empty(), "{:?}", choice.lost);
    }
    Ok(())
}

#[test]
fn what_no_choice_covers_refuses_the_merge() -> Outcome {
    let base = Fixture::new()?.snapshot()?;
    let add = || {
        version(&base, |f| {
            let scope = Scope::Member;
            let ty = DataType::Integer;
            let id = f.declare(&Refactor::CreateVariable { scope, ty })?;
            let name = "score".into();
            f.plan_commit(&Refactor::RenameVariable { id, name })?;
            Ok(())
        })
    };
    let proposal = proposal(&base, &add()?, &add()?)?;
    assert!(proposal.conflicts().is_empty());
    let refused = proposal.resolve(&[]);
    assert!(
        matches!(refused, Err(MergeError::Refused(_))),
        "{refused:?}"
    );
    Ok(())
}

#[test]
fn deleting_a_function_that_was_overridden_is_asked_about() -> Outcome {
    let mut fixture = Fixture::new()?;
    let class = fixture.declare(&Refactor::CreateClass)?;
    let derived = fixture.declare(&Refactor::CreateClass)?;
    fixture.plan_commit(&Refactor::Reparent {
        class: derived,
        base: Some(class),
    })?;
    let function = fixture.declare(&Refactor::CreateMethod(class))?;
    let base = fixture.snapshot()?;
    let delete = Refactor::DeleteFunction(function);
    let left = asked(&base, function, &delete, |f| {
        f.declare(&Refactor::Override {
            class: derived,
            inherited: Inherited::Known(function),
        })
    })?;
    taken_along(function, &left);
    Ok(())
}

#[test]
fn deleting_a_function_that_was_given_a_local_is_asked_about() -> Outcome {
    let mut fixture = Fixture::new()?;
    let function = fixture.declare(&Refactor::CreateFunction)?;
    let base = fixture.snapshot()?;
    let add = Refactor::CreateVariable {
        scope: Scope::Local(function),
        ty: DataType::Integer,
    };
    let delete = Refactor::DeleteFunction(function);
    let left = asked(&base, function, &delete, |f| f.declare(&add))?;
    taken_along(function, &left);
    Ok(())
}

/// The document after `change`, in both orders against the one after `other`:
/// one conflict on `on`, and each choice reads back.
fn disputed(
    base: &DocumentData,
    first: &DocumentData,
    second: &DocumentData,
    on: SymbolId,
    reason: Reason,
) -> Made<Vec<[DocumentData; 2]>> {
    let mut left = Vec::new();
    for (local, external) in [(first, second), (second, first)] {
        let proposal = proposal(base, local, external)?;
        if proposal.conflicts().is_empty() {
            loads(&proposal.resolve(&[]).map_err(MergeError::message)?)?;
        }
        let [conflict] = proposal.conflicts() else {
            return Err("expected one conflict".into());
        };
        assert_eq!(conflict.subject, Subject::Declaration(on));
        assert_eq!(conflict.reason, reason);
        let read = |side: Side| -> Made<DocumentData> {
            loads(&proposal.resolve(&[side]).map_err(MergeError::message)?)
        };
        left.push([read(Side::Local)?, read(Side::External)?]);
    }
    Ok(left)
}

#[test]
fn deleting_a_function_the_other_side_changed_keeps_its_body_or_not_at_all() -> Outcome {
    let mut fixture = Fixture::new()?;
    let function = fixture.declare(&Refactor::CreateFunction)?;
    let base = fixture.snapshot()?;
    let deleted = version(&base, |f| {
        f.plan_commit(&Refactor::DeleteFunction(function))?;
        Ok(())
    })?;
    let changed = version(&base, |f| {
        f.plan_commit(&Refactor::SetSignature {
            id: function,
            inputs: Vec::from([field("amount", Literal::Integer(0))]),
            outputs: Vec::new(),
        })?;
        Ok(())
    })?;
    let reason = Reason::DeletedAndChanged;
    let left = disputed(&base, &deleted, &changed, function, reason)?;
    let [[gone, kept], [also_kept, also_gone]] = left.as_slice() else {
        return Err("expected both orders".into());
    };
    for held in [kept, also_kept] {
        assert!(held.symbols.function(function).is_some());
        assert_eq!(held.graphs, changed.graphs);
    }
    for held in [gone, also_gone] {
        assert!(held.symbols.function(function).is_none());
        assert_eq!(held.graphs.len(), 1);
    }
    Ok(())
}

#[test]
fn deleting_an_interface_a_class_came_to_have_is_asked_about() -> Outcome {
    let mut fixture = Fixture::new()?;
    let interface = fixture.declare(&Refactor::CreateInterface)?;
    let class = fixture.declare(&Refactor::CreateClass)?;
    let base = fixture.snapshot()?;
    let deleted = version(&base, |f| {
        f.plan_commit(&Refactor::Delete(interface))?;
        Ok(())
    })?;
    let had = version(&base, |f| {
        f.plan_commit(&Refactor::Implement {
            class,
            interface,
            has: true,
        })?;
        Ok(())
    })?;
    let reason = Reason::DeletedAndUsed;
    for held in disputed(&base, &deleted, &had, interface, reason)?.concat() {
        let kept = held.symbols.declares(interface);
        let found = held.symbols.class(class).ok_or("the class is gone")?;
        assert_eq!(found.implements.contains(&interface), kept);
    }
    Ok(())
}

#[test]
fn removing_a_case_a_new_value_holds_is_asked_about() -> Outcome {
    let mut fixture = Fixture::new()?;
    let of = fixture.declare(&Refactor::CreateEnumeration)?;
    let draft = |name: &str| CaseDraft {
        id: None,
        name: name.into(),
    };
    fixture.plan_commit(&Refactor::SetCases {
        id: of,
        cases: Vec::from([draft("Open"), draft("Shut")]),
    })?;
    let base = fixture.snapshot()?;
    let held = base.symbols.enumeration(of).ok_or("no enumeration")?;
    let [open, shut] = held.cases.as_slice() else {
        return Err("expected two cases".into());
    };
    let (open, shut) = (open.clone(), shut.id);
    let removed = version(&base, |f| {
        let cases = Vec::from([CaseDraft {
            id: Some(open.id),
            name: open.name.to_string(),
        }]);
        f.plan_commit(&Refactor::SetCases { id: of, cases })?;
        Ok(())
    })?;
    let used = version(&base, |f| {
        let ty = DataType::Enum(of);
        let scope = Scope::Member;
        let id = f.declare(&Refactor::CreateVariable { scope, ty })?;
        let value = Literal::Case { of, case: shut };
        f.plan_commit(&Refactor::SetDefault { id, value })?;
        Ok(())
    })?;
    let reason = Reason::DeletedAndUsed;
    for held in disputed(&base, &removed, &used, of, reason)?.concat() {
        let found = held.symbols.enumeration(of).ok_or("no enumeration")?;
        let kept = found.case(shut).is_some();
        assert_eq!(held.symbols.variables.len(), usize::from(kept));
    }
    Ok(())
}

#[test]
fn removing_a_case_a_new_record_holds_inside_it_is_asked_about() -> Outcome {
    let mut fixture = Fixture::new()?;
    let of = fixture.declare(&Refactor::CreateEnumeration)?;
    let draft = |name: &str| CaseDraft {
        id: None,
        name: name.into(),
    };
    fixture.plan_commit(&Refactor::SetCases {
        id: of,
        cases: Vec::from([draft("Open"), draft("Shut")]),
    })?;
    let cases = fixture.authoring.symbols().enumeration(of);
    let cases = cases.ok_or("no enumeration")?.cases.clone();
    let [open, shut] = cases.as_slice() else {
        return Err("expected two cases".into());
    };
    let outer = fixture.declare(&Refactor::CreateStructure)?;
    let held = Literal::Case { of, case: open.id };
    fixture.plan_commit(&Refactor::SetFields {
        id: outer,
        fields: Vec::from([
            field("door", held),
            field("width", Literal::default_of(DataType::Float)),
        ]),
    })?;
    let base = fixture.snapshot()?;
    let fields = base.symbols.structure(outer).ok_or("no structure")?;
    let door = fields.fields.first().ok_or("no field")?.id;
    let removed = version(&base, |f| {
        let cases = Vec::from([CaseDraft {
            id: Some(open.id),
            name: open.name.to_string(),
        }]);
        f.plan_commit(&Refactor::SetCases { id: of, cases })?;
        Ok(())
    })?;
    let used = version(&base, |f| {
        let ty = DataType::Struct(outer);
        let scope = Scope::Member;
        let id = f.declare(&Refactor::CreateVariable { scope, ty })?;
        let value = Literal::Record {
            of: outer,
            fields: Box::from([(door, Literal::Case { of, case: shut.id })]),
        };
        f.plan_commit(&Refactor::SetDefault { id, value })?;
        Ok(())
    })?;
    let reason = Reason::DeletedAndUsed;
    for held in disputed(&base, &removed, &used, of, reason)?.concat() {
        let found = held.symbols.enumeration(of).ok_or("no enumeration")?;
        let kept = found.case(shut.id).is_some();
        assert_eq!(held.symbols.variables.len(), usize::from(kept));
    }
    Ok(())
}

#[test]
fn an_interface_that_stops_being_one_while_a_class_came_to_have_it_is_asked_about() -> Outcome {
    let mut fixture = Fixture::new()?;
    let interface = fixture.declare(&Refactor::CreateInterface)?;
    let class = fixture.declare(&Refactor::CreateClass)?;
    let base = fixture.snapshot()?;
    let mut plain = base.clone();
    let classes = plain.symbols.classes.iter_mut();
    for held in classes.filter(|held| held.id == interface) {
        held.sort = ClassSort::Concrete;
    }
    let had = version(&base, |f| {
        f.plan_commit(&Refactor::Implement {
            class,
            interface,
            has: true,
        })?;
        Ok(())
    })?;
    let reason = Reason::DeletedAndUsed;
    for held in disputed(&base, &plain, &had, interface, reason)?.concat() {
        let kept = held.symbols.is_interface(interface);
        let found = held.symbols.class(class).ok_or("the class is gone")?;
        assert_eq!(found.implements.contains(&interface), kept);
    }
    Ok(())
}

#[test]
fn deleting_a_variable_a_class_came_to_start_is_asked_about() -> Outcome {
    let mut fixture = Fixture::new()?;
    let class = fixture.declare(&Refactor::CreateClass)?;
    let derived = fixture.declare(&Refactor::CreateClass)?;
    fixture.plan_commit(&Refactor::Reparent {
        class: derived,
        base: Some(class),
    })?;
    let member = fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Class(class),
        ty: DataType::Integer,
    })?;
    let base = fixture.snapshot()?;
    let deleted = version(&base, |f| {
        f.plan_commit(&Refactor::DeleteVariable(member))?;
        Ok(())
    })?;
    let started = version(&base, |f| {
        f.plan_commit(&Refactor::SetStart {
            class: derived,
            member,
            value: Some(Literal::Integer(7)),
        })?;
        Ok(())
    })?;
    let reason = Reason::DeletedAndUsed;
    for held in disputed(&base, &deleted, &started, member, reason)?.concat() {
        let kept = held.symbols.declares(member);
        let found = held.symbols.class(derived).ok_or("the class is gone")?;
        assert_eq!(!found.defaults.is_empty(), kept);
    }
    Ok(())
}
