//! FNV-1a, 64 bits: a fixed, dependency-free digest for identities and for
//! catching accidental damage. It is no defence against a deliberate forger.

pub struct Fnv(u64);

impl Default for Fnv {
    fn default() -> Self {
        Self::new()
    }
}

impl Fnv {
    pub fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 ^= u64::from(*byte);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
    }

    /// One field of a longer text: the bytes and a terminator, so that two
    /// fields cannot run into each other.
    pub fn field(&mut self, bytes: &[u8]) {
        self.feed(bytes);
        self.feed(&[0]);
    }

    /// One binary field: its length, then its bytes.
    pub fn blob(&mut self, bytes: &[u8]) {
        self.feed(&(bytes.len() as u64).to_le_bytes());
        self.feed(bytes);
    }

    pub fn number(&mut self, value: u128) {
        self.feed(&value.to_le_bytes());
    }

    pub fn finish(&self) -> u64 {
        self.0
    }
}
