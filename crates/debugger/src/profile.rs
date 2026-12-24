//! What each node and function cost, as a Debug build of the game counts it:
//! every run is counted, and its duration falls in one of a fixed number of
//! buckets, so nothing is sampled away and percentiles are within an eighth.
//! A node lasts from its arrival to the next one in the same activation, or
//! to the end of that activation; the time of what it calls is part of it,
//! and so are its allocations. Only those of Rust code in the game library are
//! counted: what the engine allocates on its side cannot be measured.

use crate::waits::word;
use std::collections::BTreeMap;

/// Buckets, sites, functions, the cost of a probe, activations lost, probes
/// made, runs the debugger held and how many times it let the game go on.
pub(crate) const HEADER: usize = 64;
/// Where the last of those is, which the debugger writes.
pub(crate) const STOPS_AT: u64 = 56;
/// Key, calls, total, longest, allocations and their bytes, before the
/// buckets.
const FIXED: usize = 48;
/// The most sites or functions a table that is one can hold.
const MOST: u64 = 1 << 20;

/// The durations of one node, function or group of them.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Cost {
    pub calls: u64,
    pub total_ns: u64,
    pub max_ns: u64,
    /// Requests of Rust code to its allocator, over every run.
    pub rust_allocations: u64,
    /// The bytes those requests asked for.
    pub rust_bytes: u64,
    /// The timed runs by their duration, in buckets that widen with it.
    pub buckets: Vec<u64>,
}

/// The shortest duration of bucket `at` and how many nanoseconds it spans.
fn span_of(at: u64) -> (u64, u64) {
    if at < 8 {
        return (at, 1);
    }
    let shift = u32::try_from(at / 8 - 1).ok();
    let Some(width) = shift.and_then(|shift| 1u64.checked_shl(shift)) else {
        return (u64::MAX, 1);
    };
    ((8 + at % 8).saturating_mul(width), width)
}

impl Cost {
    /// The runs that were timed: all but those the debugger held.
    pub fn timed(&self) -> u64 {
        self.buckets.iter().sum()
    }

    /// The duration that `percent` of the timed runs did not exceed.
    pub fn percentile(&self, percent: u32) -> u64 {
        let counted = self.timed();
        if counted == 0 {
            return 0;
        }
        let wanted = counted.saturating_mul(u64::from(percent)).div_ceil(100);
        let mut below = 0;
        for (at, held) in (0u64..).zip(&self.buckets) {
            below += held;
            if below >= wanted.max(1) {
                let (low, width) = span_of(at);
                return low.saturating_add(width / 2).min(self.max_ns);
            }
        }
        self.max_ns
    }

    /// Count the runs of `other` as runs of this too.
    pub fn add(&mut self, other: &Self) {
        self.calls += other.calls;
        self.total_ns += other.total_ns;
        self.max_ns = self.max_ns.max(other.max_ns);
        self.rust_allocations += other.rust_allocations;
        self.rust_bytes += other.rust_bytes;
        let more = other.buckets.len().saturating_sub(self.buckets.len());
        self.buckets.extend(std::iter::repeat_n(0, more));
        for (held, added) in self.buckets.iter_mut().zip(&other.buckets) {
            *held += added;
        }
    }
}

