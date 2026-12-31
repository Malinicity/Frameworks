//! Versioned, checked byte snapshots shared by the gameplay cores.
//!
//! A snapshot is a header (magic, kind, version, length, checksum) followed by
//! the body. The reader checks the header and the size limit before it looks at
//! a single field, so a damaged or hostile record is refused, never half read.
#![forbid(unsafe_code)]

mod names;
pub mod splitmix;

pub use names::{MAX_NAME, Moved, NameError, Names, Resolved};

const MAGIC: [u8; 4] = *b"FWSN";
/// Bytes before the body of a record.
pub const HEADER: usize = 4 + 4 + 2 + 4 + 4;

/// Why a snapshot was refused.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SnapshotError {
    /// Not a snapshot.
    BadMagic,
    /// A snapshot of another core.
    WrongKind,
    /// A version this reader does not know.
    Version,
    /// Larger than the limit the caller gave.
    TooLarge,
    /// The body is shorter than the header says, or a field runs past its end.
    Truncated,
    /// The body does not match its checksum.
    Damaged,
    /// A field holds a value its type cannot have.
    Invalid,
    /// Bytes remain after the last field.
    Trailing,
    /// Written for other content than the one this game has, or by a game that names none.
    Content,
}

fn checksum(body: &[u8]) -> u32 {
    body.iter().fold(0x811c_9dc5_u32, |hash, byte| {
        (hash ^ u32::from(*byte)).wrapping_mul(0x0100_0193)
    })
}

/// Builds a snapshot body field by field.
#[derive(Debug)]
pub struct Writer {
    kind: u32,
    version: u16,
    body: Vec<u8>,
}

impl Writer {
    #[must_use]
    pub fn new(kind: u32, version: u16) -> Self {
        Self {
            kind,
            version,
            body: Vec::new(),
        }
    }

    pub fn u8(&mut self, value: u8) {
        self.body.push(value);
    }

    pub fn u16(&mut self, value: u16) {
        self.body.extend_from_slice(&value.to_le_bytes());
    }

    pub fn u32(&mut self, value: u32) {
        self.body.extend_from_slice(&value.to_le_bytes());
    }

    pub fn u64(&mut self, value: u64) {
        self.body.extend_from_slice(&value.to_le_bytes());
    }

    pub fn i64(&mut self, value: i64) {
        self.body.extend_from_slice(&value.to_le_bytes());
    }

    pub fn bool(&mut self, value: bool) {
        self.u8(u8::from(value));
    }

    /// A run of bytes, with its length.
    pub fn bytes(&mut self, value: &[u8]) -> Result<(), SnapshotError> {
        self.u32(u32::try_from(value.len()).map_err(|_| SnapshotError::TooLarge)?);
        self.body.extend_from_slice(value);
        Ok(())
    }

    /// The finished record, or `TooLarge` when the body does not fit a `u32`.
    pub fn finish(self) -> Result<Vec<u8>, SnapshotError> {
        let length = u32::try_from(self.body.len()).map_err(|_| SnapshotError::TooLarge)?;
        let mut out = Vec::with_capacity(HEADER + self.body.len());
        out.extend_from_slice(&MAGIC);
        out.extend_from_slice(&self.kind.to_le_bytes());
        out.extend_from_slice(&self.version.to_le_bytes());
        out.extend_from_slice(&length.to_le_bytes());
        out.extend_from_slice(&checksum(&self.body).to_le_bytes());
        out.extend_from_slice(&self.body);
        Ok(out)
    }
}

/// Reads the body of a checked snapshot.
#[derive(Debug)]
pub struct Reader<'a> {
    body: &'a [u8],
    at: usize,
    version: u16,
}

