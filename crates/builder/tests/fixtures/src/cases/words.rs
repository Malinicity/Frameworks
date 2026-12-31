//! Cases of the texts, lists and functions the generated classes give to the engine, and of
//! documents that serve each other.

use crate::ops::{
    ask, differs, equals, get, int, ints, new_node, new_object, real, text, v2, words,
};
use crate::{Done, Scenario, call, say};
use godot::prelude::*;

pub(super) fn project() -> Box<dyn Scenario> {
    let (Some(alpha), Some(beta), Some(gamma)) =
        (new_object("Alpha"), new_object("Beta"), new_object("Gamma"))
    else {
        say(&[text("MISSING Alpha, Beta or Gamma")]);
        return Box::new(Done);
    };
    say(&[
        text("ASKED "),
        ask(&alpha, "ask", &[beta.to_variant()]),
        text(" "),
        ask(&beta, "ask", &[gamma.to_variant()]),
        text(" "),
        ask(&gamma, "ask", &[alpha.to_variant()]),
    ]);
    say(&[
        text("FREE "),
        call("First", "number", &[]),
        text(" "),
        call("Second", "number", &[]),
        text(" "),
        call("Third", "number", &[]),
    ]);
    Box::new(Done)
}

pub(super) fn total() -> Box<dyn Scenario> {
    say(&[text("TOTAL "), call("Totals", "total", &[])]);
    Box::new(Done)
}