/// The costs that share a key added up, such as those of a graph.
pub fn merged<'c, K: Ord>(costs: impl IntoIterator<Item = (K, &'c Cost)>) -> BTreeMap<K, Cost> {
    let mut found: BTreeMap<K, Cost> = BTreeMap::new();
    for (key, cost) in costs {
        found.entry(key).or_default().add(cost);
    }
    found
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NodeCost {
    /// The site of the node, in the map of the generated code.
    pub site: u32,
    pub cost: Cost,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FunctionCost {
    /// Its number among the functions of the program.
    pub number: u32,
    /// The site of its declaration: a handler and the continuations of its
    /// waits share it.
    pub site: u32,
    /// The site of its first node, which says the graph it is written in.
    pub entry: u32,
    pub cost: Cost,
}

/// Everything counted since the game started.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Profile {
    /// What one probe takes, as the game measured it.
    pub probe_ns: u64,
    /// Probes made.
    pub probes: u64,
    /// Activations nested too deep to be timed.
    pub lost: u64,
    /// Runs the debugger held the game during: counted, and not timed.
    pub held: u64,
    pub nodes: Vec<NodeCost>,
    pub functions: Vec<FunctionCost>,
}

/// What takes a profile each time it changed.
pub type ProfileSink = Box<dyn FnMut(Profile) + Send>;

/// A field of the export, quoted when it needs to be.
fn field(text: &str) -> String {
    if text.contains([',', '"', '\n', '\r']) {
        ["\"", &text.replace('"', "\"\""), "\""].concat()
    } else {
        String::from(text)
    }
}

/// One line of the export. What a row has no measure of is left empty.
fn row(scope: &str, name: &str, sites: [Option<u32>; 2], numbers: [Option<u64>; 8]) -> String {
    let sites = sites.map(|site| site.map_or_else(String::new, |site| site.to_string()));
    let numbers = numbers.map(|number| number.map_or_else(String::new, |held| held.to_string()));
    let [site, entry] = sites;
    let mut fields = vec![String::from(scope), site, entry, field(name)];
    fields.extend(numbers);
    [&fields.join(","), "\n"].concat()
}

/// What a row says of a cost. One with no timed run has no time to say.
fn measures(cost: &Cost) -> [Option<u64>; 8] {
    let timed = cost.timed() > 0;
    let time = |held: u64| timed.then_some(held);
    [
        Some(cost.calls),
        time(cost.total_ns),
        time(cost.percentile(50)),
        time(cost.percentile(95)),
        time(cost.percentile(99)),
        time(cost.max_ns),
        Some(cost.rust_allocations),
        Some(cost.rust_bytes),
    ]
}

/// Lines of the export for costs that are no one site's, such as those of a
/// class, under `scope` and their names.
pub fn export_rows<'c>(scope: &str, rows: impl IntoIterator<Item = (String, &'c Cost)>) -> String {
    let line = |(name, cost): (String, &Cost)| row(scope, &name, [None, None], measures(cost));
    rows.into_iter().map(line).collect()
}

impl Profile {
    /// The time the probes themselves took.
    pub fn overhead_ns(&self) -> u64 {
        self.probes.saturating_mul(self.probe_ns)
    }

    /// The profile as comma separated values, each node and function under the
    /// name `name` gives its site.
    pub fn export(&self, name: impl Fn(u32) -> String) -> String {
        // The last two are of Rust code alone; the engine's cannot be seen.
        let mut out = String::from(
            "scope,site,entry,name,calls,total_ns,p50_ns,p95_ns,p99_ns,max_ns,\
             rust_allocations,rust_allocated_bytes\n",
        );
        for held in &self.functions {
            let sites = [Some(held.site), Some(held.entry)];
            out.push_str(&row(
                "function",
                &name(held.entry),
                sites,
                measures(&held.cost),
            ));
        }
        for held in &self.nodes {
            let sites = [Some(held.site), None];
            out.push_str(&row("node", &name(held.site), sites, measures(&held.cost)));
        }
        // What measuring cost: probes made, their time and that of one.
        let probe = Some(self.probe_ns);
        let [probes, overhead] = [self.probes, self.overhead_ns()].map(Some);
        let sampling = [probes, overhead, probe, probe, probe, probe, None, None];
        out.push_str(&row("sampling", "", [None, None], sampling));
        let zero = Some(0);
        for (scope, count) in [("lost", self.lost), ("held", self.held)] {
            let numbers = [Some(count), zero, zero, zero, zero, zero, None, None];
            out.push_str(&row(scope, "", [None, None], numbers));
        }
        out
    }
}