impl<'a> Reader<'a> {
    /// Checks the header, the limit and the checksum, then opens the body.
    pub fn open(
        bytes: &'a [u8],
        kind: u32,
        newest: u16,
        limit: usize,
    ) -> Result<Self, SnapshotError> {
        if bytes.len() > limit {
            return Err(SnapshotError::TooLarge);
        }
        let header = bytes.get(..HEADER).ok_or(SnapshotError::Truncated)?;
        if header.get(..4) != Some(&MAGIC[..]) {
            return Err(SnapshotError::BadMagic);
        }
        let number = |from: usize, to: usize| -> Result<&[u8], SnapshotError> {
            header.get(from..to).ok_or(SnapshotError::Truncated)
        };
        let found = u32::from_le_bytes(
            number(4, 8)?
                .try_into()
                .map_err(|_| SnapshotError::Truncated)?,
        );
        let version = u16::from_le_bytes(
            number(8, 10)?
                .try_into()
                .map_err(|_| SnapshotError::Truncated)?,
        );
        let length = u32::from_le_bytes(
            number(10, 14)?
                .try_into()
                .map_err(|_| SnapshotError::Truncated)?,
        );
        let wanted = u32::from_le_bytes(
            number(14, 18)?
                .try_into()
                .map_err(|_| SnapshotError::Truncated)?,
        );
        if found != kind {
            return Err(SnapshotError::WrongKind);
        }
        if version == 0 || version > newest {
            return Err(SnapshotError::Version);
        }
        let length = usize::try_from(length).map_err(|_| SnapshotError::TooLarge)?;
        let body = bytes
            .get(HEADER..)
            .filter(|rest| rest.len() == length)
            .ok_or(SnapshotError::Truncated)?;
        if checksum(body) != wanted {
            return Err(SnapshotError::Damaged);
        }
        Ok(Self {
            body,
            at: 0,
            version,
        })
    }

    /// The version the record was written with.
    #[must_use]
    pub fn version(&self) -> u16 {
        self.version
    }

    fn take(&mut self, count: usize) -> Result<&'a [u8], SnapshotError> {
        let end = self.at.checked_add(count).ok_or(SnapshotError::Truncated)?;
        let found = self
            .body
            .get(self.at..end)
            .ok_or(SnapshotError::Truncated)?;
        self.at = end;
        Ok(found)
    }

    pub fn u8(&mut self) -> Result<u8, SnapshotError> {
        self.take(1)?
            .first()
            .copied()
            .ok_or(SnapshotError::Truncated)
    }

    pub fn u16(&mut self) -> Result<u16, SnapshotError> {
        Ok(u16::from_le_bytes(
            self.take(2)?
                .try_into()
                .map_err(|_| SnapshotError::Truncated)?,
        ))
    }

    pub fn u32(&mut self) -> Result<u32, SnapshotError> {
        Ok(u32::from_le_bytes(
            self.take(4)?
                .try_into()
                .map_err(|_| SnapshotError::Truncated)?,
        ))
    }

    pub fn u64(&mut self) -> Result<u64, SnapshotError> {
        Ok(u64::from_le_bytes(
            self.take(8)?
                .try_into()
                .map_err(|_| SnapshotError::Truncated)?,
        ))
    }

    pub fn i64(&mut self) -> Result<i64, SnapshotError> {
        Ok(i64::from_le_bytes(
            self.take(8)?
                .try_into()
                .map_err(|_| SnapshotError::Truncated)?,
        ))
    }

    pub fn bool(&mut self) -> Result<bool, SnapshotError> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(SnapshotError::Invalid),
        }
    }

    /// A run of bytes written by `bytes`, at most `limit` long.
    pub fn bytes(&mut self, limit: usize) -> Result<&'a [u8], SnapshotError> {
        let length = usize::try_from(self.u32()?).map_err(|_| SnapshotError::TooLarge)?;
        if length > limit {
            return Err(SnapshotError::TooLarge);
        }
        self.take(length)
    }

    /// Fails unless every byte was read.
    pub fn end(self) -> Result<(), SnapshotError> {
        if self.at == self.body.len() {
            Ok(())
        } else {
            Err(SnapshotError::Trailing)
        }
    }
}
