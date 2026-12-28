//! Determinism oracle: hashes that must be identical on every platform CI runs on. A change here
//! means a rule changed; regenerate deliberately with `UPDATE_GOLDEN=1` and say why in the commit.

use rail_core::num::{Hasher, Rng};

#[test]
fn generator_and_hasher_match_across_platforms() {
    let mut rng = Rng::new(7);
    let mut h = Hasher::default();
    for _ in 0..1_000 {
        h.write_u64(rng.next_u64());
    }
    assert_eq!(h.finish(), 17_156_409_707_848_382_083, "golden value");
}
