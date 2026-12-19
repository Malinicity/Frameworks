//! Structures, macros, replacement and imports through the interface messages.

use super::*;

#[test]
fn a_structure_gets_named_fields_and_becomes_the_type_of_a_variable() -> Outcome {
    let mut studio = studio()?;
    act(&mut studio, Act::Create(NewSymbol::Structure));
    let info = selected(&studio)?;
    rename(&mut studio, "DamageInfo");
    act(&mut studio, Act::Port(false, PortEdit::Add));
    act(
        &mut studio,
        Act::Port(false, PortEdit::Name(0, "amount".into())),
    );
    act(
        &mut studio,
        Act::Port(false, PortEdit::Type(0, DataType::Float)),
    );
    act(&mut studio, Act::ApplySignature);
    act(&mut studio, Act::Create(NewSymbol::Member));
    let variable = selected(&studio)?;
    act(&mut studio, Act::Retype(DataType::Struct(info)));
    act(&mut studio, Act::Value(String::from("{ amount: 12.5 }")));
    act(&mut studio, Act::CommitValue);
    assert_eq!(studio.declarations.error, None);
    let document = studio.workspace.document().ok_or(GraphError::Unresolved)?;
    let symbols = document.authoring().symbols();
    let declared = symbols.variable(variable).ok_or(GraphError::Unresolved)?;
    assert_eq!(declared.ty(), DataType::Struct(info));
    assert_eq!(symbols.value_text(&declared.default), "{ amount: 12.5 }");
    Ok(())
}

#[test]
fn selected_nodes_become_a_macro_that_expands_back() -> Outcome {
    let mut studio = studio()?;
    let main = studio.workspace.active;
    add(&mut studio, Kind::Print)?;
    act(
        &mut studio,
        Act::Extract(visual::authoring::Extraction::Macro),
    );
    let made = selected(&studio)?;
    let graph = studio.session().graph();
    assert!(!graph.nodes().any(|found| found.kind() == Kind::Print));
    let usage = graph
        .nodes()
        .find(|found| found.kind() == Kind::Expand(made));
    let usage = usage
        .map(|found| found.id())
        .ok_or(GraphError::MissingNode)?;
    assert_eq!(studio.workspace.active, main);
    studio.select(Some(usage));
    act(&mut studio, Act::Expand);
    let kinds: Vec<Kind> = studio.session().graph().nodes().map(|n| n.kind()).collect();
    assert_eq!(kinds, [Kind::Print]);
    Ok(())
}

#[test]
fn a_node_chosen_to_be_replaced_is_replaced_by_the_next_one_added() -> Outcome {
    let mut studio = studio()?;
    add(&mut studio, Kind::Literal(DataType::Integer))?;
    act(&mut studio, Act::Replace);
    send(&mut studio, Message::Add(Kind::Literal(DataType::Text)));
    let kinds: Vec<Kind> = studio.session().graph().nodes().map(|n| n.kind()).collect();
    assert_eq!(kinds, [Kind::Literal(DataType::Text)]);
    assert_eq!(studio.declarations.replacing, None);
    Ok(())
}

#[test]
fn the_definition_of_a_field_is_the_structure_that_declares_it() -> Outcome {
    let mut studio = studio()?;
    act(&mut studio, Act::Create(NewSymbol::Structure));
    let info = selected(&studio)?;
    act(&mut studio, Act::Port(false, PortEdit::Add));
    act(&mut studio, Act::ApplySignature);
    let document = studio.workspace.document().ok_or(GraphError::Unresolved)?;
    let symbols = document.authoring().symbols();
    let structure = symbols.structure(info).ok_or(GraphError::Unresolved)?;
    let field = structure.fields.first().ok_or(GraphError::Unresolved)?.id;
    let node = add(&mut studio, Kind::Field(field))?;
    studio.select(Some(node));
    act(&mut studio, Act::Definition);
    assert_eq!(studio.declarations.selected(), Some(info));
    Ok(())
}

#[test]
fn a_class_of_another_open_document_is_imported_once() -> Outcome {
    let mut studio = studio()?;
    act(&mut studio, Act::Create(NewSymbol::Class));
    let class = selected(&studio)?;
    rename(&mut studio, "CharacterStats");
    let source = studio.workspace.document().ok_or(GraphError::Unresolved)?;
    let source = source.id();
    // Only the class of the demonstration, which is open too.
    assert_eq!(studio.importable().len(), 1);

    studio.workspace.create()?;
    drop(studio.shown(""));
    assert_eq!(studio.importable().len(), 2);
    act(&mut studio, Act::Import(source, Some(class)));
    let document = studio.workspace.document().ok_or(GraphError::Unresolved)?;
    let imports = &document.authoring().symbols().imports;
    let found: Vec<_> = imports
        .iter()
        .map(|import| (&*import.name, import.document, import.symbol))
        .collect();
    assert_eq!(found, [("CharacterStats", source, Some(class))]);
    assert_eq!(studio.importable().len(), 1);

    send(&mut studio, Message::Undo);
    assert_eq!(studio.importable().len(), 2);
    Ok(())
}

#[test]
fn findings_about_an_import_follow_the_document_it_comes_from() -> Outcome {
    use visual::authoring::Code;
    let mut studio = studio()?;
    let home = studio.workspace.active;
    act(&mut studio, Act::Create(NewSymbol::Class));
    let class = selected(&studio)?;
    let source = studio.workspace.document().ok_or(GraphError::Unresolved)?;
    let source = source.id();

    studio.workspace.create()?;
    drop(studio.shown(""));
    let importer = studio.workspace.active;
    act(&mut studio, Act::Import(source, Some(class)));
    let codes = |studio: &Studio| -> Vec<Code> {
        let findings = studio.declarations.findings().iter();
        findings.map(|finding| finding.code).collect()
    };
    assert_eq!(codes(&studio), []);

    studio.workspace.open(home);
    drop(studio.shown(""));
    act(&mut studio, Act::Delete(class));
    studio.workspace.open(importer);
    drop(studio.shown(""));
    studio.follow_declarations();
    assert_eq!(codes(&studio), [Code::MissingImport]);
    Ok(())
}
