//! A merge asks about a deletion when the other side came to hold what names
//! the deleted declaration, and whichever side is kept can be read back.

use crate::merging::{proposal, version};
use crate::support::{Fixture, Made, Outcome};
use visual::authoring::Refactor;
use visual::document::{DocumentData, Loss, MergeError, Reason, Side, Subject, decode, encode};
use visual::graph::SymbolId;
use visual::semantic::{AnimationEdit, Beat, Dialogue, Held, Then};

/// What the choices leave when one side holds what the other deleted.
pub struct Choice {
    /// The merge that keeps what is used.
    pub used: DocumentData,
    /// The merge that keeps the deletion, and what it takes with it.
    pub deleted: DocumentData,
    pub lost: Vec<Loss>,
    pub holder: SymbolId,
}

/// A document that holds only what `declared` makes, not yet named by anything.
fn declaring(declared: &Refactor) -> Made<(DocumentData, SymbolId)> {
    let mut fixture = Fixture::new()?;
    let id = fixture.declare(declared)?;
    Ok((fixture.snapshot()?, id))
}

/// `merged` as it is after being written and read.
pub fn loads(merged: &DocumentData) -> Made<DocumentData> {
    let text = encode(merged).map_err(|error| error.problem.message())?;
    Ok(decode(&text).map_err(|error| error.problem.message())?)
}

/// Deleting `gone` on one side, as `delete` does, while `using` comes to name
/// it on the other is asked about, whichever side did which.
pub fn asked(
    base: &DocumentData,
    gone: SymbolId,
    delete: &Refactor,
    using: impl Fn(&mut Fixture) -> Made<SymbolId>,
) -> Made<Vec<Choice>> {
    let deleted = version(base, |f| {
        f.plan_commit(delete)?;
        Ok(())
    })?;
    let mut holder = None;
    let used = version(base, |f| {
        holder = Some(using(f)?);
        Ok(())
    })?;
    let holder = holder.ok_or("nothing holds it")?;
    let mut left = Vec::new();
    for (local, external, kept, dropped) in [
        (&deleted, &used, Side::External, Side::Local),
        (&used, &deleted, Side::Local, Side::External),
    ] {
        let proposal = proposal(base, local, external)?;
        if proposal.conflicts().is_empty() {
            loads(&proposal.resolve(&[]).map_err(MergeError::message)?)?;
        }
        let [conflict] = proposal.conflicts() else {
            return Err("expected the deletion to be asked about".into());
        };
        assert_eq!(conflict.subject, Subject::Declaration(gone));
        assert_eq!(conflict.reason, Reason::DeletedAndUsed);
        let read = |side: Side| -> Made<DocumentData> {
            loads(&proposal.resolve(&[side]).map_err(MergeError::message)?)
        };
        let lost = proposal.consequences(&[dropped]);
        left.push(Choice {
            used: read(kept)?,
            deleted: read(dropped)?,
            lost: lost.map_err(MergeError::message)?,
            holder,
        });
    }
    Ok(left)
}

/// What names `gone` stays, and is diagnosed, when the deletion is kept.
fn stays(gone: SymbolId, left: &[Choice]) {
    for choice in left {
        assert!(choice.used.symbols.declares(gone));
        assert!(!choice.deleted.symbols.declares(gone));
        assert!(choice.used.symbols.content(choice.holder).is_some());
        assert!(choice.deleted.symbols.content(choice.holder).is_some());
        assert!(choice.lost.is_empty(), "{:?}", choice.lost);
    }
}

#[test]
fn deleting_a_structure_a_new_table_is_of_is_asked_about() -> Outcome {
    let (base, structure) = declaring(&Refactor::CreateStructure)?;
    let table = Refactor::CreateTable(structure);
    let delete = Refactor::Delete(structure);
    let left = asked(&base, structure, &delete, |f| f.declare(&table))?;
    stays(structure, &left);
    Ok(())
}

#[test]
fn deleting_a_class_a_new_timeline_belongs_to_is_asked_about() -> Outcome {
    let (base, class) = declaring(&Refactor::CreateClass)?;
    let timeline = Refactor::CreateTimeline(class);
    let delete = Refactor::Delete(class);
    for choice in asked(&base, class, &delete, |f| f.declare(&timeline))? {
        assert!(choice.used.symbols.declares(class));
        assert!(choice.used.symbols.content(choice.holder).is_some());
        // A timeline goes with its class, as when the class is deleted here.
        assert!(!choice.deleted.symbols.declares(class));
        assert!(choice.deleted.symbols.content(choice.holder).is_none());
        let timeline = Subject::Declaration(choice.holder);
        assert_eq!(choice.lost, [Loss::Content(timeline)]);
    }
    Ok(())
}

#[test]
fn deleting_a_dialogue_a_new_dialogue_calls_is_asked_about() -> Outcome {
    let (base, called) = declaring(&Refactor::CreateDialogue)?;
    let left = asked(&base, called, &Refactor::Delete(called), |f| {
        let id = f.declare(&Refactor::CreateDialogue)?;
        let beat = Beat::Call {
            dialogue: Some(called),
            then: Then::End,
        };
        let what = Box::new(Held::Dialogue(Dialogue { beats: vec![beat] }));
        f.plan_commit(&Refactor::SetContent { id, what })?;
        Ok(id)
    })?;
    stays(called, &left);
    Ok(())
}

#[test]
fn deleting_a_class_a_new_state_machine_is_built_by_is_asked_about() -> Outcome {
    let (base, class) = declaring(&Refactor::CreateClass)?;
    let left = asked(&base, class, &Refactor::Delete(class), |f| {
        let id = f.declare(&Refactor::CreateAnimation)?;
        let edit = AnimationEdit::Bind {
            class: Some(class),
            player: "".into(),
        };
        f.plan_commit(&Refactor::EditAnimation { id, edit })?;
        Ok(id)
    })?;
    stays(class, &left);
    Ok(())
}
