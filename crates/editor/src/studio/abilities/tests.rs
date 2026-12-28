//! Ability graphs through the messages the interface sends.

use crate::studio::contents::{Msg as Content, RowMsg, RowPart};
use crate::studio::declare::{Act, ClassChange, NewSymbol};
use crate::studio::given::{Asked, Msg as Given, Slot};
use crate::studio::{Message, Studio, node_palette};
use visual::authoring::{Code, PortDraft, Refactor};
use visual::graph::{
    AbilityNode, DataType, Endpoint, GraphError, Kind, Literal, NodeId, Pin, Service, SymbolId,
};
use visual::semantic::relations::CalculationRole;
use visual::semantic::{Purity, SymbolError, Symbols};

type Outcome = Result<(), GraphError>;

/// The structure of the table of abilities, and its column of graphs.
const TABLE: &str = "Ability";
const COLUMN: &str = "Graph";

fn send(studio: &mut Studio, message: Message) {
    drop(studio.update(message));
}

fn act(studio: &mut Studio, act: Act) {
    send(studio, Message::Declare(act));
}

fn row(studio: &mut Studio, message: RowMsg) {
    send(studio, Message::Content(Content::Rows(message)));
}

fn studio() -> Result<Studio, GraphError> {
    let mut studio = Studio::new()?;
    studio.workspace.create()?;
    drop(studio.shown(""));
    studio.follow_declarations();
    Ok(studio)
}

fn symbols(studio: &Studio) -> Result<&Symbols, GraphError> {
    let authoring = studio.authoring().ok_or(GraphError::Unresolved)?;
    Ok(authoring.symbols())
}

fn selected(studio: &Studio) -> Result<SymbolId, GraphError> {
    studio.declarations.selected().ok_or(GraphError::Unresolved)
}

fn is_ability(studio: &Studio, class: SymbolId) -> Result<bool, GraphError> {
    let held = symbols(studio)?.class(class);
    Ok(held.ok_or(GraphError::Unresolved)?.ability)
}

/// A class that is an ability, and its name.
fn ability(studio: &mut Studio) -> Result<(SymbolId, String), GraphError> {
    act(studio, Act::Create(NewSymbol::Class));
    let class = selected(studio)?;
    act(studio, Act::Class(ClassChange::Ability(true)));
    let held = symbols(studio)?.class(class);
    let name = held.ok_or(GraphError::Unresolved)?.name.to_string();
    Ok((class, name))
}

/// The table whose structure has this name, and that structure.
fn table(studio: &Studio, structure: &str) -> Result<(SymbolId, SymbolId), GraphError> {
    let symbols = symbols(studio)?;
    let found = symbols.contents.iter().find_map(|content| {
        let of = content.table()?.of;
        let held = symbols.structure(of)?;
        (*held.name == *structure).then_some((content.id, of))
    });
    found.ok_or(GraphError::Unresolved)
}

fn field(studio: &Studio, structure: SymbolId, name: &str) -> Result<Option<SymbolId>, GraphError> {
    let held = symbols(studio)?.structure(structure);
    let held = held.ok_or(GraphError::Unresolved)?;
    let found = held.fields.iter().find(|port| *port.name == *name);
    Ok(found.map(|port| port.id))
}

fn cell(studio: &Studio, at: SymbolId, field: SymbolId) -> Option<Literal> {
    let content = symbols(studio).ok()?.content(at)?;
    let row = content.table()?.rows.first()?;
    row.own(field).cloned()
}

fn offered(studio: &Studio) -> usize {
    let graph = studio.workspace.active.graph();
    let Some(authoring) = studio.authoring() else {
        return 0;
    };
    let kinds = node_palette::palette(authoring, graph).into_iter();
    let ability = kinds.filter(|(_, kind)| {
        matches!(kind, Kind::Service(Service::Ability(_), _))
            && authoring.symbols().visible(*kind, graph).is_ok()
    });
    ability.count()
}

