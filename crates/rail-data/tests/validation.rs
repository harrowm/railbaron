//! M6: both scenarios are complete, consistent and buildable.

// Test helpers may unwrap; clippy only exempts `#[test]` bodies by itself.
#![allow(clippy::unwrap_used)]

use rail_core::defs::{Category, ScenarioDef};
use rail_core::num::TICKS_PER_DAY;
use rail_core::world::Game;
use rail_data::{SCENARIOS, definitions_for, new_game, scenario};

fn both() -> [ScenarioDef; 2] {
    SCENARIOS.map(|n| scenario(n).unwrap())
}

#[test]
fn definitions_are_consistent() {
    for sc in both() {
        assert_eq!(
            definitions_for(&sc).validate(),
            Vec::<String>::new(),
            "{}",
            sc.name
        );
    }
    assert!(scenario("narnia").is_none() && new_game("narnia", 1).is_none());
}

#[test]
fn every_place_is_on_the_map_dry_and_of_a_known_kind() {
    for sc in both() {
        let d = definitions_for(&sc);
        let dry = |x: i32, y: i32| {
            x >= 0
                && y >= 0
                && x < sc.width
                && y < sc.height
                && !sc.water[(y * sc.width + x) as usize]
        };
        for c in &sc.cities {
            assert!(dry(c.x, c.y) && c.pop > 0, "{}", c.name);
        }
        for i in &sc.industries {
            assert!(dry(i.x, i.y), "{}", i.name);
            assert!(usize::from(i.kind) < d.industries.len(), "{}", i.name);
        }
        let land = sc.water.iter().filter(|w| !**w).count() * 100 / sc.water.len();
        assert!((25..90).contains(&land), "{} is {land}% land", sc.name);
    }
}

#[test]
fn every_input_has_a_producer_in_time_and_every_good_a_buyer() {
    for sc in both() {
        let d = definitions_for(&sc);
        let placed: Vec<_> = sc
            .industries
            .iter()
            .map(|i| &d.industries[usize::from(i.kind)])
            .collect();
        for user in &placed {
            for &(r, _) in &user.inputs {
                let made = placed
                    .iter()
                    .any(|p| p.intro_year <= user.intro_year && p.outputs.iter().any(|o| o.0 == r));
                assert!(
                    made,
                    "{}: nothing makes {} for {}",
                    sc.name,
                    d.resources[usize::from(r)].name,
                    user.name
                );
            }
        }
        for maker in &placed {
            for &(r, _) in &maker.outputs {
                let res = &d.resources[usize::from(r)];
                let used = placed.iter().any(|p| p.inputs.iter().any(|i| i.0 == r));
                assert!(
                    used || res.city_demand,
                    "{}: no buyer for {}",
                    sc.name,
                    res.name
                );
                assert!(res.regions.overlaps(sc.region), "{}", res.name);
            }
        }
    }
}

#[test]
fn an_engine_is_on_sale_every_year_and_people_travel() {
    for name in SCENARIOS {
        let sc = scenario(name).unwrap();
        let d = definitions_for(&sc);
        for year in sc.start_year..=sc.end_year {
            let on_sale = d.locos.iter().any(|l| {
                l.regions.overlaps(sc.region) && l.intro_year <= year && year <= l.retire_year
            });
            assert!(on_sale, "{name} {year}");
        }
        assert!(
            d.resources
                .iter()
                .any(|r| r.category == Category::Passenger)
        );
    }
}

/// A line can be laid from the principal city to every town and works.
#[test]
fn every_place_can_be_reached_by_rail() {
    for name in SCENARIOS {
        let sc = scenario(name).unwrap();
        let g = new_game(name, 1).unwrap();
        let hub = (sc.cities[0].x, sc.cities[0].y);
        let places = sc.cities[1..]
            .iter()
            .map(|c| (c.name, (c.x, c.y)))
            .chain(sc.industries.iter().map(|i| (i.name, (i.x, i.y))));
        let failures: Vec<String> = places
            .filter_map(|(n, to)| unbuildable(&g, hub, to).map(|why| format!("{n}: {why}")))
            .collect();
        assert!(failures.is_empty(), "{name}: {failures:#?}");
    }
}

fn unbuildable(g: &Game, from: (i32, i32), to: (i32, i32)) -> Option<String> {
    if from == to {
        return None;
    }
    let Some(route) = g.plan_route(from, to) else {
        return Some("no route".into());
    };
    route.windows(2).find_map(|leg| {
        let e = g.estimate_track(leg[0], leg[1], 0).err()?;
        Some(format!("{e:?} between {:?} and {:?}", leg[0], leg[1]))
    })
}

#[test]
fn both_scenarios_run_and_produce() {
    for name in SCENARIOS {
        let mut g = new_game(name, 1).unwrap();
        for _ in 0..3 * TICKS_PER_DAY {
            g.tick();
        }
        assert!(
            g.world()
                .industries
                .iter()
                .any(|i| i.output.iter().sum::<u32>() > 0)
        );
    }
}

#[test]
fn harder_levels_give_the_player_less_and_the_rivals_more_pace() {
    for place in rail_data::SCENARIOS {
        let mut last = None;
        for level in rail_data::LEVELS {
            let sc = rail_data::scenario(&format!("{place}@{}", level.name())).unwrap();
            let (player, rival) = (&sc.companies[0], &sc.companies[1]);
            assert_eq!(rival.handicap.income_bp, 10_000, "rivals get no favours");
            if let Some((cash, income, cost, think)) = last {
                assert!(player.cash < cash);
                assert!(player.handicap.income_bp < income);
                assert!(player.handicap.cost_bp > cost);
                assert!(rival.handicap.think_days < think);
            }
            last = Some((
                player.cash,
                player.handicap.income_bp,
                player.handicap.cost_bp,
                rival.handicap.think_days,
            ));
        }
    }
    assert!(rail_data::scenario("england@impossible").is_none());
}
