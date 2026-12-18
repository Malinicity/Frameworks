//! The samples of the paired harness, read strictly: a file that is cut short,
//! repeats a round or lacks one is no measurement.

use std::collections::BTreeMap;

pub const ROUNDS: usize = 31;

/// A series, the calls one sample makes and the units it is divided by.
pub type Series = (&'static str, u64, u64);

pub const SERIES: [Series; 9] = [
    ("poly", 4_000_000, 4_000_000),
    ("count", 16, 16_000_000),
    ("calls", 4_000_000, 4_000_000),
    ("calls without the contract", 4_000_000, 4_000_000),
    ("fill 1k", 200, 200_000),
    ("fill 10k", 20, 200_000),
    ("fill 10k same error type", 20, 200_000),
    ("fill 1k without the checks", 200, 200_000),
    ("fill 10k without the checks", 20, 200_000),
];

/// One round of one series: the time and allocations of each side.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Row {
    pub round: usize,
    pub nanos: [u64; 2],
    pub allocations: [u64; 2],
}

pub type Samples = BTreeMap<&'static str, Vec<Row>>;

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
        if number(columns.next())? != calls || number(columns.next())? != units {
            return Err("another amount of work");
        }
        let nanos = [number(columns.next())?, number(columns.next())?];
        let allocations = [number(columns.next())?, number(columns.next())?];
        let results = [number(columns.next())?, number(columns.next())?];
        if columns.next().is_some() {
            return Err("a column too many");
        }
        if nanos.contains(&0) {
            return Err("a sample without time");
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

/// The median, the 95th and the 99th percentile of 31 samples.
pub fn distribution(rows: &[f64]) -> Option<[f64; 3]> {
    if rows.len() != ROUNDS || rows.iter().any(|x| !x.is_finite() || *x <= 0.0) {
        return None;
    }
    let mut sorted = rows.to_vec();
    sorted.sort_by(f64::total_cmp);
    Some([*sorted.get(15)?, *sorted.get(29)?, *sorted.get(30)?])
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
            distribution(&each).ok_or("not 31 samples")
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

    const FILL: Series = ("fill 10k", 20, 200_000);
    const POLY: Series = ("poly", 4_000_000, 4_000_000);

    /// 31 rounds of `series`, with `made` allocations in round `at`.
    fn rows(series: Series, at: usize, made: u64) -> String {
        let mut text = String::new();
        for round in 0..31 {
            let held = if round == at { made } else { 0 };
            let time = ((round + 1) * 100).to_string();
            let row = [
                series.0.to_string(),
                round.to_string(),
                series.1.to_string(),
                series.2.to_string(),
                time.clone(),
                time,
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
    fn one_allocation_in_one_round_is_neither_lost_nor_rounded_away()
    -> Result<(), Box<dyn std::error::Error>> {
        let samples = parse(&rows(POLY, 17, 1), &[POLY])?;
        assert!(!allocation_free(&samples));
        assert!(allocation_free(&parse(&rows(POLY, 17, 0), &[POLY])?));

        let samples = parse(&rows(FILL, 3, 200), &[FILL])?;
        let held = allocations(samples.get("fill 10k").ok_or("no rows")?, 0);
        assert_eq!((held.sum, held.least, held.most), (200, 0, 200));
        let text = summary(&samples, &[FILL])?;
        // 200 in one of 31 rounds, over 20 calls and 200 000 elements.
        let per_call = 200.0 / 31.0 / 20.0;
        let per_unit = 200.0 / 31.0 / 200_000.0;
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
    fn the_percentiles_are_those_of_the_31_samples() {
        let held: Vec<f64> = (1..=31).rev().map(f64::from).collect();
        assert_eq!(distribution(&held), Some([16.0, 30.0, 31.0]));
        assert_eq!(distribution(held.get(1..).map_or(&[], |rows| rows)), None);
        let mut none = held.clone();
        none.truncate(30);
        none.push(f64::NAN);
        assert_eq!(distribution(&none), None);
    }
}