fn placed(studio: &mut Studio, node: AbilityNode) -> Result<NodeId, GraphError> {
    send(
        studio,
        Message::Add(Kind::Service(Service::Ability(node), None)),
    );
    studio.selected().ok_or(GraphError::MissingNode)
}

#[test]
fn a_class_becomes_an_ability_and_undo_and_redo_keep_the_mark() -> Outcome {
    let mut studio = studio()?;
    let (class, _) = ability(&mut studio)?;
    assert!(is_ability(&studio, class)?);
    send(&mut studio, Message::Undo);
    assert!(!is_ability(&studio, class)?);
    send(&mut studio, Message::Redo);
    assert!(is_ability(&studio, class)?);
    Ok(())
}

#[test]
fn a_class_that_extends_another_is_not_made_an_ability() -> Outcome {
    let mut studio = studio()?;
    act(&mut studio, Act::Create(NewSymbol::Class));
    let base = selected(&studio)?;
    act(&mut studio, Act::Create(NewSymbol::Class));
    let class = selected(&studio)?;
    act(&mut studio, Act::Base(Some(base)));
    act(&mut studio, Act::Class(ClassChange::Ability(true)));
    assert!(!is_ability(&studio, class)?);
    assert_eq!(
        studio.declarations.error,
        Some(SymbolError::AbilityClass.message())
    );
    Ok(())
}

#[test]
fn the_palette_offers_ability_nodes_only_in_the_functions_of_an_ability() -> Outcome {
    let mut studio = studio()?;
    assert_eq!(offered(&studio), 0);
    let (class, _) = ability(&mut studio)?;
    act(&mut studio, Act::Class(ClassChange::Method));
    let function = selected(&studio)?;
    let held = symbols(&studio)?.function(function);
    assert_eq!(held.and_then(|held| held.owner), Some(class));
    assert_eq!(offered(&studio), AbilityNode::ALL.len());
    Ok(())
}

#[test]
fn the_graph_column_of_a_row_takes_an_ability_class_as_one_step() -> Outcome {
    let mut studio = studio()?;
    let (_, name) = ability(&mut studio)?;
    act(&mut studio, Act::Create(NewSymbol::Host));
    assert_eq!(studio.ability_classes(), std::slice::from_ref(&name));
    let (rows, structure) = table(&studio, TABLE)?;
    let column = field(&studio, structure, COLUMN)?.ok_or(GraphError::Unresolved)?;
    act(&mut studio, Act::Select(rows));
    row(&mut studio, RowMsg::Add);
    row(&mut studio, RowMsg::Pick(column, name.clone()));
    let chosen = Some(Literal::Text(name.into()));
    assert_eq!(cell(&studio, rows, column), chosen);
    send(&mut studio, Message::Undo);
    assert_eq!(cell(&studio, rows, column), None);
    Ok(())
}

#[test]
fn a_table_of_abilities_without_the_column_is_given_it() -> Outcome {
    let mut studio = studio()?;
    act(&mut studio, Act::Create(NewSymbol::Host));
    let (rows, structure) = table(&studio, TABLE)?;
    let held = symbols(&studio)?.structure(structure);
    let held = held.ok_or(GraphError::Unresolved)?;
    // What a table made before abilities could be graphs lacks.
    const LATER: [&str; 5] = [COLUMN, "Triggers", "Activation", "NetExecution", "Tags"];
    let added = |name: &str| LATER.contains(&name);
    let kept = held.fields.iter().filter(|port| !added(&port.name));
    let fields: Vec<PortDraft> = kept
        .map(|port| PortDraft {
            id: Some(port.id),
            name: port.name.to_string(),
            default: port.default.clone(),
        })
        .collect();
    act(&mut studio, Act::Select(rows));
    let older = Refactor::SetFields {
        id: structure,
        fields,
    };
    studio.refactor(&older, "Fields changed");
    assert_eq!(field(&studio, structure, COLUMN)?, None);
    act(&mut studio, Act::Select(rows));
    row(&mut studio, RowMsg::Complete);
    for name in LATER {
        assert!(field(&studio, structure, name)?.is_some(), "{name}");
    }
    send(&mut studio, Message::Undo);
    assert_eq!(field(&studio, structure, COLUMN)?, None);
    Ok(())
}

