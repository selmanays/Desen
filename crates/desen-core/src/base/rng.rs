//! SplitMix64 and the `uid()` text (spec 07 §14.5, 05 §15.7).
//!
//! The launch seed is the only source of randomness; each running package
//! owns one generator and draws from it in action and mount order.

/// The SplitMix64 generator. All arithmetic is modulo 2^64.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    /// A generator whose first state is `seed`.
    pub fn new(seed: u64) -> Self {
        SplitMix64 { state: seed }
    }

    /// The current state; a generator rebuilt from it continues the stream.
    pub fn state(&self) -> u64 {
        self.state
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// The next `uid()` value: the next output as 16 lowercase,
    /// zero-padded hexadecimal digits.
    pub fn next_uid(&mut self) -> String {
        uid_text(self.next_u64())
    }
}

/// `value` as 16 lowercase, zero-padded hexadecimal digits.
pub fn uid_text(value: u64) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(16);
    for shift in (0..16).rev() {
        let nibble = (value >> (shift * 4)) & 0xf;
        out.push(char::from(DIGITS[nibble as usize]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn published_reference_outputs() {
        // The reference sequence of Vigna's splitmix64.c for seed 1234567.
        let mut rng = SplitMix64::new(1234567);
        let outputs: Vec<u64> = (0..5).map(|_| rng.next_u64()).collect();
        assert_eq!(
            outputs,
            [
                6457827717110365317,
                3203168211198807973,
                9817491932198370423,
                4593380528125082431,
                16408922859458223821
            ]
        );
    }

    #[test]
    fn uid_is_sixteen_lowercase_hex_digits() {
        let mut rng = SplitMix64::new(0);
        assert_eq!(rng.next_uid(), "e220a8397b1dcdaf");
        assert_eq!(rng.next_uid(), "6e789e6aa1b965f4");
        assert_eq!(rng.next_uid(), "06c45d188009454f");
        let mut wrapping = SplitMix64::new(u64::MAX);
        assert_eq!(wrapping.next_uid(), "e4d971771b652c20");
        assert_eq!(uid_text(0), "0000000000000000");
        assert_eq!(uid_text(u64::MAX), "ffffffffffffffff");
        assert_eq!(uid_text(0xab), "00000000000000ab");
    }

    #[test]
    fn state_resumes_the_stream() {
        let mut a = SplitMix64::new(42);
        a.next_u64();
        let mut b = SplitMix64::new(a.state());
        assert_eq!(a.next_u64(), b.next_u64());
    }
}
