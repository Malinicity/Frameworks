//! Which generation is active: two receipts written in turn, each complete or
//! ignored, and the gate that decides between activating and cancelling.

use super::{Generation, Store, StoreError};
use crate::environment::Engine;
use crate::manifest::{canonical, digits, hex};
use crate::paths;
use crate::run::Failure;
use compiler::Fnv;
use std::fs;
use std::io;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

const SLOTS: [&str; 2] = ["active.0", "active.1"];
const OPEN: u8 = 0;
const CANCELED: u8 = 1;
const CLAIMED: u8 = 2;

/// The one decision between activating a generation and cancelling it: the
/// first of the two wins, and the other is told it lost.
#[derive(Debug, Default)]
pub struct CommitGate(AtomicU8);

impl CommitGate {
    fn set_once(&self, next: u8) -> bool {
        self.0
            .compare_exchange(OPEN, next, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }

    /// Cancel the activation. False when it was already committed or canceled.
    pub fn cancel(&self) -> bool {
        self.set_once(CANCELED)
    }

    pub(crate) fn claim(&self) -> bool {
        self.set_once(CLAIMED)
    }
}

/// What the store can still vouch for as active, and what the user should know
/// about how it was found.
#[derive(Debug, Default)]
pub struct Recovery {
    pub generation: Option<Generation>,
    pub warning: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Receipt {
    pub(super) sequence: u64,
    pub(super) number: u64,
    pub(super) identity: String,
    pub(super) manifest_sum: u64,
}

impl Receipt {
    pub(super) fn text(&self) -> String {
        let fields = [
            "active-v1",
            &self.sequence.to_string(),
            &self.number.to_string(),
            &self.identity,
            &hex(self.manifest_sum),
        ]
        .join(" ");
        let mut check = Fnv::new();
        check.feed(fields.as_bytes());
        [&fields, " ", &hex(check.finish()), "\n"].concat()
    }

    fn parse(text: &str) -> Option<Self> {
        let mut fields = text.strip_suffix('\n')?.split(' ');
        fields.next().filter(|tag| *tag == "active-v1")?;
        let receipt = Self {
            sequence: canonical(fields.next()?)?,
            number: canonical(fields.next()?)?,
            identity: fields.next()?.to_string(),
            manifest_sum: digits(fields.next()?)?,
        };
        (receipt.sequence != 0
            && receipt.number != 0
            && digits(&receipt.identity).is_some()
            && receipt.text() == text)
            .then_some(receipt)
    }
}

#[derive(Default)]
struct Receipts {
    held: [Option<Receipt>; 2],
    problems: Vec<String>,
    inaccessible: bool,
}

fn read_slot(path: &std::path::Path) -> io::Result<Option<Receipt>> {
    use std::io::Read;
    if !paths::present(path)? {
        return Ok(None);
    }
    paths::ordinary(path, false)?;
    let mut bytes = Vec::new();
    fs::File::open(path)?.take(4097).read_to_end(&mut bytes)?;
    if bytes.len() <= 4096
        && let Ok(text) = std::str::from_utf8(&bytes)
        && let Some(receipt) = Receipt::parse(text)
    {
        return Ok(Some(receipt));
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        "invalid activation receipt",
    ))
}

impl Store {
    fn receipts(&self) -> Receipts {
        let mut found = Receipts::default();
        for (slot, name) in found.held.iter_mut().zip(SLOTS) {
            match read_slot(&self.root.join(name)) {
                Ok(receipt) => *slot = receipt,
                Err(error) => {
                    found.inaccessible |= error.kind() != io::ErrorKind::InvalidData;
                    found
                        .problems
                        .push([name, ": ", &error.to_string()].concat());
                }
            }
        }
        found
    }

    /// The numbers the activations name, or none when one of them cannot be
    /// read: then what is active is not known.
    pub(super) fn activated(&self) -> Option<Vec<u64>> {
        let Receipts { held, problems, .. } = self.receipts();
        let numbers = held.iter().flatten().map(|receipt| receipt.number);
        problems.is_empty().then(|| numbers.collect())
    }

