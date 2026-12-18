use super::{Decision, decide};

#[test]
fn an_answer_is_judged_by_whose_it_is_before_anything_it_says() {
    let cases = [
        ((None, 1, false, true, true), Decision::Ignore),
        ((Some(2), 1, true, false, false), Decision::Ignore),
        ((Some(1), 1, true, false, false), Decision::Canceled),
        ((Some(1), 1, false, false, false), Decision::Superseded),
        ((Some(1), 1, false, false, true), Decision::Superseded),
        ((Some(1), 1, false, true, false), Decision::Failed),
        ((Some(1), 1, false, true, true), Decision::Accept),
    ];
    for ((active, done, canceled, current, success), expected) in cases {
        let decision = decide(active, done, canceled, current, success);
        assert_eq!(decision, expected, "{active:?} {done}");
    }
}
