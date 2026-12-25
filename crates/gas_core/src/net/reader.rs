//! Reads what the writer packed. Anything it cannot vouch for is refused.

use super::NameTable;
use std::rc::Rc;

pub(super) const MAX_TEXT_BYTES: usize = 1024;
const MOST_GROUPS: u32 = 10;
const NORMAL_STEPS: f32 = 32767.0;
const NORMAL_BIAS: i32 = 32768;

pub struct BitReader<'a> {
    bytes: &'a [u8],
    next: usize,
    scratch: u64,
    scratch_bits: u32,
    names: Option<&'a NameTable>,
    exported: Vec<Rc<str>>,
}

impl<'a> BitReader<'a> {
    pub fn new(bytes: &'a [u8], names: Option<&'a NameTable>) -> Self {
        Self {
            bytes,
            next: 0,
            scratch: 0,
            scratch_bits: 0,
            names,
            exported: Vec::new(),
        }
    }

    /// Whether every byte was read and the padding of the last one is zero.
    pub fn is_exhausted(&self) -> bool {
        self.next == self.bytes.len() && self.scratch == 0
    }

    fn remaining_bits(&self) -> usize {
        (self.bytes.len() - self.next) * 8 + self.scratch_bits as usize
    }

    pub fn bits(&mut self, count: u32) -> Option<u64> {
        if count == 0 || count > 32 {
            return None;
        }
        while self.scratch_bits < count {
            let byte = *self.bytes.get(self.next)?;
            self.scratch |= u64::from(byte) << self.scratch_bits;
            self.next += 1;
            self.scratch_bits += 8;
        }
        let value = self.scratch & ((1 << count) - 1);
        self.scratch >>= count;
        self.scratch_bits -= count;
        Some(value)
    }

    pub fn flag(&mut self) -> Option<bool> {
        Some(self.bits(1)? == 1)
    }

    pub fn word(&mut self) -> Option<u32> {
        u32::try_from(self.bits(32)?).ok()
    }

    pub fn packed(&mut self) -> Option<u64> {
        let mut value = 0_u64;
        for group in 0..MOST_GROUPS {
            let byte = self.bits(8)?;
            let (part, more) = (byte & 0x7F, byte & 0x80 != 0);
            // The tenth group holds one bit of a 64-bit number and ends it.
            if group == MOST_GROUPS - 1 && (more || part > 1) {
                return None;
            }
            value |= part << (group * 7);
            if !more {
                return Some(value);
            }
        }
        None
    }

    pub fn signed(&mut self) -> Option<i64> {
        let pattern = self.packed()?;
        Some((pattern >> 1).cast_signed() ^ -(pattern & 1).cast_signed())
    }

    /// A count no larger than `most`, nor than what is left to read.
    pub fn count(&mut self, most: usize) -> Option<usize> {
        let count = usize::try_from(self.packed()?).ok()?;
        (count <= most && count <= self.remaining_bits()).then_some(count)
    }

    pub fn float32(&mut self) -> Option<f64> {
        let value = f32::from_bits(self.word()?);
        value.is_finite().then_some(f64::from(value))
    }

    pub fn float64(&mut self) -> Option<f64> {
        let low = self.bits(32)?;
        let value = f64::from_bits(low | (self.bits(32)? << 32));
        value.is_finite().then_some(value)
    }

    /// Valid UTF-8 with no zero in it.
    pub fn text(&mut self, most_bytes: usize) -> Option<String> {
        let length = usize::try_from(self.packed()?).ok()?;
        self.align()?;
        // Aligned, so the scratch holds nothing.
        let end = self.next.checked_add(length)?;
        if length > most_bytes {
            return None;
        }
        let raw = self.bytes.get(self.next..end)?;
        self.next = end;
        if raw.contains(&0) {
            return None;
        }
        std::str::from_utf8(raw).ok().map(String::from)
    }

    pub fn name(&mut self) -> Option<Rc<str>> {
        if self.flag()? {
            let position = usize::try_from(self.packed()?).ok()?;
            return self.names?.name_at(position).cloned();
        }
        if self.flag()? {
            let position = usize::try_from(self.packed()?).ok()?;
            return self.exported.get(position).cloned();
        }
        let text = self.text(MAX_TEXT_BYTES)?;
        if text.is_empty() {
            return None;
        }
        let name: Rc<str> = text.into();
        self.exported.push(Rc::clone(&name));
        Some(name)
    }

    pub fn names(&mut self, most: usize) -> Option<Vec<Rc<str>>> {
        let count = self.count(most)?;
        (0..count).map(|_| self.name()).collect()
    }

    /// Skips to the next whole byte; the padding must be zero.
    pub fn align(&mut self) -> Option<()> {
        match self.scratch_bits % 8 {
            0 => Some(()),
            padding => (self.bits(padding)? == 0).then_some(()),
        }
    }

    /// `how_many` components, the rest left at zero.
    pub fn position(&mut self, how_many: usize) -> Option<[f32; 3]> {
        let header = self.bits(7)?;
        let width = u32::try_from(header & 63).ok()?;
        let flagged = header & (1 << 6) != 0;
        let mut read = [0.0_f32; 3];
        for component in read.iter_mut().take(how_many) {
            *component = if width == 0 {
                let whole = if flagged {
                    self.float64()?
                } else {
                    self.float32()?
                };
                // A finite 64-bit float may narrow to an infinity.
                Some(whole as f32).filter(|narrow| narrow.is_finite())?
            } else if width > 31 {
                return None;
            } else {
                let sign = 1_i64 << (width - 1);
                let number = (self.bits(width)?.cast_signed() ^ sign) - sign;
                let scale = if flagged { 100.0 } else { 1.0 };
                (number as f64 / scale) as f32
            };
        }
        Some(read)
    }

    pub fn normal(&mut self, how_many: usize) -> Option<[f32; 3]> {
        let mut read = [0.0_f32; 3];
        for component in read.iter_mut().take(how_many) {
            let delta = i32::try_from(self.bits(16)?).ok()?;
            if delta < 1 {
                return None;
            }
            *component = (delta - NORMAL_BIAS) as f32 / NORMAL_STEPS;
        }
        Some(read)
    }
}
