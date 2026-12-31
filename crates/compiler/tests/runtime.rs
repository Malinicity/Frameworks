//! The numbers, collections and texts every game is given, compiled here as
//! they are written into one, so that the gate lints them and their promises
//! are held.

/// What the numbers take from the support of a game, which needs the engine.
mod support {
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub enum FaultKind {
        Overflow,
        NotFinite,
        DivideByZero,
        OutOfRange,
    }

    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub struct Fault {
        pub site: u32,
        pub kind: FaultKind,
    }

    pub type Outcome<T> = Result<T, Fault>;
}

#[path = "../src/emit/templates/collections.rs.tmpl"]
mod collections;
#[path = "../src/emit/templates/numbers.rs.tmpl"]
mod numbers;
#[path = "../../snapshot/src/splitmix.rs"]
mod splitmix;
#[path = "../src/emit/templates/texts.rs.tmpl"]
mod texts;

use collections::{OrderedMap, OrderedSet};
use support::{Fault, FaultKind};
use visual::graph::lacks_text;

fn fault<T>(kind: FaultKind) -> Result<T, Fault> {
    Err(Fault { site: 7, kind })
}

#[test]
fn integers_fault_where_they_have_no_result() {
    use numbers::{add, divide, divide_or, multiply, remainder, subtract};
    assert_eq!(add(2, 3, 7), Ok(5));
    assert_eq!(add(i64::MAX, 1, 7), fault(FaultKind::Overflow));
    assert_eq!(subtract(2, 3, 7), Ok(-1));
    assert_eq!(subtract(i64::MIN, 1, 7), fault(FaultKind::Overflow));
    assert_eq!(multiply(-2, 3, 7), Ok(-6));
    assert_eq!(multiply(i64::MAX, 2, 7), fault(FaultKind::Overflow));
    assert_eq!(divide(-7, 2, 7), Ok(-3));
    assert_eq!(divide(1, 0, 7), fault(FaultKind::DivideByZero));
    assert_eq!(divide(i64::MIN, -1, 7), fault(FaultKind::Overflow));
    assert_eq!(remainder(-7, 2, 7), Ok(-1));
    assert_eq!(remainder(i64::MIN, -1, 7), Ok(0));
    assert_eq!(remainder(1, 0, 7), fault(FaultKind::DivideByZero));
    assert_eq!(divide_or(9, 3, 5, 7), Ok(3));
    assert_eq!(divide_or(9, 0, 5, 7), Ok(5));
}

#[test]
fn floats_and_ranges_stay_inside_what_exists() {
    use numbers::{divide_float, divide_or_float, finite, remainder_float, to_int, turns};
    assert_eq!(divide_float(1.0, 4.0, 7), Ok(0.25));
    assert_eq!(divide_float(1.0, 0.0, 7), fault(FaultKind::DivideByZero));
    assert_eq!(
        divide_float(f64::MAX, f64::MIN_POSITIVE, 7),
        fault(FaultKind::NotFinite)
    );
    assert_eq!(remainder_float(7.5, 2.0, 7), Ok(1.5));
    assert_eq!(remainder_float(1.0, 0.0, 7), fault(FaultKind::DivideByZero));
    assert_eq!(divide_or_float(1.0, 4.0, 2.5, 7), Ok(0.25));
    assert_eq!(divide_or_float(1.0, 0.0, 2.5, 7), Ok(2.5));
    assert_eq!(to_int(-3.0, 7), Ok(-3));
    assert_eq!(to_int(9.3e18, 7), fault(FaultKind::OutOfRange));
    assert_eq!(to_int(f64::NAN, 7), fault(FaultKind::OutOfRange));
    assert_eq!(finite(f64::INFINITY, 7), fault(FaultKind::NotFinite));
    assert_eq!(turns(0, 10, 3, 7), Ok(4));
    assert_eq!(turns(10, 0, -5, 7), Ok(2));
    assert_eq!(turns(10, 0, 5, 7), Ok(0));
    assert_eq!(turns(0, 10, 0, 7), fault(FaultKind::OutOfRange));
    assert_eq!(turns(i64::MIN, i64::MAX, 1, 7), fault(FaultKind::Overflow));
}

/// What a gate of three outputs chooses over `turns` entries.
fn chosen(turns: usize, again: bool, random: bool) -> Vec<i64> {
    let mut state = 0;
    let mut told = Vec::new();
    for _ in 0..turns {
        state = numbers::route(3, state, again, random, 1, 11);
        told.push(numbers::routed(state));
    }
    told
}

