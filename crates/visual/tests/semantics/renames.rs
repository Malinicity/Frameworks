//! What a new name of a row, a class, a function or a dialogue rewrites besides the cells
//! of its own table: the moved rows, the ports of the calculations and the pins of the
//! ability nodes. What cannot be rewritten refuses the whole rename.

use super::retarget::{Cells, cell, fill, said, table_of};
use super::support::{Fixture, Made, Outcome, port};
use visual::authoring::{Extraction, Refactor, Renaming};
use visual::document::GraphId;
use visual::graph::{AbilityNode, DataType, Kind, Literal, NodeId, Pin, Service, SymbolId};
use visual::semantic::relations::{CalculationRole, Calculations, Subject, functions_named};
use visual::semantic::{Content, Purity};

/// Rename the row at `at` of the table of `kind`, as the panel of a table does.
fn rename_row(fixture: &mut Fixture, kind: &str, at: usize, name: &str) -> Outcome {
    let (table, _) = table_of(fixture, kind)?;
    fixture.plan_commit(&Refactor::RenameRow {
        table,
        row: at,
        name: name.into(),
        calculations: Calculations::new(),
    })?;
    Ok(())
}

#[test]
fn a_moved_row_follows_what_it_leads_to() -> Outcome {
    let mut fixture = Fixture::new()?;
    fixture.declare(&Refactor::CreateItems)?;
    fixture.declare(&Refactor::CreateHost)?;
    let dialogue = fixture.declare(&Refactor::CreateDialogue)?;
    fixture.rename(dialogue, "Blacksmith")?;
    fill(&mut fixture, "Item", &[("Tonic", &[])])?;
    let item: Cells<'_> = &[("Old", said("Potion")), ("New", said("Tonic"))];
    let talk: Cells<'_> = &[
        ("Class", said("Dialogue")),
        ("Old", said("Forge")),
        ("New", said("Blacksmith")),
    ];
    fill(&mut fixture, "Moved", &[("item", item), ("talk", talk)])?;

    rename_row(&mut fixture, "Item", 0, "Elixir")?;
    assert_eq!(cell(&fixture, "Moved", 0, "New")?, "Elixir");
    assert_eq!(cell(&fixture, "Moved", 0, "Old")?, "Potion");
    fixture.rename(dialogue, "Smith")?;
    assert_eq!(cell(&fixture, "Moved", 1, "New")?, "Smith");
    Ok(())
}

/// A pure function of the document called `name`, with these number ports.
fn calculation(
    fixture: &mut Fixture,
    name: &str,
    inputs: &[&str],
    outputs: &[&str],
) -> Made<SymbolId> {
    let made = fixture.plan_commit(&Refactor::CreateFunction)?;
    let (id, graph) = (
        made.symbol.ok_or("no function")?,
        made.graph.ok_or("no graph")?,
    );
    let renamed = fixture.authoring.rename_graph(graph, name);
    renamed.map_err(|error| error.message())?;
    let number = |name: &&str| port(None, name, Literal::Float(Default::default()));
    fixture.plan_commit(&Refactor::SetSignature {
        id,
        inputs: inputs.iter().map(number).collect(),
        outputs: outputs.iter().map(number).collect(),
    })?;
    let purity = Purity::Pure;
    fixture.plan_commit(&Refactor::SetPurity { id, purity })?;
    Ok(id)
}

fn ports(fixture: &Fixture, id: SymbolId) -> Made<Vec<String>> {
    let function = fixture.authoring.symbols().function(id);
    let function = function.ok_or("no function")?;
    let all = function.inputs.iter().chain(&function.outputs);
    Ok(all.map(|port| port.name.to_string()).collect())
}

#[test]
fn the_ports_of_a_calculation_follow_the_attribute_and_the_tag_they_read() -> Outcome {
    let mut fixture = Fixture::new()?;
    fixture.declare(&Refactor::CreateRules)?;
    let magnitude = calculation(
        &mut fixture,
        "blow",
        &["Source_power", "Target_power", "Caller_Hit_Kind"],
        &["power"],
    )?;
    let execution = calculation(&mut fixture, "drain", &["Target_power"], &["power"])?;
    // A function no table names is no calculation, whatever its ports are called.
    let other = calculation(&mut fixture, "plain", &["Source_power"], &["power"])?;
    fill(&mut fixture, "Attribute", &[("power", &[])])?;
    fill(&mut fixture, "Tag", &[("Hit.Kind", &[])])?;
    let blow: Cells<'_> = &[("Calculation", said("blow"))];
    fill(&mut fixture, "Change", &[("a", blow)])?;
    let drain: Cells<'_> = &[("Execution", said("drain"))];
    fill(&mut fixture, "Effect", &[("Drain", drain)])?;

    rename_row(&mut fixture, "Attribute", 0, "might")?;
    let read = ["Source_might", "Target_might", "Caller_Hit_Kind", "power"];
    assert_eq!(ports(&fixture, magnitude)?, read);
    assert_eq!(ports(&fixture, execution)?, ["Target_might", "might"]);
    assert_eq!(ports(&fixture, other)?, ["Source_power", "power"]);
    rename_row(&mut fixture, "Tag", 0, "Hit.Sort")?;
    assert_eq!(ports(&fixture, magnitude)?[2], "Caller_Hit_Sort");
    // It is one step of history.
    fixture.undo()?;
    assert_eq!(ports(&fixture, magnitude)?[2], "Caller_Hit_Kind");
    Ok(())
}

