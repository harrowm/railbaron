//! What a carrier is paid: distance, market saturation, freshness, the era and the company's
//! tariff. Every term is a pure integer function (plan 3.5).

use crate::defs::{Category, Perish, Regions};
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

/// How many units of a good a town of this size soaks up before its price is at the bottom: a
/// bigger town, and a commoner want, soak up more.
#[must_use]
pub fn appetite(population: i64, share_bp: i64) -> i64 {
    mul_bp(population / 250, share_bp).max(5)
}

/// How much a town still wants a good it has recently received `recent` units of.
#[must_use]
pub fn demand_bp(recent: i64, appetite: i64) -> i64 {
    let appetite = appetite.max(1);
    BP - recent.clamp(0, appetite) * 6_000 / appetite
}

/// What passengers will pay on a train which also hauls goods: slow, dirty and shunted about.
#[must_use]
pub fn mixed_bp(category: Category, hauls_goods: bool) -> i64 {
    if hauls_goods && category == Category::Passenger {
        7_500
    } else {
        BP
    }
}

/// The premium for a quick journey, or the discount for a slow one, on passengers and mail. The
/// speed is of the straight line between the stations over the time aboard; what counts as quick
/// rises from 20 km/h in 1830 to 80 km/h in 1960.
#[must_use]
pub fn speed_bp(category: Category, distance_m: i64, minutes: u64, year: u16) -> i64 {
    if !matches!(category, Category::Passenger | Category::Mail) || minutes == 0 {
        return BP;
    }
    // Hundredths of a kilometre an hour.
    let speed = distance_m.max(0).saturating_mul(6) / i64::try_from(minutes).unwrap_or(i64::MAX);
    let usual = 2_000 + i64::from(year.saturating_sub(1830)) * 6_000 / 130;
    (BP + 4_000 * (speed - usual) / usual).clamp(7_000, 14_000)
}

/// General rise in money rates over the life of a scenario.
#[must_use]
pub fn era_bp(year: u16) -> i64 {
    BP + i64::from(year.saturating_sub(1830)) * 30
}

/// What a passenger will pay, by the year, for want of another way to travel: a premium while the
/// railway has no rival, falling as motor cars and buses take to the roads. America took to the
/// car some years before Britain. Goods are not affected.
#[must_use]
pub fn travel_bp(category: Category, year: u16, region: Regions) -> i64 {
    const CURVE: [(u16, i64); 7] = [
        (1830, 14_000),
        (1870, 12_500),
        (1900, 11_000),
        (1920, 9_000),
        (1935, 7_000),
        (1950, 5_500),
        (1960, 4_500),
    ];
    if category != Category::Passenger {
        return BP;
    }
    let year = if region == Regions::USA {
        year.saturating_add(8)
    } else {
        year
    };
    let mut last = CURVE[0];
    for point in CURVE {
        if year <= point.0 {
            let span = i64::from(point.0 - last.0).max(1);
            let into = i64::from(year.saturating_sub(last.0));
            return last.1 + (point.1 - last.1) * into / span;
        }
        last = point;
    }
    last.1
}

/// The share of a full load that shippers and travellers will send at a given tariff. Above the
/// standard rate more and more of them go by road or canal instead, faster than the rate rises,
/// so that a train of dear fares runs part empty and earns less than a full one.
#[must_use]
pub fn willing_bp(tariff_bp: i64) -> i64 {
    (BP - (tariff_bp - BP).max(0).saturating_mul(16) / 10).clamp(0, BP)
}

/// Demand factor for a delivery of which a works took `fed` units at the full rate and a town
/// took `sold` at its own.
#[must_use]
pub fn blended_bp(fed: u32, sold: u32, town_bp: i64) -> i64 {
    let units = i64::from(fed) + i64::from(sold);
    if units == 0 {
        return BP;
    }
    (i64::from(fed) * BP + i64::from(sold) * town_bp) / units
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
    fn fares_fall_as_the_motor_car_arrives() {
        use Category::{Passenger, Raw};
        let fare = |year| travel_bp(Passenger, year, Regions::ENGLAND);
        assert_eq!(fare(1830), 14_000);
        assert_eq!(fare(1850), 13_250);
        assert_eq!(fare(1960), 4_500);
        assert_eq!(fare(2000), 4_500);
        assert_eq!(fare(1700), 14_000);
        assert!((1830..1960).all(|y| fare(y + 1) <= fare(y)));
        assert!(travel_bp(Passenger, 1925, Regions::USA) < fare(1925));
        assert_eq!(travel_bp(Raw, 1960, Regions::ENGLAND), BP);
    }

    #[test]
    fn a_dear_tariff_earns_less_than_the_standard_one() {
        assert_eq!(willing_bp(5_000), BP);
        assert_eq!(willing_bp(BP), BP);
        assert_eq!(willing_bp(15_000), 2_000);
        assert!((101..=150).all(|pc| mul_bp(pc * 100, willing_bp(pc * 100)) < BP));
    }

    #[test]
    fn only_the_towns_share_is_discounted() {
        assert_eq!(blended_bp(0, 0, 4_000), BP);
        assert_eq!(blended_bp(0, 10, 4_000), 4_000);
        assert_eq!(blended_bp(10, 0, 4_000), BP);
        assert_eq!(blended_bp(30, 10, 4_000), 8_500);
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
        assert_eq!(demand_bp(0, 200), BP);
        assert_eq!(demand_bp(100, 200), 7_000);
        assert_eq!(appetite(240_000, 6_000), 576);
        assert_eq!(appetite(1_000, 6_000), 5);
        assert_eq!(mixed_bp(Category::Passenger, true), 7_500);
        assert_eq!(mixed_bp(Category::Mail, true), BP);
        // 20 km in an hour is the usual thing in 1830; twice that earns the full premium.
        assert_eq!(speed_bp(Category::Passenger, 20_000, 60, 1830), BP);
        assert_eq!(speed_bp(Category::Mail, 40_000, 60, 1830), 14_000);
        assert_eq!(speed_bp(Category::Passenger, 2_000, 60, 1830), 7_000);
        assert_eq!(speed_bp(Category::Raw, 2_000, 60, 1830), BP);
        assert_eq!(demand_bp(10_000, 200), 4_000);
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
