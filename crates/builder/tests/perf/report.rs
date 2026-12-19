//! The samples of the paired harness, read strictly: a file that is cut short,
//! repeats a round or lacks one is no measurement.

use std::collections::BTreeMap;

pub const ROUNDS: usize = 100;
/// A shorter sample is too close to the resolution of the clock to compare.
const SHORTEST: u64 = 1_000_000;
/// The ratios of generated to handwritten a series may reach.
const LIMITS: [(&str, f64, &str); 2] = [("p50", 1.05, "1.05"), ("p95", 1.10, "1.10")];

/// A series, the calls one sample makes and the units it is divided by.
pub type Series = (&'static str, u64, u64);

pub const SERIES: [Series; 9] = [
    ("poly", 4_000_000, 4_000_000),
    ("count", 16, 16_000_000),
    ("calls", 4_000_000, 4_000_000),
    ("calls without the contract", 4_000_000, 4_000_000),
    ("fill 1k", 2_000, 2_000_000),
    ("fill 10k", 200, 2_000_000),
    ("fill 10k same error type", 200, 2_000_000),
    ("fill 1k without the checks", 2_000, 2_000_000),
    ("fill 10k without the checks", 200, 2_000_000),
];

/// One round of one series: the time and allocations of each side.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Row {
    pub round: usize,
    pub nanos: [u64; 2],
    pub allocations: [u64; 2],
}

pub type Samples = BTreeMap<&'static str, Vec<Row>>;

/// Which side runs first in a round: blocks of two rounds, ABBA then BAAB.
fn order(round: usize) -> &'static str {
    if (round / 2 + round % 2).is_multiple_of(2) {
        "GH"
    } else {
        "HG"
    }
}

fn number(column: Option<&str>) -> Result<u64, &'static str> {
    let text = column.ok_or("a column is missing")?;
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err("a column is not a number");
    }
    text.parse().map_err(|_| "a number is out of range")
}

/// The rows of exactly the series of `expected`, in the order they were taken.
pub fn parse(text: &str, expected: &[Series]) -> Result<Samples, &'static str> {
    if !text.ends_with('\n') {
        return Err("the samples are cut short");
    }
    let mut samples = Samples::new();
    for line in text.lines() {
        let mut columns = line.split('\t');
        let name = columns.next().ok_or("an empty row")?;
        let series = expected.iter().find(|held| held.0 == name);
        let &(name, calls, units) = series.ok_or("an unknown series")?;
        let round = number(columns.next())?;
        let round = usize::try_from(round).map_err(|_| "a round out of range")?;
        if columns.next().ok_or("a column is missing")? != order(round) {
            return Err("a round out of order");
        }
        if number(columns.next())? != calls || number(columns.next())? != units {
            return Err("another amount of work");
        }
        let nanos = [number(columns.next())?, number(columns.next())?];
        let allocations = [number(columns.next())?, number(columns.next())?];
        let results = [number(columns.next())?, number(columns.next())?];
        if columns.next().is_some() {
            return Err("a column too many");
        }
        if nanos.iter().any(|held| *held < SHORTEST) {
            return Err("a sample shorter than a millisecond");
        }
        if results[0] != results[1] {
            return Err("the two sides answered differently");
        }
        let rows = samples.entry(name).or_default();
        if round >= ROUNDS || rows.iter().any(|held: &Row| held.round == round) {
            return Err("a round that is repeated or beyond the last");
        }
        rows.push(Row {
            round,
            nanos,
            allocations,
        });
    }
    if expected
        .iter()
        .any(|held| samples.get(held.0).map(Vec::len) != Some(ROUNDS))
    {
        return Err("a series is incomplete");
    }
    Ok(samples)
}

/// The median, the 95th and the 99th percentile of 100 samples, by nearest rank.
pub fn distribution(rows: &[f64]) -> Option<[f64; 3]> {
    if rows.len() != ROUNDS || rows.iter().any(|x| !x.is_finite() || *x <= 0.0) {
        return None;
    }
    let mut sorted = rows.to_vec();
    sorted.sort_by(f64::total_cmp);
    Some([*sorted.get(49)?, *sorted.get(94)?, *sorted.get(98)?])
}