/// What a table with `header` holds in all, when it is one.
pub(crate) fn length(header: &[u8]) -> Option<usize> {
    let field = |index: usize| word(header, index * 8);
    let (buckets, sites, functions) = (field(0)?, field(1)?, field(2)?);
    if buckets == 0 || buckets > 1024 || sites > MOST || functions > MOST {
        return None;
    }
    let entry = entry_size(buckets)?;
    let entries = usize::try_from(sites.checked_add(functions)?).ok()?;
    entries.checked_mul(entry)?.checked_add(HEADER)
}

fn entry_size(buckets: u64) -> Option<usize> {
    let held = usize::try_from(buckets).ok()?.checked_mul(4)?;
    Some(FIXED + held.next_multiple_of(8))
}

/// The key of the entry at `at` and what it counted, when it ran at all.
fn cost(table: &[u8], at: usize, buckets: u64) -> Option<(u64, Cost)> {
    let field = |index: usize| word(table, at + index * 8);
    let calls = field(1).filter(|calls| *calls > 0)?;
    let held = usize::try_from(buckets).ok()?.checked_mul(4)?;
    let held = table.get(at + FIXED..at + FIXED + held)?;
    let (held, _) = held.as_chunks::<4>();
    let buckets = held
        .iter()
        .map(|bytes| u64::from(u32::from_le_bytes(*bytes)))
        .collect();
    let found = Cost {
        calls,
        total_ns: field(2)?,
        max_ns: field(3)?,
        rust_allocations: field(4)?,
        rust_bytes: field(5)?,
        buckets,
    };
    Some((field(0)?, found))
}