#[test]
fn a_gate_uses_each_output_once_before_any_again() {
    assert_eq!(chosen(5, false, false), [1, 2, 0, -1, -1]);
    assert_eq!(chosen(6, true, false), [1, 2, 0, 1, 2, 0]);
    let drawn = chosen(6, true, true);
    let mut rounds = drawn.chunks(3).map(<[i64]>::to_vec);
    assert!(rounds.all(|round| collections::list_sort(round) == [0, 1, 2]));
    assert_eq!(chosen(6, true, true), drawn);
}

#[test]
fn a_list_answers_for_the_places_it_has() {
    use collections::{
        length_i64, list_append, list_arrange, list_at, list_concatenate, list_contains, list_find,
        list_first, list_get, list_last, list_length, list_remove, list_replace, list_reverse,
        list_shuffle, list_slice, list_sort,
    };
    let list = [4, 5, 6];
    assert_eq!(length_i64(usize::MAX), i64::MAX);
    assert_eq!(list_length(&list), 3);
    assert_eq!(list_at(&list, &1), Some(&5));
    assert_eq!(list_at(&list, &-1), None);
    assert_eq!(list_get(&list, &2), Some(6));
    assert_eq!(list_get(&list, &3), None);
    assert!(list_contains(&list, &4) && !list_contains(&list, &7));
    assert_eq!(list_append(vec![1], 2), [1, 2]);
    assert_eq!(list_replace(vec![1, 2], 1, 9), (vec![1, 9], true));
    assert_eq!(list_replace(vec![1, 2], 2, 9), (vec![1, 2], false));
    assert_eq!(list_remove(vec![1, 2], 0), (vec![2], true));
    assert_eq!(list_remove(vec![1, 2], -1), (vec![1, 2], false));
    assert_eq!(list_find(&list, &6), (2, true));
    assert_eq!(list_find(&list, &7), (0, false));
    assert_eq!(list_first(&list), Some(4));
    assert_eq!(list_last(&list), Some(6));
    assert_eq!(list_reverse(vec![1, 2]), [2, 1]);
    assert_eq!(list_slice(&list, 1, 3), [5, 6]);
    assert_eq!(list_slice(&list, -5, 99), list);
    assert!(list_slice(&list, 3, 1).is_empty());
    assert_eq!(list_concatenate(vec![1], vec![2]), [1, 2]);
    assert_eq!(list_sort(vec![3.0, 1.0, 2.0]), [1.0, 2.0, 3.0]);
    assert_eq!(
        list_arrange(vec!['a', 'b', 'c'], vec![3, 1, 2]),
        ['b', 'c', 'a']
    );
    let many: Vec<i64> = (0..10).collect();
    let shuffled = list_shuffle(many.clone(), 5);
    assert_eq!(list_shuffle(many.clone(), 5), shuffled);
    assert_ne!(shuffled, many);
    assert_eq!(list_sort(shuffled), many);
}

#[test]
fn a_set_keeps_the_order_its_items_arrived_in() {
    use collections::{
        set_contains, set_difference, set_insert, set_intersection, set_items, set_length,
        set_remove, set_union,
    };
    let set = OrderedSet::from_items(vec![2, 1, 2, 3]);
    assert_eq!(set.items(), [2, 1, 3]);
    assert_eq!(set_length(&set), 3);
    assert!(set_contains(&set, &1) && !set_contains(&set, &4));
    let other = OrderedSet::from_items(vec![3, 4]);
    assert_eq!(set_items(set_insert(set.clone(), 4)), [2, 1, 3, 4]);
    let (less, found) = set_remove(set.clone(), 2);
    assert!(found);
    assert_eq!(less.items(), [1, 3]);
    let (same, found) = set_remove(less, 2);
    assert!(!found);
    assert_eq!(same, OrderedSet::from_items(vec![3, 1]));
    assert_eq!(
        set_items(set_union(set.clone(), other.clone())),
        [2, 1, 3, 4]
    );
    assert_eq!(set_items(set_intersection(set.clone(), other.clone())), [3]);
    assert_eq!(set_items(set_difference(set, other)), [2, 1]);
    assert_eq!(set_length(&OrderedSet::<i64>::default()), 0);
}

