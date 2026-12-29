//! M8 smoke test: a whole session typed at the prompt, in both countries.

// Test helpers may unwrap; clippy only exempts `#[test]` bodies by itself.
#![allow(clippy::unwrap_used)]

use rail_app::App;

fn ask(app: &mut App, line: &str) -> String {
    let out = app.execute(line);
    assert!(!out.starts_with("unknown command"), "{line}: {out}");
    out
}

#[test]
fn a_first_passenger_service_earns_money() {
    let mut app = App::new("england", 1, false).unwrap();
    assert!(app.welcome().contains("@ town"));
    assert!(ask(&mut app, "ideas").contains("new line"));
    let quote = ask(&mut app, "service London Birmingham passengers 4");
    assert!(quote.contains("Type `yes`"), "{quote}");
    assert!(ask(&mut app, "yes").contains("Train 1 is in service"));
    let month = ask(&mut app, "month");
    assert!(month.contains("Passengers"), "{month}");
    let year = ask(&mut app, "year");
    assert!(app.game().world().trains[&1].earned > 0, "{year}");
    assert!(ask(&mut app, "trains").contains("London"));
    assert!(ask(&mut app, "stations").contains("Birmingham"));
    assert!(ask(&mut app, "money").contains("tariff 100%"));
    assert!(ask(&mut app, "rivals").contains("Stephenson"));
    assert!(ask(&mut app, "info London").contains("station s"));
}

#[test]
fn every_command_answers_sensibly() {
    let mut app = App::new("england", 1, true).unwrap();
    for line in [
        "help",
        "map",
        "map London",
        "pan n",
        "pan s",
        "pan e",
        "pan w",
        "places",
        "places coal",
        "locos",
        "trains",
        "stations",
        "borrow 1000",
        "repay 1000",
        "tariff 90",
        "day",
        "week",
        "run 2",
        "",
    ] {
        ask(&mut app, line);
    }
    assert!(ask(&mut app, "line \"Wigan Pits\" Manchester").contains("km of new line"));
    let built = ask(&mut app, "yes");
    let second = built.split(" and ").nth(1).unwrap();
    let there = second.split(['(', ')']).nth(1).unwrap().to_string();
    let bought = ask(&mut app, "buy wigan 0 2 coal");
    // Rivals have already taken some train numbers.
    let train: u32 = bought.split_whitespace().nth(1).unwrap().parse().unwrap();
    let ordered = ask(&mut app, &format!("orders {train} wigan {there} full"));
    assert!(ordered.contains("Orders given"), "{bought} / {ordered}");
    ask(&mut app, "enlarge wigan");
    ask(&mut app, "siding 29 48");
    ask(&mut app, "signal 0 0");
    ask(&mut app, &format!("fit {train} 0"));
    ask(&mut app, "week");
    assert!(ask(&mut app, &format!("sell {train}")).contains("Sold"));
    for bad in [
        "yes",
        "buy x",
        "orders",
        "sell ten",
        "map Atlantis",
        "info",
        "pan up",
        "line London London",
        "service London",
        "borrow 999999999999",
        "tariff 1",
        "run -1",
        "load /nonexistent",
    ] {
        let out = app.execute(bad);
        assert!(!out.is_empty(), "{bad}");
    }
    assert!(app.execute("frobnicate").starts_with("unknown command"));
    assert!(app.execute("map lon").contains("could be"));
    assert_eq!(app.watch_request("watch 2"), Some((2, 24)));
    assert_eq!(app.watch_request("map"), None);
    assert!(app.watch_frame(1, 12).contains("@ town"));
    ask(&mut app, "quit");
    assert!(app.finished());
}

#[test]
fn a_game_can_be_saved_and_loaded() {
    let file = std::env::temp_dir().join(format!("railbaron-test-{}.sav", std::process::id()));
    let file = file.to_str().unwrap();
    let mut app = App::new("usa", 4, false).unwrap();
    ask(&mut app, "service \"New York\" Philadelphia passengers");
    ask(&mut app, "yes");
    ask(&mut app, "run 40");
    let hash = app.game().state_hash();
    assert!(ask(&mut app, &format!("save \"{file}\"")).starts_with("Saved"));
    let mut other = App::new("england", 1, false).unwrap();
    assert!(ask(&mut other, &format!("load \"{file}\"")).starts_with("Loaded"));
    assert_eq!(other.game().state_hash(), hash);
    std::fs::remove_file(file).unwrap();
}

#[test]
fn track_can_be_relaid_and_pulled_up() {
    let mut app = App::new("england", 1, false).unwrap();
    assert!(ask(&mut app, "line \"Wigan Pits\" Manchester wooden").contains("km of new line"));
    ask(&mut app, "yes");
    let relaid = ask(&mut app, "relay iron wigan manchester");
    assert!(relaid.contains("relaid"), "{relaid}");
    assert!(ask(&mut app, "relay iron").contains("already"));
    assert!(ask(&mut app, "station Sheffield halt").contains("open"));
    assert!(ask(&mut app, "demolish station sheffield").contains("gone"));
    let up = ask(&mut app, "demolish line wigan manchester");
    assert!(up.contains("pulled up"), "{up}");
    ask(&mut app, "demolish station wigan");
    for bad in [
        "demolish",
        "relay paper",
        "station",
        "demolish station nowhere",
    ] {
        assert!(!app.execute(bad).is_empty());
    }
    ask(&mut app, "map");
}