/// Give the table of `structure` one row called `name`.
fn named_row(studio: &mut Studio, structure: &str, name: &str) -> Outcome {
    let (rows, _) = table(studio, structure)?;
    act(studio, Act::Select(rows));
    row(studio, RowMsg::Add);
    row(studio, RowMsg::Type(RowPart::Name, String::from(name)));
    row(studio, RowMsg::Commit(RowPart::Name));
    Ok(())
}

#[test]
fn the_text_inputs_of_ability_nodes_offer_the_rows_they_name() -> Outcome {
    let mut studio = studio()?;
    act(&mut studio, Act::Create(NewSymbol::Rules));
    named_row(&mut studio, "Effect", "Hurt")?;
    named_row(&mut studio, "Attribute", "Health")?;
    named_row(&mut studio, "Tag", "Event.Strike")?;
    ability(&mut studio)?;
    act(&mut studio, Act::Class(ClassChange::Method));
    for (node, expected) in [
        (AbilityNode::Apply, "Hurt"),
        (AbilityNode::AttributeChanged, "Health"),
        (AbilityNode::WaitEvent, "Event.Strike"),
    ] {
        let node = placed(&mut studio, node)?;
        let input = Endpoint {
            node,
            pin: Pin::Slot(0),
        };
        let asked = Asked {
            tab: studio.workspace.active,
            revision: studio.session().revision(),
            slot: Slot::Input(input),
            area: None,
        };
        send(&mut studio, Message::Given(Given::Ask(asked)));
        send(&mut studio, Message::Given(Given::Choose(0)));
        let held = studio.session().graph().node(node);
        let given = held.and_then(|held| held.given(Pin::Slot(0)).cloned());
        assert_eq!(given, Some(Literal::Text(expected.into())));
        let text = held.and_then(|held| held.input_type(Pin::Slot(0)));
        assert_eq!(text, Some(visual::graph::ValueType::Data(DataType::Text)));
    }
    Ok(())
}

#[test]
fn unmarking_a_class_with_ability_nodes_loses_nothing_unsaid() -> Outcome {
    let mut studio = studio()?;
    let (class, _) = ability(&mut studio)?;
    act(&mut studio, Act::Class(ClassChange::Method));
    let graph = studio.workspace.active;
    let node = placed(&mut studio, AbilityNode::Commit)?;
    act(&mut studio, Act::Select(class));
    act(&mut studio, Act::Class(ClassChange::Ability(false)));
    assert!(!is_ability(&studio, class)?);
    // The nodes stay where they are, and each is reported as out of place.
    send(&mut studio, Message::OpenGraph(graph));
    assert!(studio.session().graph().node(node).is_some());
    let authoring = studio.authoring().ok_or(GraphError::Unresolved)?;
    let findings = authoring.diagnostics();
    let reported = findings
        .iter()
        .any(|held| held.node == Some(node) && held.code == Code::OutOfScope);
    assert!(reported);
    send(&mut studio, Message::Undo);
    assert!(is_ability(&studio, class)?);
    Ok(())
}

#[test]
fn the_cells_of_a_calculation_and_an_execution_offer_pure_functions() -> Outcome {
    let mut studio = studio()?;
    // The output of the function names an attribute, so it can write one.
    act(&mut studio, Act::Create(NewSymbol::Rules));
    named_row(&mut studio, "Attribute", "amount")?;
    act(&mut studio, Act::Create(NewSymbol::Function));
    let function = selected(&studio)?;
    let signature = Refactor::SetSignature {
        id: function,
        inputs: Vec::new(),
        outputs: vec![PortDraft {
            id: None,
            name: String::from("amount"),
            default: Literal::Float(Default::default()),
        }],
    };
    studio.refactor(&signature, "Signature changed");
    assert!(
        studio.calculations(CalculationRole::Magnitude).is_empty(),
        "it is not pure yet"
    );
    let pure = Refactor::SetPurity {
        id: function,
        purity: Purity::Pure,
    };
    studio.refactor(&pure, "Purity changed");
    let named = studio.calculations(CalculationRole::Magnitude);
    assert_eq!(named.len(), 1);
    assert_eq!(studio.calculations(CalculationRole::Execution), named);
    for (table, column) in [("Change", "Calculation"), ("Effect", "Execution")] {
        let offered = studio.named_in(table, column).map(|(names, _)| names);
        assert_eq!(offered.as_ref(), Some(&named), "{table}.{column}");
    }
    assert!(studio.named_in("Change", "Attribute").is_none());
    Ok(())
}

