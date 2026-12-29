//! The two texts an installation is recorded in: the ownership record of the
//! version that is installed and the journal of a change that is under way.

use super::{HEADER, TEXT, entry};
use crate::manifest::{hex, library_name};
use crate::store::Profile;
use compiler::Fnv;
use std::io;

const RECORD: &str = "frameworks-record 1\n";
const JOURNAL: &[u8] = b"frameworks-journal 1\n";

/// What the installed library was built from.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Origin {
    pub profile: Profile,
    /// The same for the libraries of both profiles of one set of sources.
    pub sources: String,
}

/// The library of one version directory.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Slot {
    pub version: String,
    pub number: u64,
    pub size: u64,
    pub sum: u64,
}

impl Slot {
    pub(super) fn library(&self) -> String {
        library_name(self.number)
    }

    /// The library as the Linux version of Frameworks names it.
    fn linux_library(&self) -> String {
        ["libframeworks_game_", &self.number.to_string(), ".so"].concat()
    }

    /// The directory is named by the content and the number it holds.
    fn named(&self) -> bool {
        [[&hex(self.sum), "-"], [&hex(self.sum), "-0"]]
            .iter()
            .any(|start| self.version == [start.concat(), self.number.to_string()].concat())
    }
}

/// What is installed: the confirmed ownership of one version.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Record {
    pub version: String,
    pub number: u64,
    pub identity: String,
    pub size: u64,
    pub sum: u64,
    /// Not said by the records written before profiles were kept apart.
    pub origin: Option<Origin>,
    /// The library of the other profile, built from the same sources.
    pub other: Option<Slot>,
}

impl Record {
    pub(super) fn slot(&self) -> Slot {
        Slot {
            version: self.version.clone(),
            number: self.number,
            size: self.size,
            sum: self.sum,
        }
    }

    /// The library this installation holds of the profile `of` is not, when it
    /// was built from the same sources.
    pub(super) fn kept(&self, of: &Origin) -> Option<Slot> {
        let held = self.origin.as_ref()?;
        if held.sources != of.sources {
            return None;
        }
        if held.profile == of.profile {
            self.other.clone()
        } else {
            Some(self.slot())
        }
    }

    /// The descriptor of this installation. An engine takes the entry with most
    /// of its features, so the editor's build loads what was installed last and
    /// each export template only the library of its profile.
    pub(super) fn descriptor(&self) -> String {
        self.described("windows", Slot::library)
    }

    /// The descriptor the Linux version writes for this record. A project brought
    /// from that system holds it: it is Frameworks' own, and is written over.
    pub(super) fn linux_descriptor(&self) -> String {
        self.described("linux", Slot::linux_library)
    }

    fn described(&self, system: &str, library: fn(&Slot) -> String) -> String {
        let current = self.slot();
        let mut text = String::from(HEADER);
        let mut name = |features: &str, slot: &Slot| {
            text.push_str(&entry(system, features, &slot.version, &library(slot)));
        };
        match &self.origin {
            None => {
                name("debug", &current);
                name("release", &current);
            }
            Some(origin) => {
                name("editor.debug", &current);
                for profile in [Profile::Debug, Profile::Release] {
                    let slot = if origin.profile == profile {
                        Some(&current)
                    } else {
                        self.other.as_ref()
                    };
                    if let Some(slot) = slot {
                        name(profile.name(), slot);
                    }
                }
            }
        }
        text
    }

    pub(super) fn text(&self) -> Vec<u8> {
        let mut body = [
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
        if let Some(origin) = &self.origin {
            let profile = origin.profile.name();
            body.extend(["profile ", profile, "\nsources ", &origin.sources, "\n"]);
        }
        if let Some(other) = &self.other {
            let number = other.number.to_string();
            let size = other.size.to_string();
            let sum = hex(other.sum);
            let fields = [&other.version, " ", &number, " ", &size, " ", &sum];
            body.extend(["other ", &fields.concat(), "\n"]);
        }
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
        let mut lines = rest.lines().peekable();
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
        let origin = match lines.next_if(|line| line.starts_with("profile ")) {
            None => None,
            Some(line) => {
                let named = line.strip_prefix("profile ").and_then(Profile::named);
                let sources = lines.next().and_then(|line| line.strip_prefix("sources "));
                Some(Origin {
                    profile: named.ok_or_else(bad)?,
                    sources: sources.ok_or_else(bad)?.to_string(),
                })
            }
        };
        let other = lines
            .next_if(|line| line.starts_with("other "))
            .map(|line| {
                let fields: Vec<&str> = line.split(' ').collect();
                let [_, version, number, size, sum] = fields.as_slice() else {
                    return Err(bad());
                };
                Ok(Slot {
                    version: (*version).to_string(),
                    number: number.parse().map_err(|_| bad())?,
                    size: size.parse().map_err(|_| bad())?,
                    sum: u64::from_str_radix(sum, 16).map_err(|_| bad())?,
                })
            })
            .transpose()?;
        let held = Self {
            version,
            number,
            identity,
            size,
            sum,
            origin,
            other,
        };
        let whole = |slot: &Slot| slot.named() && slot.size != u64::MAX;
        if held.text() != bytes
            || !whole(&held.slot())
            || !held.other.as_ref().is_none_or(whole)
            || (held.other.is_some() && held.origin.is_none())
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
