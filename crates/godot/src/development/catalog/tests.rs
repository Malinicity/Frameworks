use super::lineage;
use std::collections::HashSet;

/// A library that registers a class over another of its own: the project knows
/// neither, so what a document extends or calls is of the engine class below.
#[test]
fn a_class_over_another_of_its_library_is_read_over_the_engine_class() {
    let known: HashSet<String> = [String::from("Node2D")].into_iter().collect();
    let parent = |of: &str| {
        String::from(match of {
            "Boss" => "Enemy",
            "Enemy" => "Node2D",
            _ => "",
        })
    };
    let (above, base) = lineage("Boss", &known, parent);
    assert_eq!(base, "Node2D");
    assert_eq!(above, [String::from("Enemy")]);
    let (above, base) = lineage("Enemy", &known, parent);
    assert_eq!(base, "Node2D");
    assert!(above.is_empty());
}