/// The names of the fields of the structure of the table of `of`.
fn columns(studio: &Studio, of: &str) -> Result<Vec<String>, GraphError> {
    let (_, structure) = table(studio, of)?;
    let held = symbols(studio)?.structure(structure);
    let held = held.ok_or(GraphError::Unresolved)?;
    let names = held.fields.iter().map(|port| port.name.to_string());
    let mut names: Vec<String> = names.collect();
    names.sort_unstable();
    Ok(names)
}

/// Take from the table of `of` every column but `kept`, as an older table lacks them.
fn older(studio: &mut Studio, of: &str, kept: &str) -> Outcome {
    let (rows, structure) = table(studio, of)?;
    let held = symbols(studio)?.structure(structure);
    let held = held.ok_or(GraphError::Unresolved)?;
    let fields = held.fields.iter().filter(|port| *port.name == *kept);
    let fields = fields.map(|port| PortDraft {
        id: Some(port.id),
        name: port.name.to_string(),
        default: port.default.clone(),
    });
    let refactor = Refactor::SetFields {
        id: structure,
        fields: fields.collect(),
    };
    act(studio, Act::Select(rows));
    studio.refactor(&refactor, "Fields changed");
    Ok(())
}

#[test]
fn an_older_table_of_the_game_is_given_every_column_it_lacks() -> Outcome {
    let mut studio = studio()?;
    act(&mut studio, Act::Create(NewSymbol::Rules));
    act(&mut studio, Act::Create(NewSymbol::Host));
    for (of, kept) in [
        ("Ability", "Effect"),
        ("Change", "Effect"),
        ("Effect", "Policy"),
    ] {
        let all = columns(&studio, of)?;
        older(&mut studio, of, kept)?;
        assert_eq!(columns(&studio, of)?, [kept]);
        let (rows, _) = table(&studio, of)?;
        act(&mut studio, Act::Select(rows));
        row(&mut studio, RowMsg::Complete);
        assert_eq!(columns(&studio, of)?, all, "{of}");
    }
    Ok(())
}

/// A pure document function of these ports, which are numbers.
fn pure(studio: &mut Studio, inputs: &[&str], outputs: &[&str]) -> Outcome {
    act(studio, Act::Create(NewSymbol::Function));
    let function = selected(studio)?;
    let ports = |names: &[&str]| {
        let ports = names.iter().map(|name| PortDraft {
            id: None,
            name: String::from(*name),
            default: Literal::Float(Default::default()),
        });
        ports.collect::<Vec<_>>()
    };
    let signature = Refactor::SetSignature {
        id: function,
        inputs: ports(inputs),
        outputs: ports(outputs),
    };
    studio.refactor(&signature, "Signature changed");
    let pure = Refactor::SetPurity {
        id: function,
        purity: Purity::Pure,
    };
    studio.refactor(&pure, "Purity changed");
    Ok(())
}

#[test]
fn a_function_that_a_build_would_refuse_is_not_offered() -> Outcome {
    let mut studio = studio()?;
    pure(&mut studio, &["x"], &["result"])?;
    for (table, column) in [("Change", "Calculation"), ("Effect", "Execution")] {
        let offered = studio.named_in(table, column).map(|(names, _)| names);
        assert_eq!(offered, Some(Vec::new()), "{table}.{column}");
    }
    Ok(())
}
