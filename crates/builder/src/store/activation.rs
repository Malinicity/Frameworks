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
struct Receipt {
    sequence: u64,
    number: u64,
    identity: String,
    manifest_sum: u64,
}

impl Receipt {
    fn text(&self) -> String {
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
        (receipt.text() == text).then_some(receipt)
    }
}

impl Store {
    /// The receipt in each slot, and whether anything is there at all.
    fn receipts(&self) -> io::Result<([Option<Receipt>; 2], bool)> {
        let mut held = [None, None];
        let mut any = false;
        for (slot, name) in held.iter_mut().zip(SLOTS) {
            let path = self.root.join(name);
            if !paths::present(&path)? {
                continue;
            }
            any = true;
            *slot = paths::read(&path, 4096)?
                .and_then(|bytes| String::from_utf8(bytes).ok())
                .and_then(|text| Receipt::parse(&text));
        }
        Ok((held, any))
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
        let (held, any) = self.receipts()?;
        let mut newest: Vec<Receipt> = held.into_iter().flatten().collect();
        newest.sort_by_key(|receipt| std::cmp::Reverse(receipt.sequence));
        let mut problem: Option<String> = None;
        for receipt in &newest {
            match self.admitted(receipt) {
                Ok(generation) => {
                    let warning = problem.map(|why| {
                        [
                            "An earlier build is active; the last one is damaged: ",
                            &why,
                        ]
                        .concat()
                    });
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
        let (held, _) = self.receipts()?;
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
        let committed = admitted.and_then(|()| Ok(fs::rename(&staged, &path)?));
        if committed.is_err() && paths::present(&staged)? {
            fs::remove_file(&staged)?;
        }
        committed
    }
}