#[test]
fn a_line_can_be_doubled_and_signalled() {
    let mut app = App::new("england", 1, false).unwrap();
    ask(&mut app, "line \"Wigan Pits\" Manchester");
    ask(&mut app, "yes");
    assert!(ask(&mut app, "oneway wigan manchester").contains("only one track"));
    let doubled = ask(&mut app, "double wigan manchester");
    assert!(doubled.contains("doubled"), "{doubled}");
    assert!(ask(&mut app, "double wigan manchester").contains("already"));
    let set = ask(&mut app, "oneway wigan manchester");
    assert!(set.contains("one direction"), "{set}");
    let laid = ask(&mut app, "track 30 60 33 60");
    assert!(laid.contains("km laid"), "{laid}");
    for bad in [
        "double",
        "track 1",
        "track 30 60 33 60",
        "track 0 0 0 0 paper",
    ] {
        assert!(!app.execute(bad).is_empty());
    }
    ask(&mut app, "map");
}

#[test]
fn a_journal_records_the_game_as_it_is_played() {
    let file = std::env::temp_dir().join(format!("railbaron-log-{}.sav", std::process::id()));
    let mut app = App::new("england", 1, false).unwrap();
    app.keep_journal(file.clone()).unwrap();
    ask(&mut app, "line \"Wigan Pits\" Manchester");
    ask(&mut app, "yes");
    ask(&mut app, "run 40");
    let body = std::fs::read_to_string(&file).unwrap();
    assert!(body.contains(" 0 station "), "the player's commands");
    assert!(body.contains(" 1 station "), "and the rivals'");
    let mut other = App::new("england", 1, false).unwrap();
    ask(&mut other, &format!("load \"{}\"", file.display()));
    assert_eq!(other.game().state_hash(), app.game().state_hash());
    std::fs::remove_file(file).unwrap();
}

#[test]
fn the_clock_runs_while_the_player_thinks_at_harder_levels() {
    use std::time::Duration;
    let second = Duration::from_secs(1);
    let tick = |app: &App| app.game().world().tick;

    let mut easy = App::new("england@level", 1, false).unwrap();
    assert!(easy.pass_time(second * 60).is_none());
    assert_eq!(tick(&easy), 0, "the clock is stopped on Level");

    let mut rising = App::new("england", 1, false).unwrap();
    let tenth = Duration::from_millis(100);
    assert!(rising.pass_time(tenth).is_none());
    assert_eq!(
        tick(&rising),
        144,
        "a tenth of a day in a tenth of a second"
    );
    let news = rising.pass_time(second * 3).unwrap();
    assert!(news.contains("3 day(s) pass"), "{news}");
    let before = tick(&rising);
    assert!(rising.run_clock(tenth, second));
    assert_eq!(tick(&rising), before + 144);
    let status = rising.status_line(true);
    assert!(
        status.contains("day") && status.chars().count() < 80,
        "{status}"
    );
    assert!(
        !rising.run_clock(second, second * 100_000),
        "left alone too long"
    );
    assert!(rising.status_line(false).contains("stopped"));
    ask(&mut rising, "pause");
    assert!(rising.pass_time(second * 60).is_none());
    assert_eq!(rising.day_millis(), None);
    ask(&mut rising, "resume");
    assert_eq!(rising.day_millis(), Some(1_000));
    ask(&mut rising, "speed 5");
    assert_eq!((rising.day_millis(), rising.speed()), (Some(200), 5));
    assert!(ask(&mut rising, "speed 99").contains("from 1 to 10"));

    let mut expert = App::new("england@summit", 1, false).unwrap();
    assert!(ask(&mut expert, "pause").contains("does not stop"));
    expert.pass_time(second * 100_000);
    assert_eq!(
        tick(&expert),
        90 * 1_440,
        "walking away costs a season at most"
    );
}

#[test]
fn ideas_are_numbered_and_taken_without_a_further_yes() {
    let mut app = App::new("england@level", 1, false).unwrap();
    assert!(app.execute("idea 1").contains("no such idea"));
    let before = app.game().state_hash();
    let list = ask(&mut app, "ideas");
    assert!(
        list.contains("  1. ") && list.contains("idea <number>"),
        "{list}"
    );
    assert!(list.contains("over 5 years"), "{list}");
    assert!(ask(&mut app, "test 1").contains("Tried for"));
    assert_eq!(app.game().state_hash(), before, "trials leave no trace");
    let done = ask(&mut app, "idea 1");
    assert!(done.contains("in service"), "{done}");
    assert!(ask(&mut app, "ides 1").contains("done already"));
    for bad in ["idea 0", "idea 999", "idea x"] {
        assert!(!app.execute(bad).is_empty());
    }

    // Two more trains on one single line soon get in each other's way.
    let train = app.game().world().trains.iter().find(|t| t.1.owner == 0);
    let (_, train) = train.unwrap();
    let ends: Vec<u32> = train.orders.iter().map(|o| o.station).collect();
    for _ in 0..2 {
        ask(&mut app, &format!("buy s{} 0 2 passengers", ends[0]));
        let id = app.game().world().next_train - 1;
        ask(&mut app, &format!("orders {id} s{} s{}", ends[0], ends[1]));
        ask(&mut app, "run 3");
    }
    ask(&mut app, "run 300");
    let list = ask(&mut app, "ideas");
    ask(&mut app, "map");
    let lines: Vec<&str> = list.lines().collect();
    let jam = lines
        .iter()
        .find(|l| l.contains("siding near") || l.contains("second track near"))
        .unwrap();
    let number = jam.split('.').next().unwrap().trim();
    let fixed = ask(&mut app, &format!("idea {number}"));
    assert!(fixed.contains("laid"), "{fixed}");
}