/// The profile `table` holds.
pub(crate) fn decode(table: &[u8]) -> Option<Profile> {
    if length(table)? > table.len() {
        return None;
    }
    let field = |index: usize| word(table, index * 8);
    let (buckets, sites, functions) = (field(0)?, field(1)?, field(2)?);
    let entry = entry_size(buckets)?;
    let at = |index: u64| {
        let index = usize::try_from(index).ok()?;
        Some(HEADER + index.checked_mul(entry)?)
    };
    let nodes = (0..sites).filter_map(|site| {
        let (_, cost) = cost(table, at(site)?, buckets)?;
        let site = u32::try_from(site).ok()?;
        Some(NodeCost { site, cost })
    });
    let functions = (sites..sites + functions).filter_map(|index| {
        let (key, cost) = cost(table, at(index)?, buckets)?;
        Some(FunctionCost {
            number: u32::try_from(index - sites).ok()?,
            site: u32::try_from(key >> 32).ok()?,
            entry: u32::try_from(key & u64::from(u32::MAX)).ok()?,
            cost,
        })
    });
    Some(Profile {
        probe_ns: field(3)?,
        lost: field(4)?,
        probes: field(5)?,
        held: field(6)?,
        nodes: nodes.collect(),
        functions: functions.collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::{decode, merged};

    /// Twenty-four buckets: up to 63 ns exactly to their eighth.
    const BUCKETS: u64 = 40;

    /// An entry whose runs are `(bucket, how many)`.
    fn entry(key: u64, total: u64, longest: u64, runs: &[(usize, u32)]) -> Vec<u8> {
        let calls: u64 = runs.iter().map(|(_, count)| u64::from(*count)).sum();
        let mut buckets = vec![0u32; BUCKETS as usize];
        for (at, count) in runs {
            if let Some(held) = buckets.get_mut(*at) {
                *held = *count;
            }
        }
        // Two allocations of 24 bytes for each run.
        let fixed = [key, calls, total, longest, calls * 2, calls * 48];
        let fixed = fixed.iter().flat_map(|word| word.to_le_bytes());
        fixed
            .chain(buckets.iter().flat_map(|count| count.to_le_bytes()))
            .collect()
    }

    fn table() -> Vec<u8> {
        let header = [BUCKETS, 2, 1, 30, 4, 9, 3, 12];
        let mut out: Vec<u8> = header.iter().flat_map(|word| word.to_le_bytes()).collect();
        // Site 0 never ran; site 1 ran 100 times: 90 of 5 ns, 9 of 20 ns and
        // one of 32 to 35 ns. Bucket 18 holds 20 and 21, bucket 24 32 to 35.
        out.extend(entry(0, 0, 0, &[]));
        out.extend(entry(0, 662, 33, &[(5, 90), (18, 9), (24, 1)]));
        out.extend(entry((7 << 32) | 1, 900, 500, &[(5, 2)]));
        out
    }

    #[test]
    fn percentiles_are_read_from_the_buckets_of_what_ran() -> Result<(), &'static str> {
        let profile = decode(&table()).ok_or("no profile")?;
        assert_eq!((profile.probe_ns, profile.lost, profile.probes), (30, 4, 9));
        assert_eq!(profile.overhead_ns(), 270);
        let sites: Vec<_> = profile.nodes.iter().map(|held| held.site).collect();
        assert_eq!(sites, [1]);
        let cost = profile.nodes.first().map(|held| &held.cost);
        let found = cost.map(|cost| [50, 95, 99, 100].map(|p| cost.percentile(p)));
        assert_eq!(found, Some([5, 21, 21, 33]));
        let function = profile.functions.first();
        assert_eq!(function.map(|held| (held.site, held.entry)), Some((7, 1)));
        Ok(())
    }

    #[test]
    fn a_table_cut_short_or_of_another_kind_is_none() {
        let mut held = table();
        held.pop();
        assert_eq!(decode(&held), None);
        assert_eq!(decode(&[0; 48]), None);
    }

    #[test]
    fn costs_of_one_group_add_up_and_are_exported() -> Result<(), &'static str> {
        let profile = decode(&table()).ok_or("no profile")?;
        let nodes = profile.nodes.iter().map(|held| (1, &held.cost));
        let functions = profile.functions.iter().map(|held| (1, &held.cost));
        let whole = merged(nodes.chain(functions));
        let whole = whole.get(&1);
        assert_eq!(
            whole.map(|cost| (cost.calls, cost.total_ns, cost.max_ns)),
            Some((102, 1562, 500))
        );
        let asked = whole.map(|cost| (cost.rust_allocations, cost.rust_bytes));
        assert_eq!(asked, Some((204, 4896)));
        let text = profile.export(|site| ["say \"", &site.to_string(), "\", twice"].concat());
        let rows: Vec<&str> = text.lines().collect();
        assert_eq!(rows.len(), 6, "{text}");
        assert_eq!(
            rows.get(2).copied(),
            Some("node,1,,\"say \"\"1\"\", twice\",100,662,5,21,21,33,200,4800"),
        );
        let heading = rows
            .first()
            .map(|held| held.ends_with(",rust_allocated_bytes"));
        assert_eq!(heading, Some(true), "{text}");
        // Sampling has no allocations to tell: empty, not zero.
        assert_eq!(
            rows.get(3).copied(),
            Some("sampling,,,,9,270,30,30,30,30,,")
        );
        Ok(())
    }

    #[test]
    fn runs_the_debugger_held_are_counted_and_have_no_time() -> Result<(), &'static str> {
        let mut held = table();
        // The function ran twice and both times the game was held.
        let last = held.len() - (48 + BUCKETS as usize * 4);
        held.truncate(last);
        held.extend(entry((7 << 32) | 1, 0, 0, &[]));
        let runs = held.get_mut(last + 8..last + 16).ok_or("no calls")?;
        runs.copy_from_slice(&2u64.to_le_bytes());
        let profile = decode(&held).ok_or("no profile")?;
        assert_eq!(profile.held, 3);
        let function = profile.functions.first().ok_or("no function")?;
        assert_eq!((function.number, function.cost.calls), (0, 2));
        assert_eq!(function.cost.timed(), 0);
        let rows = super::export_rows("class", [(String::from("Orc"), &function.cost)]);
        assert_eq!(rows, "class,,,Orc,2,,,,,,0,0\n");
        let text = profile.export(|site| site.to_string());
        assert!(text.contains("\nheld,,,,3,0,0,0,0,0,,\n"), "{text}");
        Ok(())
    }
}
