//! What a measured run leaves behind and how it is judged. A run that did not do its work is an
//! execution failure; one that did it too slowly is a budget failure, and says so apart.

use super::rank::rank;
use crate::support::Outcome;
use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// The cases and how many samples each side of each has to bring.
const CASES: [(&str, usize); 5] = [
    ("mix 400000 turns", 100),
    ("walk 20000 turns", 100),
    ("label 20000 turns", 100),
    ("hero tick of 500", 2_000),
    ("projectile tick of 500", 2_000),
];
/// Canon §20.3: how much generated code may take, in hundredths of the handwritten time.
const MEDIAN_BUDGET: u128 = 105;
const TAIL_BUDGET: u128 = 110;

fn tagged<'a>(printed: &'a str, tag: &'a str) -> impl Iterator<Item = &'a str> {
    printed
        .lines()
        .filter_map(move |line| line.strip_prefix(tag))
}

fn lines<'a>(head: &'a str, rows: impl Iterator<Item = &'a str>) -> String {
    let mut held = vec![head];
    held.extend(rows);
    held.join("\n") + "\n"
}

/// Write the rows, the raw samples and what was retained, and add the rows to the runs so far.
pub(super) fn keep(place: &Path, printed: &str) -> Outcome {
    fs::create_dir_all(place)?;
    let rows: Vec<&str> = tagged(printed, "COST\t").collect();
    fs::write(place.join("engine-costs.tsv"), rows.join("\n") + "\n")?;
    let retained = tagged(printed, "RETAINED\t").collect::<Vec<_>>();
    fs::write(
        place.join("engine-costs-retention.tsv"),
        retained.join("\n") + "\n",
    )?;
    let when = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let cpus = std::thread::available_parallelism()?.get();
    let environment = [
        "# run=",
        &when.to_string(),
        " profile=release os=",
        std::env::consts::OS,
        " arch=",
        std::env::consts::ARCH,
        " cpus=",
        &cpus.to_string(),
        "\n# microseconds in the order taken; in a loop case the generated side ran first in \
         every even sample\ncase\tside\tsamples",
    ]
    .concat();
    fs::write(
        place.join("engine-costs-samples.tsv"),
        lines(&environment, tagged(printed, "SAMPLES\t")),
    )?;
    let mut history = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(place.join("engine-costs-history.tsv"))?;
    for row in rows.iter().skip(1) {
        let line = [&when.to_string(), "\t", row, "\n"].concat();
        history.write_all(line.as_bytes())?;
    }
    Ok(())
}

/// Median and tail of one side, as the game said them and as its samples give them.
fn side(printed: &str, case: &str, side: &str, wanted: usize) -> Result<(u128, u128), String> {
    let named = [case, " ", side].concat();
    let fail = |why: &str| ["execution: ", &named, ": ", why].concat();
    let rows: Vec<Vec<&str>> = tagged(printed, "COST\t")
        .map(|row| row.split('\t').collect::<Vec<_>>())
        .filter(|row| row.first() == Some(&case) && row.get(2) == Some(&side))
        .collect();
    let [row] = rows.as_slice() else {
        return Err(fail("not exactly one row"));
    };
    let &[_, unit, _, samples, median, tail, _] = row.as_slice() else {
        return Err(fail("not seven columns"));
    };
    if unit != "us" || samples.parse() != Ok(wanted) {
        return Err(fail("wrong unit or number of samples"));
    }
    let head = [case, "\t", side, "\t"].concat();
    let mut taken = tagged(printed, "SAMPLES\t")
        .filter_map(|series| series.strip_prefix(&head))
        .flat_map(|series| series.split(' '))
        .map(str::parse::<u128>)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| fail("a sample that is not a number"))?;
    taken.sort_unstable();
    let at = |percent| rank(taken.len(), percent).and_then(|at| taken.get(at).copied());
    let said = (median.parse().ok(), tail.parse().ok());
    match said {
        (Some(median), Some(tail))
            if taken.len() == wanted && (at(50), at(95)) == (Some(median), Some(tail)) =>
        {
            Ok((median, tail))
        }
        _ => Err(fail("the row does not agree with its samples")),
    }
}

/// The run did all its work; then every case is within the budget.
pub(super) fn judge(printed: &str) -> Outcome {
    let failed = printed.contains("fault") || printed.contains("MISSING");
    if failed || !printed.lines().any(|line| line == "END") {
        return Err(["execution: the game did not finish its work\n", printed]
            .concat()
            .into());
    }
    if tagged(printed, "RETAINED\t").count() != 6 {
        return Err("execution: not every retention row".into());
    }
    let mut over = Vec::new();
    for (case, wanted) in CASES {
        let generated = side(printed, case, "generated", wanted)?;
        let hand = side(printed, case, "hand", wanted)?;
        if hand.0 == 0 || hand.1 == 0 {
            return Err(["execution: ", case, ": no time to compare with"]
                .concat()
                .into());
        }
        for (what, made, written, budget) in [
            (" p50 ", generated.0, hand.0, MEDIAN_BUDGET),
            (" p95 ", generated.1, hand.1, TAIL_BUDGET),
        ] {
            if 100 * made > budget * written {
                over.push(
                    [
                        case,
                        what,
                        &made.to_string(),
                        " us against ",
                        &written.to_string(),
                        " us, limit ",
                        &budget.to_string(),
                        " %",
                    ]
                    .concat(),
                );
            }
        }
    }
    if over.is_empty() {
        Ok(())
    } else {
        Err(["budget: ", &over.join("; ")].concat().into())
    }
}

#[cfg(test)]
mod tests {
    use super::{CASES, judge};

    /// What a run prints when every generated sample is `made` and every handwritten one 100.
    fn run(made: u64) -> String {
        let mut printed = vec!["RETAINED\theader".to_owned(); 6];
        for (case, samples) in CASES {
            for (side, took) in [("generated", made), ("hand", 100)] {
                let took = took.to_string();
                let count = samples.to_string();
                let row = ["COST", case, "us", side, &count, &took, &took, "0"];
                printed.push(row.join("\t"));
                let taken = vec![took.as_str(); samples].join(" ");
                printed.push(["SAMPLES", case, side, &taken].join("\t"));
            }
        }
        printed.push("END".to_owned());
        printed.join("\n")
    }

    #[test]
    fn a_slow_run_and_an_unfinished_one_fail_apart() {
        let said = |printed: &str| judge(printed).map_err(|why| why.to_string());
        assert_eq!(said(&run(105)), Ok(()));
        let slow = said(&run(106)).err();
        assert!(slow.is_some_and(|why| why.starts_with("budget: ") && !why.contains("p95")));
        let slower = said(&run(111)).err();
        assert!(slower.is_some_and(|why| why.contains("p95")));
        for broken in [
            run(100).replace("END", ""),
            run(100).replace("\thand\t100\t", "\thand\t99\t"),
            [run(100).as_str(), "fault: not the same"].join("\n"),
        ] {
            let why = said(&broken).err();
            assert!(why.is_some_and(|why| why.starts_with("execution: ")));
        }
    }
}