#[test]
fn a_dear_tariff_is_warned_of() {
    let mut app = App::new("england@level", 1, false).unwrap();
    assert!(ask(&mut app, "tariff 130").contains("only 52%"));
    assert_eq!(ask(&mut app, "tariff 90"), "Rates posted.");
}

#[test]
fn an_unknown_scenario_is_refused() {
    assert!(App::new("mars", 1, false).is_none());
}

#[test]
fn trains_can_be_mixed_and_remade() {
    let mut app = App::new("england@level", 1, false).unwrap();
    let quote = ask(&mut app, "service London Birmingham passengers:3,mail:1");
    assert!(quote.contains("3 x") && quote.contains("1 x"), "{quote}");
    assert!(
        !quote.contains("quarter less"),
        "mail vans do not count: {quote}"
    );
    ask(&mut app, "yes");
    assert_eq!(app.train_load(1), [("Passengers", 3), ("Mail", 1)]);
    let cash = app.game().world().companies[0].cash;
    let mixed = ask(&mut app, "couple 1 passengers:2,coal:2");
    assert!(mixed.contains("quarter less"), "{mixed}");
    assert_ne!(app.game().world().companies[0].cash, cash);
    assert_eq!(app.game().world().trains[&1].wagons.len(), 4);
    assert!(app.about_train(1).contains("2 x"));
    assert!(ask(&mut app, "couple 1 passengers:40").contains("Refused"));
    assert!(ask(&mut app, "couple 1 cheese:1").contains("cheese"));
    assert!(ask(&mut app, "couple 9 coal:1").contains("Refused"));
    let month = ask(&mut app, "month");
    assert!(month.contains("Passengers"), "{month}");
    // The new make-up is in the save, and replays.
    let dir = std::env::temp_dir().join("railbaron-mixed.sav");
    ask(&mut app, &format!("save {}", dir.display()));
    let hash = app.game().state_hash();
    let mut again = App::new("england@level", 1, false).unwrap();
    assert!(ask(&mut again, &format!("load {}", dir.display())).contains("Loaded"));
    assert_eq!(again.game().state_hash(), hash);
}

#[test]
fn idle_line_counts_only_at_its_sale_value() {
    let mut app = App::new("england@level", 1, false).unwrap();
    let start = app.game().net_worth(0);
    ask(&mut app, "line London Birmingham");
    ask(&mut app, "yes");
    let spent = start - app.game().net_worth(0);
    let cash = app.game().world().companies[0].cash;
    // Nothing runs on it yet, so most of what was paid has gone from the score.
    assert!(
        spent > 0 && spent > (start - cash) / 2,
        "{spent} of {}",
        start - cash
    );
    let idle = app.game().net_worth(0);
    let stations: Vec<u32> = (0u32..)
        .zip(&app.game().world().stations)
        .filter(|(_, s)| s.owner == 0)
        .map(|(id, _)| id)
        .collect();
    ask(&mut app, &format!("buy s{} 0 1 coal", stations[0]));
    ask(
        &mut app,
        &format!("orders 1 s{} s{}", stations[0], stations[1]),
    );
    assert!(app.game().net_worth(0) > idle);
}

#[test]
fn the_game_is_judged_once_on_the_appointed_day() {
    let mut app = App::new("england@level", 1, false).unwrap();
    assert_eq!(app.judged_in(), 1960);
    assert!(ask(&mut app, "rivals").contains("Standings so far"));
    app.judge_in(1831);
    // Asked for two years, time stops on the day itself.
    ask(&mut app, "run 730");
    assert_eq!(app.game().world().tick, rail_core::num::TICKS_PER_YEAR);
    let verdict = app.take_announcement().unwrap();
    assert!(verdict.contains("You have been beaten") || verdict.contains("You have won"));
    assert!(
        verdict.contains("1. ") && verdict.contains("3. "),
        "{verdict}"
    );
    assert!(app.take_announcement().is_none());
    assert!(ask(&mut app, "rivals").contains("Final standings"));
    // Play may go on, but there is no second judgement.
    ask(&mut app, "month");
    assert!(app.game().world().tick > rail_core::num::TICKS_PER_YEAR);
    assert!(app.take_announcement().is_none());
}
