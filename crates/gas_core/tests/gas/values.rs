use gas_core::values::{RandomStream, is_equal_approx, is_zero_approx, string_hash};

/// A game keeps streams of its own, one for its map and another for its rewards, and
/// draws whole numbers from them.
#[test]
fn a_whole_number_is_drawn_within_both_ends_and_repeats() {
    let mut stream = RandomStream::new(7);
    let draws: Vec<i64> = (0..600).map(|_| stream.randi_range(1, 6)).collect();
    assert!(draws.iter().all(|drawn| (1..=6).contains(drawn)));
    assert!((1..=6).all(|face| draws.contains(&face)));
    let mut again = RandomStream::new(7);
    assert!(draws.iter().all(|drawn| again.randi_range(1, 6) == *drawn));
    assert_eq!(stream.randi_range(3, 3), 3);
    // The ends in either order, as the engine's `randi_range` takes them.
    assert!((2..=5).contains(&stream.randi_range(5, 2)));
    let held = stream.state();
    let whole = stream.randi_range(i64::MIN, i64::MAX);
    stream.set_state(held);
    assert_eq!(stream.randi_range(i64::MIN, i64::MAX), whole);
}

#[test]
fn approx_comparisons_match_engine_table() {
    let zero = [
        (0.0, true),
        (-0.0, true),
        (0.000_009, true),
        (0.000_01, false),
        (-0.000_01, false),
        (f64::NAN, false),
        (f64::INFINITY, false),
    ];
    for (value, expected) in zero {
        assert_eq!(is_zero_approx(value), expected, "zero: {value}");
    }
    let equal = [
        (1.0, 1.0, true),
        (f64::INFINITY, f64::INFINITY, true),
        (f64::INFINITY, f64::NEG_INFINITY, false),
        (f64::NAN, f64::NAN, false),
        (0.0, 0.000_009, true),
        (0.0, 0.000_01, false),
        // The tolerance grows with the left value.
        (1_000_000.0, 1_000_009.0, true),
        (1_000_000.0, 1_000_011.0, false),
    ];
    for (left, right, expected) in equal {
        assert_eq!(is_equal_approx(left, right), expected, "{left} ~ {right}");
    }
}

#[test]
fn string_hash_matches_engine_table() {
    let table = [
        ("", 5381),
        ("a", 177_670),
        ("ab", 5_863_208),
        ("é", 177_806),
        // Long enough to wrap around 32 bits.
        ("res://abilities/fireball.tres", 2_394_842_201),
    ];
    for (text, expected) in table {
        assert_eq!(string_hash(text), expected, "{text}");
    }
}
