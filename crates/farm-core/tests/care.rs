//! Pflege: Upgrades, Ausmisten, Düngen.

use farm_core::{apply, ActionError, Catalog, Command, Event, GameState};

const LAYOUT: usize = 1;

fn catalog() -> Catalog {
    Catalog::embedded().unwrap()
}

fn rich() -> GameState {
    let mut s = GameState::new(LAYOUT, 1_000_000_00);
    s.xp_centi = 100_000_00;
    s
}

fn spot(c: &Catalog, w: usize, h: usize) -> (u8, u8) {
    let l = &c.garden_layouts()[LAYOUT];
    for y in 0..22 - h {
        for x in 0..22 - w {
            if (0..h).all(|dy| (0..w).all(|dx| l.is_buildable(x + dx, y + dy))) {
                return (x as u8, y as u8);
            }
        }
    }
    panic!("keine Fläche {w}x{h}");
}

fn run(s: &GameState, c: &Catalog, now: u64, cmd: Command) -> (GameState, Vec<Event>) {
    apply(s, c, now, &cmd).unwrap_or_else(|e| panic!("{cmd:?} bei t={now}: {e}"))
}

fn plant(s: &GameState, c: &Catalog, item: &str, w: usize) -> (GameState, u8, u8) {
    let (x, y) = spot(c, w, w);
    let (s, _) = run(s, c, 0, Command::Plant { item: item.into(), x, y });
    (s, x, y)
}

// ---------- Upgrades ----------

#[test]
fn upgrade_replaces_the_object_and_costs_the_next_stage() {
    let c = catalog();
    let (s, x, y) = plant(&rich(), &c, "apple", 1);
    let coins = s.coins;
    let (s, events) = run(&s, &c, 100, Command::Upgrade { x, y });
    assert_eq!(s.garden.plots[0].item, "apple_1");
    assert_eq!(coins - s.coins, 960_00, "Stufe 1 kostet 4x");
    assert!(matches!(&events[0], Event::Upgraded { from, to } if from == "apple" && to == "apple_1"));
    assert_eq!(s.garden.plots[0].planted_at, 0, "Wachstum läuft weiter");
}

#[test]
fn the_end_of_an_upgrade_chain_cannot_be_upgraded_further() {
    let c = catalog();
    let (s, x, y) = plant(&rich(), &c, "apple", 1);
    let (s, _) = run(&s, &c, 0, Command::Upgrade { x, y });
    let (s, _) = run(&s, &c, 0, Command::Upgrade { x, y });
    assert_eq!(s.garden.plots[0].item, "apple_2");
    assert_eq!(apply(&s, &c, 0, &Command::Upgrade { x, y }).unwrap_err(), ActionError::NoUpgrade);

    let (s, x, y) = plant(&rich(), &c, "wheat", 1);
    assert_eq!(apply(&s, &c, 0, &Command::Upgrade { x, y }).unwrap_err(), ActionError::NoUpgrade);
    assert_eq!(apply(&s, &c, 0, &Command::Upgrade { x: 0, y: 0 }).unwrap_err(), ActionError::NothingThere);
}

#[test]
fn stable_upgrades_cost_coins_and_keep_the_stable_in_place() {
    let c = catalog();
    let (s, x, y) = plant(&rich(), &c, "chicken_upgrade_0", 2);
    let coins = s.coins;
    let (s, _) = run(&s, &c, 0, Command::Upgrade { x, y });
    assert_eq!(s.garden.plots[0].item, "chicken_upgrade_1");
    assert_eq!(coins - s.coins, 720_00);
}

#[test]
fn upgrades_are_checked_for_money() {
    let c = catalog();
    let (mut s, x, y) = plant(&rich(), &c, "apple", 1);
    s.coins = 500_00;
    assert_eq!(apply(&s, &c, 0, &Command::Upgrade { x, y }).unwrap_err(), ActionError::NotEnoughCoins);
}

// ---------- Düngen ----------

