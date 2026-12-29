//! The whole window, drawn without a screen and driven by a mouse which is not there.

// Test helpers may unwrap; clippy only exempts `#[test]` bodies by itself.
#![allow(clippy::unwrap_used)]

use eframe::egui::{self, Event, PointerButton, Pos2, pos2};
use rail_gui::tools::{Building, Step, Tool};
use rail_gui::view::{self, Thing};
use rail_gui::{Dialog, Session, Window};

fn window() -> (egui::Context, Window) {
    let session = Session::new("england", "level", 1).unwrap();
    (egui::Context::default(), Window::new(session))
}

fn frame(ctx: &egui::Context, window: &mut Window, events: Vec<Event>) {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            Pos2::ZERO,
            egui::vec2(1280.0, 820.0),
        )),
        events,
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| window.draw(ui));
    // Nothing is painted, so say the textures were taken.
    output.textures_delta.clear();
}

fn town(window: &Window, name: &str) -> (usize, (f32, f32)) {
    let cities = &window.session.app.game().world().cities;
    let i = cities.iter().position(|c| c.name == name).unwrap();
    (i, view::middle_of(cities[i].tx, cities[i].ty))
}

#[test]
fn every_form_draws_and_the_clock_of_a_new_game_starts() {
    let (ctx, mut w) = window();
    frame(&ctx, &mut w, vec![]);
    w.open_service(Some("London".into()));
    frame(&ctx, &mut w, vec![]);
    for dialog in [
        Dialog::Sure("sell 1".into()),
        Dialog::Save("x.sav".into()),
        Dialog::Load {
            file: String::new(),
            found: vec!["a.sav".into()],
        },
        Dialog::Money {
            amount: 100,
            tariff: 100,
        },
        Dialog::NewGame {
            country: "usa",
            level: "steep",
            seed: 2,
        },
    ] {
        w.dialog = Some(dialog);
        frame(&ctx, &mut w, vec![]);
        assert!(w.dialog.is_some());
    }
    assert!(w.session.new_game("usa", "steep", 2));
    frame(&ctx, &mut w, vec![]);
    assert!(!w.session.new_game("mars", "steep", 2));
    assert_eq!(w.session.games, 1);
}

#[test]
fn a_quoted_price_asks_and_escape_declines() {
    let (ctx, mut w) = window();
    w.run("service London Birmingham passengers 4");
    assert!(matches!(w.dialog, Some(Dialog::Quote(_))));
    frame(&ctx, &mut w, vec![]);
    let escape = Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    frame(&ctx, &mut w, vec![escape]);
    assert!(w.dialog.is_none() && !w.session.app.awaiting());
    assert!(w.session.app.game().world().trains.is_empty());
}

#[test]
fn a_line_that_cannot_be_built_says_so_in_front_of_the_player() {
    let (ctx, mut w) = window();
    // The first long line takes nearly the whole opening purse.
    w.run("line London Glasgow");
    w.run("yes");
    w.dialog = None;
    w.run("line London Edinburgh");
    assert!(
        matches!(&w.dialog, Some(Dialog::Notice(t)) if t.contains("Borrow")),
        "{:?}",
        w.dialog
    );
    frame(&ctx, &mut w, vec![]);
    w.dialog = None;
    w.run("enlarge s9");
    assert!(matches!(w.dialog, Some(Dialog::Notice(_))));
    w.dialog = None;
    w.run("money");
    assert!(w.dialog.is_none());
}

#[test]
fn clicking_two_towns_with_the_line_tool_quotes_a_line() {
    let (ctx, mut w) = window();
    frame(&ctx, &mut w, vec![]);
    let spot = |w: &Window, name: &str| {
        let (x, y) = w.screen_of(town(w, name).1);
        pos2(x, y)
    };
    w.take_up(Tool::Line);
    // The tool's prompt takes a row, which moves the map down.
    frame(&ctx, &mut w, vec![]);
    frame(&ctx, &mut w, vec![]);
    // Both towns are in the opening view.
    for name in ["Manchester", "Liverpool"] {
        let at = spot(&w, name);
        let button = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&ctx, &mut w, vec![Event::PointerMoved(at)]);
        frame(&ctx, &mut w, vec![button(true)]);
        frame(&ctx, &mut w, vec![button(false)]);
    }
    assert!(w.building.is_none(), "{:?}", w.session.history);
    assert_eq!(w.session.history, ["line Manchester Liverpool"]);
    assert!(matches!(w.dialog, Some(Dialog::Quote(_))));
    w.run("yes");
    assert!(
        w.session
            .app
            .game()
            .world()
            .stations
            .iter()
            .any(|s| s.owner == 0)
    );
}