#[test]
fn the_tag_and_effect_ports_of_an_execution_follow_their_rows() -> Outcome {
    let mut fixture = Fixture::new()?;
    fixture.declare(&Refactor::CreateRules)?;
    let strike = calculation(
        &mut fixture,
        "strike",
        &["SourceTag_Hit_Kind", "TargetTag_Hit_Kind", "Roll"],
        &["Apply_Burn_Deep"],
    )?;
    fill(&mut fixture, "Tag", &[("Hit.Kind", &[])])?;
    let named: Cells<'_> = &[("Execution", said("strike"))];
    fill(
        &mut fixture,
        "Effect",
        &[("Drain", named), ("Burn.Deep", &[])],
    )?;

    rename_row(&mut fixture, "Tag", 0, "Hit.Sort")?;
    rename_row(&mut fixture, "Effect", 1, "Scorch")?;
    let read = [
        "SourceTag_Hit_Sort",
        "TargetTag_Hit_Sort",
        "Roll",
        "Apply_Scorch",
    ];
    assert_eq!(ports(&fixture, strike)?, read);
    Ok(())
}

#[test]
fn a_rename_that_a_port_cannot_follow_is_refused_whole() -> Outcome {
    let mut fixture = Fixture::new()?;
    fixture.declare(&Refactor::CreateRules)?;
    let drain = calculation(
        &mut fixture,
        "drain",
        &["Target_power"],
        &["power", "might"],
    )?;
    fill(&mut fixture, "Attribute", &[("power", &[])])?;
    let named: Cells<'_> = &[("Execution", said("drain"))];
    fill(&mut fixture, "Effect", &[("Drain", named)])?;
    assert!(rename_row(&mut fixture, "Attribute", 0, "might").is_err());
    assert!(rename_row(&mut fixture, "Attribute", 0, "no good").is_err());
    assert_eq!(ports(&fixture, drain)?, ["Target_power", "power", "might"]);
    let (table, _) = table_of(&fixture, "Attribute")?;
    let held = fixture.authoring.symbols().content(table);
    let held = held.and_then(Content::table).ok_or("no table")?;
    assert_eq!(&*held.rows.first().ok_or("no row")?.name, "power");
    Ok(())
}

/// The graph of the `Activated` function of a new ability class.
fn ability(fixture: &mut Fixture) -> Made<GraphId> {
    let class = fixture.declare(&Refactor::CreateClass)?;
    fixture.plan_commit(&Refactor::SetAbility {
        class,
        ability: true,
    })?;
    let made = fixture.plan_commit(&Refactor::CreateMethod(class))?;
    Ok(made.graph.ok_or("no graph")?)
}

const APPLY: Kind = Kind::Service(Service::Ability(AbilityNode::Apply), None);
const NAME: Pin = Pin::Slot(0);

fn give(fixture: &mut Fixture, graph: GraphId, node: NodeId, pin: Pin, text: &str) -> Outcome {
    use visual::graph::{Edit, Endpoint};
    let session = fixture.authoring.session(graph).ok_or("no graph")?;
    let revision = session.revision();
    let edit = Edit::Give(Endpoint { node, pin }, Some(said(text)));
    let applied = fixture.authoring.edit(graph).apply(revision, edit);
    applied.map_err(|error| error.message())?;
    Ok(())
}

fn written(fixture: &mut Fixture, graph: GraphId, node: NodeId, text: &str) -> Outcome {
    use visual::graph::Edit;
    let session = fixture.authoring.session(graph).ok_or("no graph")?;
    let revision = session.revision();
    let applied = fixture
        .authoring
        .edit(graph)
        .apply(revision, Edit::Literal(node, said(text)));
    applied.map_err(|error| error.message())?;
    Ok(())
}

fn given(fixture: &Fixture, graph: GraphId, node: NodeId) -> Option<Literal> {
    let session = fixture.authoring.session(graph)?;
    session.graph().node(node)?.given(NAME).cloned()
}

fn constant(fixture: &Fixture, graph: GraphId, node: NodeId) -> Option<Literal> {
    let session = fixture.authoring.session(graph)?;
    session.graph().node(node)?.literal().cloned()
}

