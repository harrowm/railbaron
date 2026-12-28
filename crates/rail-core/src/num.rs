//! Fixed-point arithmetic, time constants, the deterministic random generator and the state hasher.
//!
//! The engine uses integers only, so a game replays bit for bit on every platform. Scales:
//! money is pence/cents, mass is kg, length is millimetres on a segment and metres on the map,
//! speed is mm/s, force is newtons, power is watts, grades and multipliers are basis points
//! (10 000 = 1.0, or 100 % for a grade).

/// Money in pence (England) or cents (USA).
pub type Money = i64;

/// Basis points in one unit.
pub const BP: i64 = 10_000;
/// One tick is one game minute.
pub const TICKS_PER_DAY: u64 = 1_440;
/// Calendar years have 365 days; leap days are ignored.
pub const DAYS_PER_YEAR: u64 = 365;
/// Ticks in a year.
pub const TICKS_PER_YEAR: u64 = TICKS_PER_DAY * DAYS_PER_YEAR;
/// Physics sub-steps per tick.
pub const SUBSTEPS: i64 = 6;
/// Seconds per physics sub-step (so `SUBSTEPS * SUBSTEP_S` is one tick, 60 s).
pub const SUBSTEP_S: i64 = 10;

/// `v * bp / 10_000`, computed without overflow and rounded toward zero.
#[must_use]
pub fn mul_bp(v: i64, bp: i64) -> i64 {
    let r = i128::from(v) * i128::from(bp) / i128::from(BP);
    i64::try_from(r).unwrap_or(if r < 0 { i64::MIN } else { i64::MAX })
}

/// Integer square root (floor). Returns 0 for non-positive input.
#[must_use]
pub fn isqrt(n: i64) -> i64 {
    if n <= 0 {
        return 0;
    }
    let mut x = n;
    let mut y = x / 2 + x % 2;
    while y < x {
        x = y;
        y = (x + n / x) / 2;
    }
    x
}

/// Splitmix64: a small, fast, well-mixed generator. Every subsystem forks its own stream.
#[derive(Clone, Debug)]
pub struct Rng {
    state: u64,
}

impl Rng {
    /// Creates a generator from a seed.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Next 64 random bits.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A value in `0..n` (0 when `n` is 0).
    pub fn below(&mut self, n: u64) -> u64 {
        if n == 0 { 0 } else { self.next_u64() % n }
    }

    /// A new, independent generator derived from this one and a tag.
    pub fn fork(&mut self, tag: u64) -> Self {
        Self::new(self.next_u64() ^ tag.wrapping_mul(0xD6E8_FEB8_6659_FD93))
    }
}

/// FNV-1a 64-bit hasher used for the state hash.
#[derive(Clone, Debug)]
pub struct Hasher(u64);

impl Default for Hasher {
    fn default() -> Self {
        Self(0xCBF2_9CE4_8422_2325)
    }
}

impl Hasher {
    /// Mixes in 64 bits.
    pub fn write_u64(&mut self, v: u64) {
        for b in v.to_le_bytes() {
            self.0 ^= u64::from(b);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01B3);
        }
    }

    /// Mixes in a signed value.
    pub fn write_i64(&mut self, v: i64) {
        self.write_u64(v as u64);
    }

    /// The hash so far.
    #[must_use]
    pub const fn finish(&self) -> u64 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mul_bp_basic_and_negative() {
        assert_eq!(mul_bp(200, 5_000), 100);
        assert_eq!(mul_bp(-200, 5_000), -100);
        assert_eq!(mul_bp(7, 10_000), 7);
        assert_eq!(mul_bp(0, 12_345), 0);
    }

    #[test]
    fn mul_bp_does_not_overflow() {
        assert_eq!(mul_bp(i64::MAX, 10_000), i64::MAX);
        assert_eq!(mul_bp(i64::MAX, 20_000), i64::MAX);
        assert_eq!(mul_bp(i64::MIN, 20_000), i64::MIN);
    }

    #[test]
    fn isqrt_matches_definition() {
        for n in 0..5_000i64 {
            let r = isqrt(n);
            assert!(r * r <= n && (r + 1) * (r + 1) > n, "n={n} r={r}");
        }
        assert_eq!(isqrt(-5), 0);
        assert_eq!(isqrt(1 << 62), 1 << 31);
    }

    #[test]
    fn rng_is_reproducible_and_forks_differ() {
        let mut a = Rng::new(42);
        let mut b = Rng::new(42);
        for _ in 0..100 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
        let mut c = Rng::new(1);
        let mut f1 = c.fork(1);
        let mut f2 = c.fork(1);
        assert_ne!(f1.next_u64(), f2.next_u64());
        assert_eq!(Rng::new(1).below(0), 0);
        assert!(Rng::new(1).below(10) < 10);
    }

    #[test]
    fn rng_golden_value() {
        // Pins the generator: changing it would change every saved game and golden hash.
        assert_eq!(Rng::new(0).next_u64(), 0xE220_A839_7B1D_CDAF);
    }

    #[test]
    fn hasher_is_order_sensitive() {
        let mut a = Hasher::default();
        a.write_u64(1);
        a.write_u64(2);
        let mut b = Hasher::default();
        b.write_u64(2);
        b.write_u64(1);
        assert_ne!(a.finish(), b.finish());
        let mut c = Hasher::default();
        c.write_i64(-1);
        let mut d = Hasher::default();
        d.write_u64(u64::MAX);
        assert_eq!(c.finish(), d.finish());
    }

    #[test]
    fn time_constants() {
        assert_eq!(TICKS_PER_YEAR, 525_600);
        assert_eq!(SUBSTEPS * SUBSTEP_S, 60);
    }
}