#[test]
fn a_map_keeps_the_order_its_keys_arrived_in() {
    use collections::{
        map_at, map_contains, map_get, map_insert, map_keys, map_length, map_remove, map_values,
    };
    let map = OrderedMap::from_entries(vec![("a", 1), ("b", 2), ("c", 3)]);
    assert_eq!(map_length(&map), 3);
    assert!(map_contains(&map, &"a") && !map_contains(&map, &"d"));
    assert_eq!(map_at(&map, &"b"), Some(&2));
    assert_eq!(map_get(&map, &"d"), None);
    let map = map_insert(map_insert(map, "a", 9), "d", 4);
    let held: Vec<_> = map.entries().collect();
    assert_eq!(held, [(&"a", &9), (&"b", &2), (&"c", &3), (&"d", &4)]);
    let (less, found) = map_remove(map.clone(), "b");
    assert!(found);
    assert_eq!(map_get(&less, &"d"), Some(4));
    let (less, found) = map_remove(less, "b");
    assert!(!found);
    let turned = OrderedMap::from_entries(vec![("d", 4), ("c", 3), ("a", 9)]);
    assert!(less == turned && map != turned);
    assert_eq!(map_keys(less.clone()), ["a", "c", "d"]);
    assert_eq!(map_values(less), [9, 3, 4]);
    let empty = OrderedMap::<i64, i64>::default();
    assert_eq!(map_length(&empty), 0);
}

#[test]
fn a_place_in_a_text_is_a_character() {
    use texts::{
        between, concatenate, contains, ends_with, find, join, length, lower, pad_end, pad_start,
        reverse, slice, split, starts_with, substitute, to_float, to_integer, trim, upper,
    };
    assert_eq!(between(-1, 99, 4), 0..4);
    assert_eq!(between(3, 1, 4), 3..3);
    assert_eq!(length("añb"), 3);
    assert!(contains("abc", "b") && starts_with("abc", "a") && ends_with("abc", "c"));
    assert_eq!(find("añbñ", "b"), (2, true));
    assert_eq!(find("ab", "c"), (0, false));
    assert_eq!(reverse("abñ"), "ñba");
    assert_eq!(slice("añbc", 1, 3), "ñb");
    assert_eq!(concatenate(String::from("a"), "b"), "ab");
    assert_eq!(split("a,b", ","), ["a", "b"]);
    assert_eq!(split("añ", ""), ["a", "ñ"]);
    assert_eq!(join(&split("a,b", ","), "+"), "a+b");
    assert_eq!(substitute("aaa", "a", "b"), "bbb");
    assert_eq!(substitute("aaa", "", "b"), "aaa");
    assert_eq!(upper("añ"), "AÑ");
    assert_eq!(lower("AÑ"), "añ");
    assert_eq!(trim("  a "), "a");
    assert_eq!(pad_start("7", 3, "0"), "007");
    assert_eq!(pad_start("abcd", 2, "0"), "abcd");
    assert_eq!(pad_start("7", -1, "0"), "7");
    assert_eq!(pad_end("7", 3, "ab"), "7ab");
    assert_eq!(pad_end("abcd", 2, "0"), "abcd");
    assert_eq!(to_integer(" 42 "), (42, true));
    assert_eq!(to_integer("4.5"), (0, false));
    assert_eq!(to_float(" 2.5 "), (2.5, true));
    assert_eq!(to_float("inf"), (0.0, false));
}

#[test]
fn a_template_is_filled_by_place_and_read_once() {
    let parts = ["Ana".to_owned(), "{1}".to_owned(), "gold".to_owned()];
    let [name, amount, coin] = &parts;
    let said = texts::fill("{0} has {1} {2}.", &parts);
    assert_eq!(said, [name, " has ", amount, " ", coin, "."].concat());
    assert_eq!(texts::fill("{0}{1}{2}", &parts), parts.concat());
    assert_eq!(texts::fill("{2}: {0}", &parts), [coin, ": ", name].concat());
    assert_eq!(texts::fill("{{0}} {{{0}}} }}{{", &parts), "{0} {Ana} }{");
    assert_eq!(texts::fill("{3} {x} { } {", &parts), "{3} {x} { } {");
}

#[test]
fn the_checker_reads_braces_as_the_game_does() {
    let three = ["a".to_owned(), "b".to_owned(), "c".to_owned()];
    let two = three.get(..2).map_or(&[][..], |held| held);
    let templates = [
        "", "{0}{1}", "{2}", "{{2}}", "{{{2}}}", "}}{2}", "{x}{2}", "{ {2}", "{2", "a}b{1}",
    ];
    for template in templates {
        // A third text changes the result exactly when the template names it.
        let named = texts::fill(template, two) != texts::fill(template, &three);
        assert_eq!(lacks_text(template, 2), named, "{template}");
    }
}