#[test]
fn the_names_written_on_ability_nodes_follow_their_row() -> Outcome {
    let mut fixture = Fixture::new()?;
    fixture.declare(&Refactor::CreateRules)?;
    fill(&mut fixture, "Effect", &[("Hurt", &[])])?;
    let graph = ability(&mut fixture)?;
    let own = fixture.place_in(graph, APPLY, 0)?;
    give(&mut fixture, graph, own, NAME, "Hurt")?;
    let wired = fixture.place_in(graph, APPLY, 200)?;
    let literal = fixture.place_in(graph, Kind::Literal(DataType::Text), 400)?;
    written(&mut fixture, graph, literal, "Hurt")?;
    fixture.connect_in(graph, (literal, Pin::Value), (wired, NAME))?;

    rename_row(&mut fixture, "Effect", 0, "Damage")?;
    assert_eq!(given(&fixture, graph, own), Some(said("Damage")));
    assert_eq!(constant(&fixture, graph, literal), Some(said("Damage")));

    // A row of another document.
    let renaming = Renaming {
        subject: Subject::Row("Effect"),
        old: "Damage",
        new: "Harm",
        calculations: &Calculations::new(),
    };
    let plan = fixture.authoring.plan_renamed(&renaming);
    fixture.commit(plan.map_err(|error| error.message())?)?;
    assert_eq!(given(&fixture, graph, own), Some(said("Harm")));
    assert_eq!(constant(&fixture, graph, literal), Some(said("Harm")));
    Ok(())
}

#[test]
fn a_name_that_other_nodes_read_too_refuses_the_rename() -> Outcome {
    let mut fixture = Fixture::new()?;
    fixture.declare(&Refactor::CreateRules)?;
    fill(&mut fixture, "Effect", &[("Hurt", &[])])?;
    let graph = ability(&mut fixture)?;
    let apply = fixture.place_in(graph, APPLY, 0)?;
    let literal = fixture.place_in(graph, Kind::Literal(DataType::Text), 200)?;
    written(&mut fixture, graph, literal, "Hurt")?;
    fixture.connect_in(graph, (literal, Pin::Value), (apply, NAME))?;
    let print = fixture.place_in(graph, Kind::Print, 400)?;
    fixture.connect_in(graph, (literal, Pin::Value), (print, Pin::Message))?;

    assert!(rename_row(&mut fixture, "Effect", 0, "Damage").is_err());
    assert_eq!(constant(&fixture, graph, literal), Some(said("Hurt")));
    Ok(())
}

#[test]
fn a_name_from_a_constant_or_through_a_tunnel_refuses_the_rename() -> Outcome {
    let mut fixture = Fixture::new()?;
    fixture.declare(&Refactor::CreateRules)?;
    fill(&mut fixture, "Effect", &[("Hurt", &[])])?;
    let graph = ability(&mut fixture)?;
    let apply = fixture.place_in(graph, APPLY, 0)?;
    let constant = fixture.declare(&Refactor::CreateConstant(DataType::Text))?;
    let value = said("Hurt");
    fixture.plan_commit(&Refactor::SetDefault {
        id: constant,
        value,
    })?;
    let get = fixture.place_in(graph, Kind::Get(constant), 200)?;
    fixture.connect_in(graph, (get, Pin::Value), (apply, NAME))?;
    assert!(rename_row(&mut fixture, "Effect", 0, "Damage").is_err());

    // The same name written outside a collapsed graph that uses it inside.
    let mut fixture = Fixture::new()?;
    fixture.declare(&Refactor::CreateRules)?;
    fill(&mut fixture, "Effect", &[("Hurt", &[])])?;
    let graph = ability(&mut fixture)?;
    let apply = fixture.place_in(graph, APPLY, 0)?;
    let literal = fixture.place_in(graph, Kind::Literal(DataType::Text), 200)?;
    written(&mut fixture, graph, literal, "Hurt")?;
    fixture.connect_in(graph, (literal, Pin::Value), (apply, NAME))?;
    fixture.plan_commit(&Refactor::Extract {
        graph,
        nodes: vec![apply],
        into: Extraction::Collapse,
    })?;
    assert!(rename_row(&mut fixture, "Effect", 0, "Damage").is_err());
    Ok(())
}

#[test]
fn a_class_and_a_function_of_another_document_are_followed_by_the_cells() -> Outcome {
    let mut fixture = Fixture::new()?;
    fixture.declare(&Refactor::CreateRules)?;
    fixture.declare(&Refactor::CreateHost)?;
    let graph: Cells<'_> = &[("Graph", said("Slash"))];
    fill(&mut fixture, "Ability", &[("strike", graph)])?;
    let blow: Cells<'_> = &[("Calculation", said("blow"))];
    fill(&mut fixture, "Change", &[("a", blow)])?;
    for (subject, old, new) in [
        (Subject::Class, "Slash", "Cleave"),
        (Subject::Function, "blow", "hew"),
    ] {
        let renaming = Renaming {
            subject,
            old,
            new,
            calculations: &Calculations::new(),
        };
        let plan = fixture.authoring.plan_renamed(&renaming);
        fixture.commit(plan.map_err(|error| error.message())?)?;
    }
    assert_eq!(cell(&fixture, "Ability", 0, "Graph")?, "Cleave");
    assert_eq!(cell(&fixture, "Change", 0, "Calculation")?, "hew");
    let named = functions_named(fixture.authoring.symbols());
    let hew = (CalculationRole::Magnitude, Box::from("hew"));
    assert_eq!(named, Calculations::from([hew]));
    Ok(())
}