#[test]
fn each_tool_ends_as_the_command_that_would_be_typed() {
    let (_, mut w) = window();
    w.session.command("service London Birmingham passengers 4");
    w.session.command("yes");
    let game = w.session.app.game();
    let london = town(&w, "London").0;
    let mine = Some(Thing::Station(0));
    let other = Some(Thing::Station(1));
    let run = |tool: Tool, clicks: &[Option<Thing>]| {
        let mut building = Building::new(tool);
        assert!(building.prompt().contains("Click"));
        let mut last = Step::More;
        for &thing in clicks {
            last = building.click(game, thing, (3.5, 4.5));
        }
        last
    };
    let command = |text: &str| Step::Run(text.to_string());
    let two = [mine, other];
    assert_eq!(run(Tool::Signal, &[None]), command("signal 3 4"));
    assert_eq!(run(Tool::Siding, &[None]), command("siding 3 4"));
    assert_eq!(run(Tool::Enlarge, &[mine]), command("enlarge s0"));
    assert_eq!(run(Tool::Double, &two), command("double s0 s1"));
    assert_eq!(run(Tool::OneWay, &two), command("oneway s0 s1"));
    assert_eq!(
        run(
            Tool::Relay {
                rail: "steel".into()
            },
            &two
        ),
        command("relay steel s0 s1")
    );
    assert_eq!(
        run(Tool::DemolishLine, &two),
        command("demolish line s0 s1")
    );
    assert_eq!(
        run(Tool::DemolishStation, &[mine]),
        command("demolish station s0")
    );
    assert_eq!(
        run(
            Tool::Station {
                size: "halt".into()
            },
            &[Some(Thing::City(london))]
        ),
        command("station London halt")
    );
    let service = Tool::Service {
        load: vec![("Iron ore".into(), 3)],
    };
    let manchester = town(&w, "Manchester").0;
    assert_eq!(
        run(
            service,
            &[Some(Thing::City(manchester)), Some(Thing::City(london))]
        ),
        command("service Manchester London \"Iron ore\" 3")
    );
    assert!(matches!(run(Tool::Enlarge, &[None]), Step::Wrong(_)));
    assert!(matches!(run(Tool::Line, &[None]), Step::Wrong(_)));
    assert!(matches!(run(Tool::Line, &[mine, mine]), Step::Wrong(_)));
    assert!(Tool::DemolishLine.destroys() && !Tool::Line.destroys());
}

#[test]
fn every_separate_window_draws_with_something_in_it() {
    let (ctx, mut w) = window();
    for line in [
        "service London Birmingham passengers 4",
        "yes",
        "ideas",
        "month",
    ] {
        w.session.command(line);
    }
    for name in ["rivals", "ideas", "trains", "money", "engines"] {
        assert!(w.panes.open(name));
    }
    assert!(!w.panes.open("cellar"));
    frame(&ctx, &mut w, vec![]);
    frame(&ctx, &mut w, vec![]);
    let ideas = w.session.app.idea_list();
    assert!(!ideas.is_empty() && !ideas[0].3, "{ideas:?}");
    w.run("idea 1");
    frame(&ctx, &mut w, vec![]);
    assert!(w.panes.rivals && w.panes.engines);
    w.show_train(1);
    frame(&ctx, &mut w, vec![]);
    assert!(w.session.app.accounts_text().contains("tariff"));
    assert!(w.session.app.engines_text().contains("Engines on sale"));
}

