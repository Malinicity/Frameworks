//! What makes a saved run repeat its answers: the seed of each request, and a
//! record around the saved tree that names the seed, how many requests were
//! accepted, the mixer and the budget profile they were answered under.

use super::{Profile, mixed};
use core::error::Error;
use core::fmt;
use snapshot::{HEADER, Reader, SnapshotError, Writer};

/// The version of the mixer: it changes when a draw from a seed would.
pub const MIXER: u16 = 1;

/// `STR1`, the kind of a record that repeats.
const KIND: u32 = u32::from_le_bytes(*b"STR1");
const VERSION: u16 = 1;
/// Bytes around the record it holds.
const AROUND: usize = HEADER + 2 + 2 + 4 + 6 * 4 + 8 + 8 + 4;

/// Where the requests of one run stand.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Replay {
    /// The seed the run was admitted with.
    pub seed: u64,
    /// Requests accepted so far.
    pub requests: u64,
}

/// The seed of one request: the seed of its run, the tree, the task and the
/// accepted request ordinal folded in that order, one mix after each.
#[must_use]
pub fn request_seed(seed: u64, tree: u64, task: u64, ordinal: u64) -> u64 {
    [seed, tree, task, ordinal]
        .into_iter()
        .fold(0, |held, value| mixed(held ^ value, 0))
}

/// Why a sealed record was not opened.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SealError {
    Record(SnapshotError),
    /// Written with another mixer, budget profile or record version.
    Incompatible,
}

impl fmt::Display for SealError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(match self {
            Self::Record(_) => "the record is damaged or not valid",
            Self::Incompatible => "the record is of a build that answers differently",
        })
    }
}

impl Error for SealError {}

impl From<SnapshotError> for SealError {
    fn from(error: SnapshotError) -> Self {
        match error {
            SnapshotError::Version => Self::Incompatible,
            other => Self::Record(other),
        }
    }
}

fn costs(profile: Profile) -> [u32; 6] {
    let held = profile.costs;
    [
        held.point,
        held.overlap,
        held.ray,
        held.path,
        held.project,
        held.targets,
    ]
}

/// Put `record` inside what a repeat of its run needs.
pub fn seal(record: &[u8], replay: Replay, profile: Profile) -> Result<Vec<u8>, SealError> {
    let mut out = Writer::new(KIND, VERSION);
    out.u16(MIXER);
    out.u16(profile.slots);
    out.u32(profile.budget);
    for cost in costs(profile) {
        out.u32(cost);
    }
    out.u64(replay.seed);
    out.u64(replay.requests);
    out.bytes(record)?;
    Ok(out.finish()?)
}

/// The run and the record inside, of at most `limit` bytes, when this build
/// answers as the one that wrote it.
pub fn unseal(sealed: &[u8], profile: Profile, limit: usize) -> Result<(Replay, &[u8]), SealError> {
    let mut from = Reader::open(sealed, KIND, VERSION, AROUND.saturating_add(limit))?;
    let same =
        from.u16()? == MIXER && from.u16()? == profile.slots && from.u32()? == profile.budget;
    if !same {
        return Err(SealError::Incompatible);
    }
    for cost in costs(profile) {
        if from.u32()? != cost {
            return Err(SealError::Incompatible);
        }
    }
    let replay = Replay {
        seed: from.u64()?,
        requests: from.u64()?,
    };
    let record = from.bytes(limit)?;
    from.end()?;
    Ok((replay, record))
}
