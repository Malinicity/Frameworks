//! The page that teaches an agent the interface has a row for every verb.

use super::super::verb::Verb;

const PAGE: &str = include_str!("../../../../../docs/SKILL.md");

#[test]
fn the_skill_page_lists_every_verb() {
    let missing: Vec<&str> = Verb::ALL
        .into_iter()
        .map(Verb::name)
        .filter(|name| !PAGE.contains(&["| `", name, "` |"].concat()))
        .collect();
    assert_eq!(missing, Vec::<&str>::new());
}
