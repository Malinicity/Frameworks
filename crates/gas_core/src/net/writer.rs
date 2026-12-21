//! Packs values into bits, the lowest bit first.

use super::NameTable;
use super::reader::MAX_TEXT_BYTES;

pub const MAX_BYTES: usize = 1 << 16;
const POSITION_SCALE: f64 = 100.0;
const MOST_WORTH_SCALING: f64 = 8_388_608.0;
const MOST_AFTER_SCALING: f64 = 1_073_741_824.0;
const NORMAL_STEPS: f64 = 32767.0;
const NORMAL_BIAS: i64 = 32768;

/// Every write says whether it could be done; a packet with one refused write
/// is not sent.
pub struct BitWriter<'a> {
    bytes: Vec<u8>,
    scratch: u64,
    scratch_bits: u32,
    names: Option<&'a NameTable>,
    exported: Vec<Box<str>>,
    used_shared_names: bool,
}

impl<'a> BitWriter<'a> {
    pub fn new(names: Option<&'a NameTable>) -> Self {
        Self {
            bytes: Vec::new(),
            scratch: 0,
            scratch_bits: 0,
            names,
            exported: Vec::new(),
            used_shared_names: false,
        }
    }

    /// Whether any name went as a number of the shared table.
    pub fn used_shared_names(&self) -> bool {
        self.used_shared_names
    }

    /// The low `count` bits of `value`, at most 32 at a time.
    pub fn bits(&mut self, value: u64, count: u32) -> Option<()> {
        if count == 0 || count > 32 {
            return None;
        }
        self.scratch |= (value & ((1 << count) - 1)) << self.scratch_bits;
        self.scratch_bits += count;
        while self.scratch_bits >= 8 {
            if self.bytes.len() >= MAX_BYTES {
                return None;
            }
            self.bytes.push(self.scratch.to_le_bytes()[0]);
            self.scratch >>= 8;
            self.scratch_bits -= 8;
        }
        Some(())
    }

    pub fn flag(&mut self, value: bool) -> Option<()> {
        self.bits(u64::from(value), 1)
    }

    pub fn word(&mut self, value: u32) -> Option<()> {
        self.bits(u64::from(value), 32)
    }

    /// Seven bits a byte, the top bit saying that more follow.
    pub fn packed(&mut self, value: u64) -> Option<()> {
        let mut rest = value;
        loop {
            let group = rest & 0x7F;
            rest >>= 7;
            if rest == 0 {
                return self.bits(group, 8);
            }
            self.bits(group | 0x80, 8)?;
        }
    }

    /// Zigzag, so that small negative numbers stay short.
    pub fn signed(&mut self, value: i64) -> Option<()> {
        self.packed(((value << 1) ^ (value >> 63)).cast_unsigned())
    }

    pub fn count(&mut self, count: usize, most: usize) -> Option<()> {
        if count > most {
            return None;
        }
        self.packed(u64::try_from(count).ok()?)
    }

    pub fn float32(&mut self, value: f64) -> Option<()> {
        let narrow = value as f32;
        if !narrow.is_finite() {
            return None;
        }
        self.word(narrow.to_bits())
    }

    pub fn float64(&mut self, value: f64) -> Option<()> {
        if !value.is_finite() {
            return None;
        }
        let bits = value.to_bits();
        self.bits(bits, 32)?;
        self.bits(bits >> 32, 32)
    }

    /// The length, then the bytes from the next whole one.
    pub fn text(&mut self, text: &str) -> Option<()> {
        self.packed(u64::try_from(text.len()).ok()?)?;
        self.align()?;
        if self.bytes.len() + text.len() > MAX_BYTES {
            return None;
        }
        self.bytes.extend_from_slice(text.as_bytes());
        Some(())
    }

    /// A number of the shared table, a number of a name already in this
    /// packet, or the name itself.
    pub fn name(&mut self, name: &str) -> Option<()> {
        if name.is_empty() {
            return None;
        }
        if let Some(position) = self.names.and_then(|names| names.index_of(name)) {
            self.flag(true)?;
            self.used_shared_names = true;
            return self.packed(u64::try_from(position).ok()?);
        }
        self.flag(false)?;
        if let Some(position) = self.exported.iter().position(|held| **held == *name) {
            self.flag(true)?;
            return self.packed(u64::try_from(position).ok()?);
        }
        self.flag(false)?;
        if name.len() > MAX_TEXT_BYTES {
            return None;
        }
        self.exported.push(name.into());
        self.text(name)
    }

    pub fn names<S: AsRef<str>>(&mut self, listed: &[S], most: usize) -> Option<()> {
        self.count(listed.len(), most)?;
        listed.iter().try_for_each(|name| self.name(name.as_ref()))
    }

    /// Zeros up to the next whole byte.
    pub fn align(&mut self) -> Option<()> {
        match self.scratch_bits {
            0 => Some(()),
            used => self.bits(0, 8 - used),
        }
    }

    pub fn finish(mut self) -> Option<Vec<u8>> {
        self.align()?;
        Some(self.bytes)
    }

    /// A position in as few bits as its largest component needs: hundredths
    /// as whole numbers, or floats when they do not fit.
    pub fn position(&mut self, components: &[f32]) -> Option<()> {
        let mut largest = 0.0_f64;
        let mut smallest = f64::INFINITY;
        for component in components.iter().map(|&component| f64::from(component)) {
            if !component.is_finite() {
                return None;
            }
            largest = largest.max((component * POSITION_SCALE).abs());
            smallest = smallest.min(component.abs());
        }
        if largest >= MOST_AFTER_SCALING {
            self.bits(0, 7)?;
            return components
                .iter()
                .try_for_each(|&component| self.float32(f64::from(component)));
        }
        let scaled = smallest < MOST_WORTH_SCALING;
        let whole = |component: f32| {
            let value = f64::from(component) * if scaled { POSITION_SCALE } else { 1.0 };
            (value + value.signum() * 0.5) as i64
        };
        let width = components
            .iter()
            .map(|&component| width_of(whole(component)))
            .fold(1, u32::max);
        self.bits(u64::from(width) | if scaled { 1 << 6 } else { 0 }, 7)?;
        components
            .iter()
            .try_for_each(|&component| self.bits(whole(component).cast_unsigned(), width))
    }

    /// A direction in sixteen bits a component.
    pub fn normal(&mut self, components: &[f32]) -> Option<()> {
        for &component in components {
            if !component.is_finite() {
                return None;
            }
            let delta = (NORMAL_STEPS * f64::from(component) + 0.5).floor() as i64 + NORMAL_BIAS;
            self.bits(delta.clamp(1, 65535).cast_unsigned(), 16)?;
        }
        Some(())
    }
}

/// The bits a whole number needs, with its sign.
fn width_of(number: i64) -> u32 {
    64 - (number ^ (number >> 63)).leading_zeros() + 1
}