#[test]
fn towns_and_works_say_what_they_take_and_make() {
    let (ctx, mut w) = window();
    let app = &w.session.app;
    let london = town(&w, "London").0;
    let buys = app.town_buys(london);
    assert!(
        buys.iter()
            .any(|r| r.goods == "Coal" && r.pay > 0 && r.percent == 100)
    );
    assert!(buys.windows(2).all(|p| p[0].pay >= p[1].pay));
    assert!(
        app.town_sends(london)
            .iter()
            .any(|s| s.0 == "Passengers" && s.1 > 100)
    );
    // A small town wants less, and fewer kinds of thing, than a great one.
    let cardiff = app.town_buys(town(&w, "Cardiff").0);
    assert!(cardiff.len() < buys.len());
    assert!(!cardiff.iter().any(|r| r.goods == "Machinery"));
    let few = cardiff
        .iter()
        .find(|r| r.goods == "Passengers")
        .map(|r| r.daily);
    let many = buys
        .iter()
        .find(|r| r.goods == "Passengers")
        .map(|r| r.daily);
    assert!(few < many);
    let manchester = town(&w, "Manchester").0;
    assert!(app.goods_nearby(manchester).iter().any(|g| g.0 == "Cloth"));
    assert!(
        app.needs_nearby(manchester)
            .iter()
            .any(|g| g.0.goods == "Cotton")
    );
    let works = app.game().world().industries.len();
    assert!((0..works).all(|i| !app.works_makes(i).is_empty()));
    assert!((0..works).any(|i| !app.works_needs(i).is_empty()));
    assert!(app.format_rate(455).ends_with("4.55"));
    // Resting the mouse on a town draws its box.
    frame(&ctx, &mut w, vec![]);
    let (x, y) = w.screen_of(town(&w, "Manchester").1);
    for _ in 0..3 {
        frame(&ctx, &mut w, vec![Event::PointerMoved(pos2(x, y))]);
    }
    assert!(w.panes.open("key"));
    frame(&ctx, &mut w, vec![]);
}

#[test]
fn every_kind_of_goods_has_a_sign() {
    for country in ["england", "usa"] {
        let s = Session::new(country, "level", 1).unwrap();
        for r in &s.app.game().defs().resources {
            assert!(rail_gui::icons::GOODS.contains(&r.name), "{}", r.name);
        }
    }
}

#[test]
fn an_idea_beyond_the_purse_pops_up_too() {
    let (_, mut w) = window();
    w.run("line London Glasgow");
    w.run("yes");
    w.dialog = None;
    w.run("ideas");
    let dear = w
        .session
        .app
        .idea_list()
        .iter()
        .find(|i| i.1.contains("new line"))
        .map(|i| i.0)
        .unwrap();
    w.run(&format!("idea {dear}"));
    assert!(
        matches!(&w.dialog, Some(Dialog::Notice(t)) if t.contains("Borrow")),
        "{:?}",
        w.dialog
    );
}

#[test]
fn a_refused_command_typed_in_the_window_pops_up_and_stays() {
    let (ctx, mut w) = window();
    frame(&ctx, &mut w, vec![]);
    frame(&ctx, &mut w, vec![]);
    let enter = Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    frame(&ctx, &mut w, vec![Event::Text("enlarge s9".into())]);
    frame(&ctx, &mut w, vec![enter]);
    for _ in 0..3 {
        frame(&ctx, &mut w, vec![]);
    }
    assert_eq!(w.session.history, ["enlarge s9"]);
    assert!(
        matches!(w.dialog, Some(Dialog::Notice(_))),
        "{:?}",
        w.dialog
    );
}

#[test]
fn the_wagon_form_changes_a_train() {
    let (ctx, mut w) = window();
    w.run("service London Birmingham passengers 4");
    w.run("yes");
    w.open_wagons(1);
    assert!(
        matches!(&w.dialog, Some(Dialog::Wagons { train: 1, load }) if load == &[("Passengers".into(), 4)])
    );
    frame(&ctx, &mut w, vec![]);
    w.open_service(None);
    frame(&ctx, &mut w, vec![]);
    let mixed = [("Passengers".to_string(), 3), ("Mail".to_string(), 1)];
    assert_eq!(rail_gui::tools::load_words(&mixed), "Passengers:3,Mail:1");
    w.dialog = None;
    w.run(&format!("couple 1 {}", rail_gui::tools::load_list(&mixed)));
    assert!(w.dialog.is_none(), "{:?}", w.dialog);
    assert_eq!(
        w.session.app.train_load(1),
        [("Passengers", 3), ("Mail", 1)]
    );
}
