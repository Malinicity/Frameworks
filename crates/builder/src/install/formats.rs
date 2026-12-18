//! The two texts an installation is recorded in: the ownership record of the
//! version that is installed and the journal of a change that is under way.

use super::TEXT;
use crate::manifest::hex;
use compiler::Fnv;
use std::io;

const RECORD: &str = "frameworks-record 1\n";
const JOURNAL: &[u8] = b"frameworks-journal 1\n";

/// What is installed: the confirmed ownership of one version.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Record {
    pub version: String,
    pub number: u64,
    pub identity: String,
    pub size: u64,
    pub sum: u64,
}

impl Record {
    pub(super) fn library(&self) -> String {
        ["frameworks_game_", &self.number.to_string(), ".dll"].concat()
    }

    pub(super) fn text(&self) -> Vec<u8> {
        let body = [
            RECORD,
            "version ",
            &self.version,
            "\nnumber ",
            &self.number.to_string(),
            "\nidentity ",
            &self.identity,
            "\nsize ",
            &self.size.to_string(),
            "\nsum ",
            &hex(self.sum),
            "\n",
        ]
        .concat();
        let mut check = Fnv::new();
        check.feed(body.as_bytes());
        [&body, "end ", &hex(check.finish()), "\n"]
            .concat()
            .into_bytes()
    }

    pub(super) fn parse(bytes: &[u8]) -> io::Result<Self> {
        let bad = || io::Error::other("the ownership record is damaged");
        let text = std::str::from_utf8(bytes).map_err(|_| bad())?;
        let rest = text.strip_prefix(RECORD).ok_or_else(bad)?;
        let mut lines = rest.lines();
        let mut field = |name: &str| {
            lines
                .next()
                .and_then(|line| line.strip_prefix(name))
                .ok_or_else(bad)
        };
        let version = field("version ")?.to_string();
        let number = field("number ")?.parse().map_err(|_| bad())?;
        let identity = field("identity ")?.to_string();
        let size = field("size ")?.parse().map_err(|_| bad())?;
        let sum = u64::from_str_radix(field("sum ")?, 16).map_err(|_| bad())?;
        let held = Self {
            version,
            number,
            identity,
            size,
            sum,
        };
        let version = [&hex(held.sum), "-", &held.number.to_string()].concat();
        let repaired = [&hex(held.sum), "-0", &held.number.to_string()].concat();
        if held.text() != bytes
            || (held.version != version && held.version != repaired)
            || held.size == u64::MAX
        {
            return Err(bad());
        }
        Ok(held)
    }
}

/// The bytes of one text before and after the change; `None` is absence.
pub(super) struct Leaf {
    pub before: Option<Vec<u8>>,
    pub after: Option<Vec<u8>>,
}

pub(super) struct Journal {
    pub version: String,
    pub record: Leaf,
    pub descriptor: Leaf,
    pub list: Leaf,
}

fn put(out: &mut Vec<u8>, bytes: Option<&[u8]>) {
    match bytes {
        None => out.push(0),
        Some(held) => {
            out.push(1);
            out.extend_from_slice(&(held.len() as u64).to_le_bytes());
            out.extend_from_slice(held);
        }
    }
}

fn take<'a>(rest: &mut &'a [u8], count: usize) -> io::Result<&'a [u8]> {
    let (head, tail) = rest
        .split_at_checked(count)
        .ok_or_else(|| io::Error::other("the journal is damaged"))?;
    *rest = tail;
    Ok(head)
}

fn get(rest: &mut &[u8]) -> io::Result<Option<Vec<u8>>> {
    get_bounded(rest, TEXT)
}

fn get_bounded(rest: &mut &[u8], limit: u64) -> io::Result<Option<Vec<u8>>> {
    let bad = || io::Error::other("the journal is damaged");
    let flag = take(rest, 1)?.first().copied().ok_or_else(bad)?;
    if flag == 0 {
        return Ok(None);
    }
    let size = <[u8; 8]>::try_from(take(rest, 8)?).map_err(|_| bad())?;
    let size = usize::try_from(u64::from_le_bytes(size)).map_err(|_| bad())?;
    if flag != 1 || size as u64 > limit {
        return Err(bad());
    }
    Ok(Some(take(rest, size)?.to_vec()))
}

impl Journal {
    pub(super) fn text(&self) -> Vec<u8> {
        let mut out = JOURNAL.to_vec();
        put(&mut out, Some(self.version.as_bytes()));
        for leaf in [&self.record, &self.descriptor, &self.list] {
            put(&mut out, leaf.before.as_deref());
            put(&mut out, leaf.after.as_deref());
        }
        let mut check = Fnv::new();
        check.feed(&out);
        out.extend_from_slice(&check.finish().to_le_bytes());
        out
    }

    pub(super) fn parse(bytes: &[u8]) -> io::Result<Self> {
        let bad = || io::Error::other("the journal is damaged");
        let (body, sum) = bytes
            .split_at_checked(bytes.len().saturating_sub(8))
            .ok_or_else(bad)?;
        let mut check = Fnv::new();
        check.feed(body);
        if sum != check.finish().to_le_bytes() {
            return Err(bad());
        }
        let mut rest = body.strip_prefix(JOURNAL).ok_or_else(bad)?;
        let version = get(&mut rest)?.ok_or_else(bad)?;
        let version = String::from_utf8(version).map_err(|_| bad())?;
        if !super::version_name(&version) {
            return Err(bad());
        }
        let mut leaf = || -> io::Result<Leaf> {
            Ok(Leaf {
                before: get(&mut rest)?,
                after: get(&mut rest)?,
            })
        };
        let held = Self {
            version,
            record: leaf()?,
            descriptor: leaf()?,
            list: Leaf {
                before: get(&mut rest)?,
                after: get_bounded(&mut rest, super::list::RECOVERY_LIMIT)?,
            },
        };
        let extended = held
            .list
            .after
            .as_ref()
            .is_some_and(|bytes| bytes.len() as u64 > TEXT);
        if extended
            && held.list.after.as_deref()
                != Some(super::registration(super::listed(&held.list.before))?.as_slice())
        {
            return Err(bad());
        }
        if !rest.is_empty() {
            return Err(bad());
        }
        Ok(held)
    }
}
