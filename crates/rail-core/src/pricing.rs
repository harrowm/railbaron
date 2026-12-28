//! What a carrier is paid: distance, market saturation, freshness, the era and the company's
//! tariff. Every term is a pure integer function (plan 3.5).

use crate::defs::{Category, Perish};
use crate::num::{BP, Money, mul_bp};

/// Distance factor per 100 km, in basis points. Freight earns a terminal charge on top of the
/// mileage, dearest to handle for bulk goods, so that short mineral lines pay as they did.
/// People and letters pay full rate only for short journeys and taper after that.
#[must_use]
pub fn distance_bp(distance_m: i64, category: Category) -> i64 {
    let km = distance_m.max(0) / 1_000;
    // Beyond 300 km a further kilometre of freight is worth half.
    let mileage = km.min(300).saturating_add((km - 300).max(0) / 2);
    let effective = match category {
        Category::Raw => mileage.saturating_add(40),
        Category::Intermediate | Category::Finished => mileage.saturating_add(20),
        Category::Passenger | Category::Mail => {
            let near = km.min(80);
            let middle = (km.min(300) - 80).max(0) / 2;
            let far = (km - 300).max(0) / 4;
            near.saturating_add(middle).saturating_add(far).max(20)
        }
    };
    effective.saturating_mul(100)
}

/// Value left in a cargo of a given age.
#[must_use]
pub fn freshness_bp(perish: Option<Perish>, age_ticks: u64) -> i64 {
    let Some(p) = perish else { return BP };
    let late =
        i64::try_from(age_ticks.saturating_sub(u64::from(p.grace_ticks))).unwrap_or(i64::MAX);
    let span = i64::from(p.span_ticks).max(1);
    let lost = (BP - p.floor_bp).saturating_mul(late.min(span)) / span;
    BP - lost
}

/// How much a town still wants a good it has recently received `recent` units of.
#[must_use]
pub fn demand_bp(recent: i64, population: i64) -> i64 {
    let appetite = (population / 250).max(50);
    BP - recent.clamp(0, appetite) * 6_000 / appetite
}

/// General rise in money rates over the life of a scenario.
#[must_use]
pub fn era_bp(year: u16) -> i64 {
    BP + i64::from(year.saturating_sub(1830)) * 30
}

/// Payment for a delivery.
#[must_use]
pub fn payout(units: u32, base_price: Money, factors_bp: [i64; 5]) -> Money {
    factors_bp
        .iter()
        .fold(base_price.saturating_mul(i64::from(units)), |v, &f| {
            mul_bp(v, f)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MILK: Perish = Perish {
        grace_ticks: 100,
        span_ticks: 100,
        floor_bp: 2_000,
    };

    #[test]
    fn bulk_earns_a_terminal_charge_and_passengers_taper() {
        use Category::{Finished, Passenger, Raw};
        assert_eq!(distance_bp(0, Raw), 4_000);
        assert_eq!(distance_bp(-5, Finished), 2_000);
        assert_eq!(distance_bp(100_000, Raw), 14_000);
        assert_eq!(distance_bp(500_000, Raw), 44_000);
        assert_eq!(distance_bp(0, Passenger), 2_000);
        assert_eq!(distance_bp(80_000, Passenger), 8_000);
        assert_eq!(distance_bp(300_000, Passenger), 19_000);
        assert_eq!(distance_bp(500_000, Passenger), 24_000);
    }

    #[test]
    fn perishables_fall_to_a_floor() {
        assert_eq!(freshness_bp(None, 1_000_000), BP);
        assert_eq!(freshness_bp(Some(MILK), 100), BP);
        assert_eq!(freshness_bp(Some(MILK), 150), 6_000);
        assert_eq!(freshness_bp(Some(MILK), u64::MAX), 2_000);
    }

    #[test]
    fn saturated_markets_pay_less() {
        assert_eq!(demand_bp(0, 50_000), BP);
        assert_eq!(demand_bp(100, 50_000), 7_000);
        assert_eq!(demand_bp(10_000, 50_000), 4_000);
    }

    #[test]
    fn payout_multiplies_and_saturates() {
        assert_eq!(payout(10, 100, [BP; 5]), 1_000);
        assert_eq!(payout(10, 100, [20_000, 5_000, BP, BP, 9_000]), 900);
        assert_eq!(era_bp(1830), BP);
        assert_eq!(era_bp(1930), 13_000);
        assert_eq!(payout(u32::MAX, i64::MAX, [BP; 5]), i64::MAX);
    }
}
