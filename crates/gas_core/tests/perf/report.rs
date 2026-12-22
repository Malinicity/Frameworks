//! Percentiles of timed observations, what is said of them and what is kept of them.

use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub const ROUNDS: usize = 60;

// Thresholds, written before the first run: the median cost of one operation
// in nanoseconds, and how far the 99th percentile may stand from it.
const TAIL_FACTOR: f64 = 20.0;

/// Where `percent` of `n` ordered samples stands, by nearest rank. None for no samples, or for a
/// percentage outside 1 to 100.
fn rank(n: usize, percent: usize) -> Option<usize> {
    if !(1..=100).contains(&percent) {
        return None;
    }
    n.checked_mul(percent)?.div_ceil(100).checked_sub(1)
}

#[test]
fn percentiles_stand_at_the_nearest_rank() {
    for (count, median, tail) in [
        (0, None, None),
        (1, Some(0), Some(0)),
        (20, Some(9), Some(18)),
        (60, Some(29), Some(56)),
        (100, Some(49), Some(94)),
        (2_000, Some(999), Some(1_899)),
    ] {
        assert_eq!(
            (rank(count, 50), rank(count, 95)),
            (median, tail),
            "{count}"
        );
    }
    assert_eq!((rank(100, 0), rank(100, 101)), (None, None));
}

/// The observations of one case, in the order taken.
pub struct Case<'a> {
    pub name: &'a str,
    /// How many others stand beside what is timed.
    pub crowd: usize,
    pub operations_per_sample: usize,
    /// Nanoseconds of each sample, as the clock gave them.
    pub taken: &'a [u128],
}

/// What a timing run says and keeps.
pub struct Report {
    lines: Vec<String>,
    samples: Vec<String>,
    within: bool,
}

impl Report {
    pub fn new() -> Self {
        Self {
            lines: Vec::new(),
            samples: vec!["case\tcrowd\toperations_per_sample\tnanoseconds".to_owned()],
            within: true,
        }
    }

    /// Judge one case against `limit`, the median nanoseconds one operation may take.
    pub fn note(&mut self, case: Case<'_>, limit: f64) -> Result<(), String> {
        let mut ordered = case.taken.to_vec();
        ordered.sort_unstable();
        let each = case.operations_per_sample as f64;
        let at = |percent| {
            rank(ordered.len(), percent)
                .and_then(|at| ordered.get(at))
                .map(|&nanos| nanos as f64 / each)
                .ok_or_else(|| [case.name, ": no samples"].concat())
        };
        let (p50, p95, p99) = (at(50)?, at(95)?, at(99)?);
        let ok = p50 <= limit && p99 <= p50 * TAIL_FACTOR + 1_000.0;
        self.within &= ok;
        self.lines.push(
            [
                case.name,
                " crowd=",
                &case.crowd.to_string(),
                " observations=",
                &ordered.len().to_string(),
                " operations_per_sample=",
                &case.operations_per_sample.to_string(),
                " p50=",
                &(p50 as u64).to_string(),
                "ns p95=",
                &(p95 as u64).to_string(),
                "ns p99=",
                &(p99 as u64).to_string(),
                "ns limit=",
                &(limit as u64).to_string(),
                if ok { "ns ok" } else { "ns OVER" },
            ]
            .concat(),
        );
        let taken: Vec<String> = case.taken.iter().map(u128::to_string).collect();
        self.samples.push(
            [
                case.name,
                "\t",
                &case.crowd.to_string(),
                "\t",
                &case.operations_per_sample.to_string(),
                "\t",
                &taken.join(" "),
            ]
            .concat(),
        );
        Ok(())
    }

    /// Write `{name}.txt` and its samples, moving what the report said before into the history;
    /// then fail if any case was over its limit.
    pub fn keep(self, name: &str) -> Result<(), String> {
        let root = Path::new("../../artifacts/retest/gas-perf");
        let report = root.join([name, ".txt"].concat());
        let write = || -> std::io::Result<()> {
            fs::create_dir_all(root)?;
            if report.exists() {
                let before = fs::read_to_string(&report)?;
                let when = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_err(std::io::Error::other)?;
                let head = [
                    "\n## ",
                    name,
                    ".txt replaced at ",
                    &when.as_secs().to_string(),
                    "\n",
                ]
                .concat();
                let mut history = fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(root.join("history.txt"))?;
                history.write_all([head, before].concat().as_bytes())?;
            }
            fs::write(&report, self.lines.join("\n") + "\n")?;
            fs::write(
                root.join([name, "-samples.tsv"].concat()),
                self.samples.join("\n") + "\n",
            )
        };
        write().map_err(|why| why.to_string())?;
        if self.within {
            Ok(())
        } else {
            Err(["budget: a case of ", name, " is over its threshold"].concat())
        }
    }
}