pub(super) fn words_case() -> Box<dyn Scenario> {
    let Some(w) = new_object("Words") else {
        say(&[text("MISSING Words")]);
        return Box::new(Done);
    };
    let c = |name: &str, arguments: &[Variant]| ask(&w, name, arguments);
    let t = text;
    say(&[
        t("SIZE "),
        c("length_text", &[t("añ☃")]),
        t(" "),
        c("find_text", &[t("añ☃ñ"), t("☃")]),
        c("find_text_1", &[t("añ"), t("z")]),
    ]);
    say(&[
        t("CASE "),
        c("upper_text", &[t("añ")]),
        c("lower_text", &[t("ÑB")]),
        t("["),
        c("trim_text", &[t(" a b ")]),
        t("]"),
    ]);
    say(&[
        t("PART "),
        c("slice_text", &[t("añ☃b"), int(1), int(3)]),
        t("|"),
        c("slice_text", &[t("abc"), int(-4), int(99)]),
        t("|"),
        c("slice_text", &[t("abc"), int(2), int(1)]),
        t("|"),
    ]);
    say(&[
        t("SPLIT "),
        c("split_text", &[t("a,b,,c"), t(",")]),
        c("split_text", &[t("añ"), t("")]),
        c("join_texts", &[words(&["a", "b"]), t("-")]),
    ]);
    say(&[
        t("SWAP "),
        c("substitute_text", &[t("a-b-a"), t("a"), t("xa")]),
        t(" "),
        c("substitute_text", &[t("ab"), t(""), t("z")]),
    ]);
    say(&[
        t("PAD "),
        c("pad_start_text", &[t("7"), int(3), t("0")]),
        c("pad_end_text", &[t("ñ"), int(4), t(".-")]),
        c("pad_start_text", &[t("long"), int(2), t("0")]),
    ]);
    say(&[
        t("ENDS "),
        c("starts_with_text", &[t("abc"), t("ab")]),
        c("ends_with_text", &[t("abc"), t("ab")]),
        c("contains_text", &[t("abc"), t("bc")]),
    ]);
    say(&[
        t("FILL "),
        c(
            "fill_text",
            &[t("{0} of {1} {2} {x} {"), words(&["{1}", "b"])],
        ),
        t("|"),
        c("format_two", &[t("{1}{0}"), t("a"), t("b")]),
    ]);
    say(&[
        t("WHOLE "),
        c("to_integer_text", &[t(" -12 ")]),
        c("to_integer_text_1", &[t("12a")]),
        c("to_integer_text_1", &[t("99999999999999999999")]),
    ]);
    say(&[
        t("REAL "),
        c("to_float_text", &[t("1e3")]),
        c("to_float_text_1", &[t("inf")]),
        c("to_float_text_1", &[t("NaN")]),
    ]);
    let shown = |held: Variant| t(&held.stringify().to_string());
    say(&[
        t("SHOW "),
        equals(&c("show_float", &[real(1.0)]), &shown(real(1.0))),
        c("show_bool", &[true.to_variant()]),
        equals(
            &c("show_vector", &[v2(1.0, 2.0).to_variant()]),
            &shown(v2(1.0, 2.0).to_variant()),
        ),
        c("show_whole", &[int(-3)]),
    ]);
    say(&[
        t("NAME "),
        equals(
            &c("to_name_text", &[t("jump")]),
            &StringName::from("jump").to_variant(),
        ),
        t(" "),
        equals(
            &c("to_path_text", &[t("../A")]),
            &NodePath::from("../A").to_variant(),
        ),
    ]);
    let list = ints(&[3, 1, 2, 1]);
    say(&[
        t("LIST "),
        c("sort_list", std::slice::from_ref(&list)),
        c("reverse_list", std::slice::from_ref(&list)),
        c("slice_list", &[list.clone(), int(1), int(3)]),
        c("find_list", &[list.clone(), int(2)]),
        c("find_list_1", &[list.clone(), int(9)]),
    ]);
    say(&[
        t("ENDS "),
        c("first_list", std::slice::from_ref(&list)),
        c("last_list", std::slice::from_ref(&list)),
        c("first_list_1", &[ints(&[])]),
        c("first_list", &[ints(&[])]),
    ]);
    say(&[
        t("BOTH "),
        c("concatenate_list", &[list.clone(), ints(&[9])]),
        t(" "),
        list.clone(),
    ]);
    let twenty: Vec<i64> = (0..20).collect();
    let mixed = c("shuffle_list", &[ints(&twenty), int(7)]);
    say(&[
        t("MIXED "),
        equals(&mixed, &c("shuffle_list", &[ints(&twenty), int(7)])),
        differs(&mixed, &ints(&twenty)),
        equals(
            &c("sort_list", std::slice::from_ref(&mixed)),
            &ints(&twenty),
        ),
        // The order seed 7 has always given: a saved seed gives it again.
        equals(
            &mixed,
            &ints(&[
                10, 17, 18, 14, 2, 5, 13, 15, 8, 11, 12, 1, 4, 6, 3, 19, 9, 16, 0, 7,
            ]),
        ),
    ]);
    say(&[t("MAKE "), c("make_three", &[int(4), int(5), int(6)])]);
    say(&[
        t("MAP "),
        c("map", &[list.clone(), int(10)]),
        c("map", &[ints(&[]), int(10)]),
    ]);
    say(&[
        t("FILTER "),
        c("filter", &[list.clone(), int(1)]),
        t(" "),
        c("any", &[list.clone(), int(2)]),
        c("any", &[list.clone(), int(3)]),
        c("all", &[list.clone(), int(0)]),
        c("all", &[list.clone(), int(1)]),
        c("all", &[ints(&[]), int(1)]),
    ]);
    say(&[t("REDUCE "), c("reduce", &[list.clone(), int(100)])]);
    say(&[
        t("SORT "),
        c("sort", &[words(&["ccc", "a", "bb", "b", "dd"])]),
    ]);
    say(&[t("BROKEN "), c("broken", &[ints(&[1, 0, 2])])]);
    let held = c("bound", &[]);
    let Ok(callable) = held.try_to::<Callable>() else {
        say(&[t("NOT A CALLABLE")]);
        return Box::new(Done);
    };
    say(&[
        t("CALL "),
        callable.is_valid().to_variant(),
        callable
            .method_name()
            .map_or_else(Variant::nil, |name| name.to_variant()),
        callable.callv(&VarArray::from(&[int(20)])),
    ]);
    w.free();
    say(&[t("GONE "), callable.is_valid().to_variant()]);
    Box::new(Done)
}

pub(super) fn labels() -> Box<dyn Scenario> {
    let Some(l) = new_node("Labels") else {
        say(&[text("MISSING Labels")]);
        return Box::new(Done);
    };
    ask(&l, "say_fixed", &[]);
    let long = text("a \"quoted\" \\ line\nnext");
    say(&[
        text("FIXED "),
        equals(&get(&l, "editor_description"), &long),
        text(" "),
        ask(&l, "get_meta", &[text("held")]),
    ]);
    ask(&l, "say_given", &[text("from outside")]);
    say(&[text("GIVEN "), get(&l, "editor_description")]);
    let both = ask(&l, "say_both", &[]);
    say(&[
        text("BOTH "),
        both,
        text(" "),
        get(&l, "editor_description"),
    ]);
    let kept = ask(&l, "say_kept", &[]);
    say(&[
        text("KEPT "),
        kept,
        text(" "),
        get(&l, "editor_description"),
    ]);
    ask(&l, "say_fixed", &[]);
    ask(&l, "say_fixed", &[]);
    let ends = get(&l, "editor_description")
        .stringify()
        .to_string()
        .ends_with("next");
    say(&[
        text("AGAIN "),
        ends.to_variant(),
        text(" "),
        ask(&l, "say_there", &[]),
    ]);
    l.free();
    Box::new(Done)
}
