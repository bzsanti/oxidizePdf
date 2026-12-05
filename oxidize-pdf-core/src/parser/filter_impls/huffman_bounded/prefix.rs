//! Fixed storage for the full 255-bit Annex B prefix-length field.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Prefix([u8; 32]);

impl Prefix {
    pub const fn small(value: u32) -> Self {
        let mut bytes = [0; 32];
        let tail = value.to_be_bytes();
        bytes[28] = tail[0];
        bytes[29] = tail[1];
        bytes[30] = tail[2];
        bytes[31] = tail[3];
        Self(bytes)
    }

    pub fn append(&mut self, bit: u8) {
        let mut carry = bit;
        for byte in self.0.iter_mut().rev() {
            let next = *byte >> 7;
            *byte = (*byte << 1) | carry;
            carry = next;
        }
    }

    pub fn increment(&mut self) {
        for byte in self.0.iter_mut().rev() {
            let (next, carry) = byte.overflowing_add(1);
            *byte = next;
            if !carry {
                return;
            }
        }
    }

    pub fn fits(&self, bits: u8) -> bool {
        let unused = 256 - usize::from(bits);
        self.0[..unused / 8].iter().all(|byte| *byte == 0)
            && (unused % 8 == 0 || self.0[unused / 8] >> (8 - unused % 8) == 0)
    }
}