/// The allocations of one side over every round.
pub struct Allocations {
    pub raw: Vec<u64>,
    pub sum: u64,
    pub least: u64,
    pub most: u64,
}

pub fn allocations(rows: &[Row], side: usize) -> Allocations {
    let raw: Vec<u64> = rows
        .iter()
        .filter_map(|row| row.allocations.get(side).copied())
        .collect();
    let sum = raw.iter().sum();
    let least = raw.iter().copied().min().into_iter().sum();
    let most = raw.iter().copied().max().into_iter().sum();
    Allocations {
        raw,
        sum,
        least,
        most,
    }
}

/// The series whose arithmetic must not allocate in any round, on either side.
pub fn allocation_free(samples: &Samples) -> bool {
    ["poly", "count"]
        .iter()
        .filter_map(|name| samples.get(name))
        .all(|rows| rows.iter().all(|row| row.allocations == [0, 0]))
}

/// Three decimals of a positive number.
fn thousandths(value: f64) -> String {
    let scaled = (value * 1000.0).round() as u64;
    let decimals = (1000 + scaled % 1000).to_string();
    let decimals = decimals.get(1..).map_or("", |held| held);
    [&(scaled / 1000).to_string(), ".", decimals].concat()
}

/// Percentiles, ratios and allocations of every series of `expected`.
pub fn summary(samples: &Samples, expected: &[Series]) -> Result<String, &'static str> {
    let mut out = String::new();
    for &(name, calls, units) in expected {
        let rows = samples.get(name).ok_or("a series is missing")?;
        let per_unit = |side: usize| {
            let each: Vec<f64> = rows
                .iter()
                .filter_map(|row| row.nanos.get(side))
                .map(|nanos| *nanos as f64 / units as f64)
                .collect();
            distribution(&each).ok_or("not 100 samples")
        };
        let (generated, hand) = (per_unit(0)?, per_unit(1)?);
        out.extend([name, "\n"]);
        for (label, (g, h)) in ["p50", "p95", "p99"].iter().zip(generated.iter().zip(hand)) {
            out.extend([
                "  ",
                label,
                ": generated ",
                &thousandths(*g),
                " ns, handwritten ",
                &thousandths(h),
                " ns, ratio ",
                &thousandths(g / h),
                "\n",
            ]);
        }
        let verdicts: Vec<String> = LIMITS
            .iter()
            .zip(generated.iter().zip(hand))
            .map(|(&(label, limit, told), (g, h))| {
                let side = if g / h <= limit { "within" } else { "over" };
                [label, " ", side, " ", told].concat()
            })
            .collect();
        out.extend(["  ", &verdicts.join(", "), "\n"]);

        for (side, label) in ["generated", "handwritten"].iter().enumerate() {
            let held = allocations(rows, side);
            let per_round = held.sum as f64 / ROUNDS as f64;
            let raw: Vec<String> = held.raw.iter().map(u64::to_string).collect();
            out.extend([
                "  allocations ",
                label,
                ": sum ",
                &held.sum.to_string(),
                " min ",
                &held.least.to_string(),
                " max ",
                &held.most.to_string(),
                " per call ",
                &(per_round / calls as f64).to_string(),
                " per unit ",
                &(per_round / units as f64).to_string(),
                " raw ",
                &raw.join(" "),
                "\n",
            ]);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::{Series, allocation_free, allocations, distribution, parse, summary};

    const FILL: Series = ("fill 10k", 200, 2_000_000);
    const POLY: Series = ("poly", 4_000_000, 4_000_000);

    /// Which side runs first in a round: blocks of two rounds, ABBA then BAAB.
    fn order(round: usize) -> &'static str {
        if (round / 2 + round % 2).is_multiple_of(2) {
            "GH"
        } else {
            "HG"
        }
    }

    /// 100 rounds of `series`, with `made` allocations in round `at`. The
    /// generated side takes `generated` per cent of the handwritten one.
    fn timed(series: Series, at: usize, made: u64, generated: u64) -> String {
        let mut text = String::new();
        for round in 0..100 {
            let held = if round == at { made } else { 0 };
            let hand = (round as u64 + 1) * 1_000_000;
            let row = [
                series.0.to_string(),
                round.to_string(),
                order(round).to_string(),
                series.1.to_string(),
                series.2.to_string(),
                (hand / 100 * generated).to_string(),
                hand.to_string(),
                held.to_string(),
                "0".to_string(),
                "7".to_string(),
                "7".to_string(),
            ];
            text.push_str(&row.join("\t"));
            text.push('\n');
        }
        text
    }

    fn rows(series: Series, at: usize, made: u64) -> String {
        timed(series, at, made, 100)
    }

    #[test]
    fn a_file_with_a_round_repeated_missing_or_cut_is_refused()
    -> Result<(), Box<dyn std::error::Error>> {
        let whole = rows(FILL, 0, 0);
        parse(&whole, &[FILL])?;
        let first = whole.lines().next().ok_or("no row")?;
        let repeated = [whole.as_str(), first, "\n"].concat();
        assert!(parse(&repeated, &[FILL]).is_err());
        let last = whole.trim_end().rfind('\n').ok_or("one row")?;
        let missing = whole.get(..=last).ok_or("cut")?;
        assert_eq!(parse(missing, &[FILL]), Err("a series is incomplete"));
        let cut = whole.get(..whole.len() - 3).ok_or("cut")?;
        assert_eq!(parse(cut, &[FILL]), Err("the samples are cut short"));
        assert!(parse(&whole, &[FILL, POLY]).is_err());
        assert!(parse(&whole, &[POLY]).is_err());
        let differs = whole.replacen("\t7\t7\n", "\t7\t8\n", 1);
        assert_eq!(
            parse(&differs, &[FILL]),
            Err("the two sides answered differently")
        );
        Ok(())
    }

    #[test]
    fn rounds_run_in_blocks_of_abba_and_baab_and_no_sample_is_too_short() {
        let whole = rows(FILL, 0, 0);
        let swapped = whole.replacen("\t1\tHG\t", "\t1\tGH\t", 1);
        assert_eq!(parse(&swapped, &[FILL]), Err("a round out of order"));
        let short = whole.replacen("\t1000000\t1000000\t", "\t999999\t1000000\t", 1);
        assert_eq!(
            parse(&short, &[FILL]),
            Err("a sample shorter than a millisecond")
        );
    }

    #[test]
    fn one_allocation_in_one_round_is_neither_lost_nor_rounded_away()
    -> Result<(), Box<dyn std::error::Error>> {
        let samples = parse(&rows(POLY, 17, 1), &[POLY])?;
        assert!(!allocation_free(&samples));
        assert!(allocation_free(&parse(&rows(POLY, 17, 0), &[POLY])?));

        let samples = parse(&rows(FILL, 3, 200), &[FILL])?;
        let held = allocations(samples.get("fill 10k").ok_or("no rows")?, 0);
        assert_eq!((held.sum, held.least, held.most), (200, 0, 200));
        let text = summary(&samples, &[FILL])?;
        // 200 in one of 100 rounds, over 200 calls and 2 000 000 elements.
        let per_call = 200.0 / 100.0 / 200.0;
        let per_unit = 200.0 / 100.0 / 2_000_000.0;
        let expected = [
            "per call ",
            &per_call.to_string(),
            " per unit ",
            &per_unit.to_string(),
        ]
        .concat();
        assert!(text.contains(&expected), "{text}");
        Ok(())
    }

    #[test]
    fn the_percentiles_are_those_of_the_100_samples() {
        let held: Vec<f64> = (1..=100).rev().map(f64::from).collect();
        assert_eq!(distribution(&held), Some([50.0, 95.0, 99.0]));
        assert_eq!(distribution(held.get(1..).map_or(&[], |rows| rows)), None);
        let mut none = held.clone();
        none.truncate(99);
        none.push(f64::NAN);
        assert_eq!(distribution(&none), None);
    }

    #[test]
    fn each_series_is_told_against_its_two_limits() -> Result<(), Box<dyn std::error::Error>> {
        for (generated, verdict) in [
            (100, "p50 within 1.05, p95 within 1.10"),
            (106, "p50 over 1.05, p95 within 1.10"),
            (111, "p50 over 1.05, p95 over 1.10"),
        ] {
            let samples = parse(&timed(FILL, 0, 0, generated), &[FILL])?;
            let text = summary(&samples, &[FILL])?;
            assert!(text.contains(verdict), "{text}");
        }
        Ok(())
    }
}
