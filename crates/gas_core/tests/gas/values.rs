use gas_core::values::{is_equal_approx, is_zero_approx, string_hash};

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
