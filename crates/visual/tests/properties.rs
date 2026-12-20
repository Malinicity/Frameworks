use visual::graph::{Edit, GraphError, Kind, Position, Properties, Session, Target};

#[test]
fn properties_are_reversible_and_allocation_free() -> Result<(), GraphError> {
    let mut session = Session::new(4, 16)?;
    let id = session
        .apply(
            session.revision(),
            Edit::Add(Kind::SetHealth, Position::new(0, 0)),
        )?
        .ok_or(GraphError::MissingNode)?;
    let original = Properties::default();
    let changed = Properties {
        target: Target::Global,
        enabled: false,
        breakpoint: true,
        development: false,
    };
    let mut result = Ok(());
    let measured = allocation_counter::measure(|| {
        result = (|| -> Result<(), GraphError> {
            session.apply(session.revision(), Edit::Properties(id, changed))?;
            assert_eq!(
                session
                    .graph()
                    .node(id)
                    .ok_or(GraphError::MissingNode)?
                    .properties(),
                changed
            );
            session.undo(session.revision())?;
            assert_eq!(
                session
                    .graph()
                    .node(id)
                    .ok_or(GraphError::MissingNode)?
                    .properties(),
                original
            );
            session.redo(session.revision())?;
            assert_eq!(
                session
                    .graph()
                    .node(id)
                    .ok_or(GraphError::MissingNode)?
                    .properties(),
                changed
            );
            Ok(())
        })();
    });
    result?;
    assert_eq!(measured.count_total, 0);
    assert_eq!(measured.bytes_total, 0);
    Ok(())
}

#[test]
fn catalog_contracts_fit_admitted_storage() {
    for kind in Kind::ALL {
        assert!(kind.inputs().len() <= 2);
        assert!(kind.outputs().len() <= 2);
        for spec in kind.inputs() {
            assert_eq!(kind.input_type(spec.pin), Some(spec.ty));
        }
        for spec in kind.outputs() {
            assert_eq!(kind.output_type(spec.pin), Some(spec.ty));
        }
    }
}
