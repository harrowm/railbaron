//! Traction and resistance: what an engine can pull, up which grade and how fast (plan 3.7).
//! Integers throughout: speed in mm/s, force in newtons, mass in kg, grade in basis points.

use crate::num::{SUBSTEP_S, mul_bp};

/// Everything that decides a train's motion on one stretch of line.
#[derive(Clone, Copy, Debug)]
pub struct Drive {
    /// Whole train with load.
    pub mass_kg: i64,
    /// Starting tractive effort.
    pub te_n: i64,
    /// Sustained power.
    pub power_w: i64,
    /// Number of wagons, for air drag.
    pub wagons: i64,
    /// Grade in the direction of travel, positive uphill.
    pub grade_bp: i64,
    /// Rolling resistance in newtons per tonne.
    pub roll_n_per_t: i64,
    /// Air drag per wagon at 1 m/s, times 100.
    pub air_x100: i64,
    /// Fastest allowed here.
    pub limit_mms: i64,
}

impl Drive {
    /// Pull available at a speed.
    #[must_use]
    pub fn tractive_n(&self, v_mms: i64) -> i64 {
        // Below 1 m/s the engine is limited by adhesion and cylinders, not by boiler power.
        self.te_n
            .min(self.power_w.saturating_mul(1_000) / v_mms.max(1_000))
    }

    /// Forces holding the train back at a speed (negative when the grade drives it on).
    #[must_use]
    pub fn resistance_n(&self, v_mms: i64) -> i64 {
        let rolling = self.roll_n_per_t.saturating_mul(self.mass_kg) / 1_000;
        let air = i128::from(self.air_x100) * i128::from(self.wagons) * i128::from(v_mms).pow(2)
            / 100_000_000;
        let grade = self
            .mass_kg
            .saturating_mul(981)
            .saturating_mul(self.grade_bp)
            / 1_000_000;
        rolling
            .saturating_add(i64::try_from(air).unwrap_or(i64::MAX))
            .saturating_add(grade)
    }

    /// Speed after one sub-step, and the pull the engine used during it.
    #[must_use]
    pub fn step(&self, v_mms: i64) -> (i64, i64) {
        let pull = self.tractive_n(v_mms);
        let drag = self.resistance_n(v_mms);
        let accel = pull.saturating_sub(drag).saturating_mul(1_000) / self.mass_kg.max(1);
        let next = v_mms.saturating_add(accel.saturating_mul(SUBSTEP_S));
        if next >= self.limit_mms {
            // Holding the limit only needs enough pull to match the resistance.
            (self.limit_mms.max(0), drag.clamp(0, pull))
        } else {
            (next.max(0), pull)
        }
    }

    /// True if the train cannot be started here.
    #[must_use]
    pub fn stalls(&self) -> bool {
        self.tractive_n(0) <= self.resistance_n(0)
    }

    /// Speed the train settles at from a standing start.
    #[must_use]
    pub fn balancing_speed(&self) -> i64 {
        let mut v = 0;
        for _ in 0..600 {
            v = self.step(v).0;
        }
        v
    }

    /// The same drive with resistances scaled by upgrades.
    #[must_use]
    pub fn scaled(mut self, power_bp: i64, roll_bp: i64, drag_bp: i64) -> Self {
        self.power_w = mul_bp(self.power_w, power_bp);
        self.roll_n_per_t = mul_bp(self.roll_n_per_t, roll_bp);
        self.air_x100 = mul_bp(self.air_x100, drag_bp);
        self
    }
}