#[test]
fn fertilizer_shortens_growth_by_five_percent() {
    let c = catalog();
    let (mut s, x, y) = plant(&rich(), &c, "wheat", 1);
    s.inventory.insert("dung".into(), 3);
    let (s, events) = run(&s, &c, 0, Command::Fertilize { x, y });
    assert_eq!(s.inventory.get("dung"), Some(&2));
    assert!(matches!(events[0], Event::Fertilized { .. }));
    assert_eq!(apply(&s, &c, 569, &Command::Harvest { x, y }).unwrap_err(), ActionError::NotReady);
    assert!(apply(&s, &c, 570, &Command::Harvest { x, y }).is_ok(), "600 s x 0,95 = 570 s");
}

#[test]
fn fertilizing_is_validated() {
    let c = catalog();
    let (s, x, y) = plant(&rich(), &c, "wheat", 1);
    assert_eq!(apply(&s, &c, 0, &Command::Fertilize { x, y }).unwrap_err(), ActionError::NoDung);
    let mut s = s;
    s.inventory.insert("dung".into(), 5);
    assert_eq!(apply(&s, &c, 600, &Command::Fertilize { x, y }).unwrap_err(), ActionError::AlreadyReady);
    let (s, _) = run(&s, &c, 0, Command::Fertilize { x, y });
    assert_eq!(apply(&s, &c, 1, &Command::Fertilize { x, y }).unwrap_err(), ActionError::AlreadyFertilized);

    let (mut d, dx, dy) = plant(&rich(), &c, "fountain", 1);
    d.inventory.insert("dung".into(), 1);
    assert_eq!(apply(&d, &c, 0, &Command::Fertilize { x: dx, y: dy }).unwrap_err(), ActionError::NotFertilizable);
}

#[test]
fn a_regrowing_tree_needs_fresh_fertilizer_each_round() {
    let c = catalog();
    let (mut s, x, y) = plant(&rich(), &c, "apple", 1);
    s.inventory.insert("dung".into(), 2);
    let (s, _) = run(&s, &c, 0, Command::Fertilize { x, y });
    let (s, _) = run(&s, &c, 41_040, Command::Harvest { x, y }); // 43200 x 0,95
    assert!(!s.garden.plots[0].fertilized);
}

// ---------- Ausmisten ----------

#[test]
fn harvesting_a_stable_leaves_manure_that_gives_dung() {
    let c = catalog();
    let (mut s, x, y) = plant(&rich(), &c, "chicken_upgrade_0", 2);
    s.feed.insert("chicken".into(), 1);
    let (s, _) = run(&s, &c, 0, Command::Feed { x, y });
    assert!(!s.garden.plots[0].dirty);
    let (s, _) = run(&s, &c, 5_400, Command::Harvest { x, y });
    assert!(s.garden.plots[0].dirty);

    let (s, events) = run(&s, &c, 5_400, Command::Clean { x, y });
    assert_eq!(s.inventory.get("dung"), Some(&1), "Huhn: 1 Dünger");
    assert!(!s.garden.plots[0].dirty);
    assert!(matches!(&events[0], Event::Cleaned { dung: 1, .. }));
    assert_eq!(apply(&s, &c, 5_400, &Command::Clean { x, y }).unwrap_err(), ActionError::AlreadyClean);
}

#[test]
fn only_stables_can_be_cleaned() {
    let c = catalog();
    let (s, x, y) = plant(&rich(), &c, "wheat", 1);
    assert_eq!(apply(&s, &c, 0, &Command::Clean { x, y }).unwrap_err(), ActionError::NotAStable);
}

#[test]
fn old_saves_without_care_fields_still_load() {
    let old = r#"{"coins":1,"xp_centi":0,"inventory":{},"garden":{"layout":1,"plots":[{"item":"wheat","x":3,"y":4,"planted_at":7}]}}"#;
    let s: GameState = serde_json::from_str(old).unwrap();
    assert!(!s.garden.plots[0].dirty && !s.garden.plots[0].fertilized);
}