    /// The generation a receipt names, when it is still exactly that one.
    fn admitted(&self, receipt: &Receipt) -> io::Result<Generation> {
        let found = self.read(receipt.number)?;
        if found.identity() != receipt.identity || found.manifest().sum() != receipt.manifest_sum {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "a generation other than the one activated",
            ));
        }
        Ok(found)
    }

    /// The last admitted activation that can still be verified. Never another
    /// generation in its place.
    pub fn recover_active(&self) -> Result<Recovery, StoreError> {
        let _alone = self.exclusive()?;
        let Receipts { held, problems, .. } = self.receipts();
        let any = held.iter().any(Option::is_some) || !problems.is_empty();
        let mut newest: Vec<Receipt> = held.into_iter().flatten().collect();
        newest.sort_by_key(|receipt| std::cmp::Reverse(receipt.sequence));
        let mut problem = (!problems.is_empty()).then(|| problems.join(", "));
        for receipt in &newest {
            match self.admitted(receipt) {
                Ok(generation) => {
                    let warning = problem
                        .map(|why| ["Recovered a verified build with warnings: ", &why].concat());
                    return Ok(Recovery {
                        generation: Some(generation),
                        warning,
                    });
                }
                Err(error) => problem = problem.or(Some(error.to_string())),
            }
        }
        if !any {
            return Ok(Recovery::default());
        }
        let why = match problem {
            Some(why) => why,
            None => String::from("unreadable receipts"),
        };
        Ok(Recovery {
            generation: None,
            warning: Some(["No activated build can be verified: ", &why].concat()),
        })
    }

    /// The active generation, when there is one that can be vouched for.
    pub fn active(&self) -> Result<Option<Generation>, StoreError> {
        Ok(self.recover_active()?.generation)
    }

    /// Make `generation` the active one, after checking that it is whole.
    pub fn activate(&self, generation: &Generation) -> Result<(), StoreError> {
        self.activate_checked(generation, &AtomicBool::new(false), &CommitGate::default())
    }

    /// Activate unless the request was canceled first. The gate is the only
    /// arbiter: once it is claimed the outcome is that of the rename.
    pub fn activate_checked(
        &self,
        generation: &Generation,
        cancel: &AtomicBool,
        gate: &CommitGate,
    ) -> Result<(), StoreError> {
        let checkpoint = || {
            if cancel.load(Ordering::Acquire) {
                Err(StoreError::Cargo(Failure::Cancelled))
            } else {
                Ok(())
            }
        };
        let _alone = self.exclusive()?;
        checkpoint()?;
        if generation.directory != self.directory(generation.number()) {
            return Err(StoreError::Refused("a generation of another store"));
        }
        generation.verify()?;
        let engine = Engine::capture(self.engine.as_deref(), cancel)?;
        if engine.text() != generation.manifest().engine {
            return Err(StoreError::Refused(
                "the engine is not the one the build was checked against",
            ));
        }
        let Receipts {
            held,
            inaccessible,
            problems,
        } = self.receipts();
        if inaccessible {
            return Err(StoreError::Io(io::Error::other(problems.join(", "))));
        }
        let last = held.iter().flatten().map(|receipt| receipt.sequence).max();
        let sequence = last
            .map_or(Some(1), |last| last.checked_add(1))
            .ok_or(StoreError::Refused("the activation numbers are exhausted"))?;
        // Write over the slot that does not hold the newest good receipt.
        let good = |slot: usize| {
            held.get(slot)
                .and_then(Option::as_ref)
                .filter(|receipt| self.admitted(receipt).is_ok())
                .map(|receipt| receipt.sequence)
        };
        let [first, second] = SLOTS;
        let name = if good(0) > good(1) { second } else { first };
        let receipt = Receipt {
            sequence,
            number: generation.number(),
            identity: generation.identity().to_string(),
            manifest_sum: generation.manifest().sum(),
        };
        let path = self.root.join(name);
        if paths::present(&path)? {
            paths::ordinary(&path, false)?;
        }
        let staged = paths::sibling(&path)?;
        paths::new_file(&staged, receipt.text().as_bytes())?;
        let admitted = checkpoint().and_then(|()| {
            if gate.claim() {
                Ok(())
            } else {
                Err(StoreError::Cargo(Failure::Cancelled))
            }
        });
        let committed = admitted.and_then(|()| Ok(paths::rename(&staged, &path)?));
        if committed.is_err() && paths::present(&staged)? {
            fs::remove_file(&staged)?;
        }
        committed
    }
}
