use super::builds;

#[test]
fn a_default_that_would_make_an_object_is_told_from_text_that_says_one() {
    for made in [
        "Object(Node)",
        "[1, Object(Node)]",
        "Resource(\"res://a.tres\")",
        "ExtResource(\"1\")",
    ] {
        assert!(builds(made), "{made}");
    }
    for data in [
        "null",
        "\"new Object()\"",
        "[\"Resource(\", \"a \\\" Object(\"]",
        "Array[Node]([])",
    ] {
        assert!(!builds(data), "{data}");
    }
}
