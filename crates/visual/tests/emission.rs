use visual::{IntegerLiteral, emit_integer};

#[test]
fn integer_source_is_typed_and_mapped() {
    let script = emit_integer(IntegerLiteral::new(42));
    assert_eq!(
        script.source(),
        "extends RefCounted\n\nfunc value() -> int:\n\treturn 42\n"
    );
    assert_eq!(script.expression_line(), 4);
}

#[test]
fn minimum_integer_is_a_valid_signed_expression() {
    let script = emit_integer(IntegerLiteral::new(i64::MIN));
    assert!(
        script
            .source()
            .contains("return (-9223372036854775807 - 1)")
    );
}
