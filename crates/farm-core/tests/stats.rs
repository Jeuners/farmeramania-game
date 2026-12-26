//! Statistik: wird zentral in `apply` aus den Ereignissen und der Münzdifferenz mitgeführt.

use farm_core::{apply, Catalog, Command, Event, GameState, Stats};

const LAYOUT: usize = 1;

fn catalog() -> Catalog {
    Catalog::embedded().unwrap()
}

fn rich() -> GameState {
    let mut s = GameState::new(LAYOUT, 1_000_000_00);
    s.xp_centi = 100_000_00;
    s
}

fn run(s: &GameState, c: &Catalog, now: u64, cmd: Command) -> (GameState, Vec<Event>) {
    apply(s, c, now, &cmd).unwrap_or_else(|e| panic!("{cmd:?} bei t={now}: {e}"))
}

fn free_tile(c: &Catalog) -> (u8, u8) {
    let l = &c.garden_layouts()[LAYOUT];
    (0..22usize)
        .flat_map(|y| (0..22usize).map(move |x| (x, y)))
        .find(|&(x, y)| l.is_buildable(x, y) && l.zone(x, y) == 1)
        .map(|(x, y)| (x as u8, y as u8))
        .unwrap()
}

#[test]
fn a_new_game_has_empty_statistics() {
    assert_eq!(GameState::new_game().stats, Stats::default());
}

#[test]
fn planting_counts_the_planting_and_the_coins_spent() {
    let c = catalog();
    let (x, y) = free_tile(&c);
    let (s, _) = run(&rich(), &c, 0, Command::Plant { item: "wheat".into(), x, y });
    assert_eq!(s.stats.planted, 1, "der mit angelegte Acker zählt nicht als Pflanzung");
    let field = c.item(farm_core::FIELD_ID).unwrap().price_centi();
    assert_eq!(s.stats.coins_spent_centi, c.item("wheat").unwrap().price_centi() + field);
    assert_eq!(s.stats.coins_earned_centi, 0);
}

#[test]
fn harvesting_counts_the_yield_per_ware_and_the_xp() {
    let c = catalog();
    let (x, y) = free_tile(&c);
    let (s, _) = run(&rich(), &c, 0, Command::Plant { item: "wheat".into(), x, y });
    let xp_before = s.xp_centi;
    let (s, _) = run(&s, &c, 600, Command::Harvest { x, y });
    assert_eq!(s.stats.harvested.get("wheat"), Some(&2));
    assert_eq!(s.stats.xp_centi_gained, s.xp_centi - xp_before);
}

#[test]
fn selling_counts_quantity_and_earnings() {
    let c = catalog();
    let mut s = rich();
    s.inventory.insert("wheat".into(), 5);
    let (s, _) = run(&s, &c, 0, Command::Sell { item: "wheat".into(), quantity: 3 });
    assert_eq!(s.stats.sold.get("wheat"), Some(&3));
    assert_eq!(s.stats.coins_earned_centi, 3 * c.item("wheat").unwrap().sell_value_centi());
}

#[test]
fn spending_covers_upgrades_zones_and_goods() {
    let c = catalog();
    let (x, y) = free_tile(&c);
    let (s, _) = run(&rich(), &c, 0, Command::Plant { item: "apple".into(), x, y });
    let before = s.stats.coins_spent_centi;
    let coins = s.coins;
    let (s, _) = run(&s, &c, 0, Command::Upgrade { x, y });
    assert_eq!(s.stats.coins_spent_centi - before, coins - s.coins);
    let coins = s.coins;
    let (s, _) = run(&s, &c, 0, Command::BuyGoods { item: "water".into(), quantity: 2 });
    assert_eq!(s.stats.coins_spent_centi, before + (coins - s.coins) + (c.item("apple_1").unwrap().price_centi()));
}

#[test]
fn delivering_freight_counts_the_order_and_the_reward() {
    let c = catalog();
    let (s, _) = run(&rich(), &c, 0, Command::FreightRequest);
    let order = s.freight.order.clone().unwrap();
    let mut s = s;
    for (id, q) in &order.lines {
        s.inventory.insert(id.clone(), *q);
    }
    let (s, _) = run(&s, &c, 0, Command::FreightDeliver);
    assert_eq!(s.stats.freight_done, 1);
    assert_eq!(s.stats.coins_earned_centi, order.reward_centi);
}

#[test]
fn finished_breedings_are_counted() {
    let c = catalog();
    let mut s = rich();
    s.inventory.insert("chicken".into(), 4);
    s.inventory.insert("wheat".into(), 1);
    s.feed.insert("superfutter".into(), 2);
    let (s, _) = run(&s, &c, 0, Command::BreedStart { parent: "chicken".into() });
    assert_eq!(s.stats.bred, 0, "gezählt wird erst die fertige Zucht");
    // Jedes gültige Kommando schließt die fertige Zucht mit ab.
    let end = u64::from(c.breeding_rules().seconds);
    let (s, _) = run(&s, &c, end, Command::Sell { item: "wheat".into(), quantity: 1 });
    assert_eq!(s.stats.bred, 1);
}

#[test]
fn old_saves_without_statistics_still_load() {
    let old = r#"{"coins":1,"xp_centi":0,"inventory":{},"garden":{"layout":1,"plots":[]}}"#;
    let s: GameState = serde_json::from_str(old).unwrap();
    assert_eq!(s.stats, Stats::default());
}

#[test]
fn statistics_survive_a_save_roundtrip() {
    let c = catalog();
    let (x, y) = free_tile(&c);
    let (s, _) = run(&rich(), &c, 0, Command::Plant { item: "wheat".into(), x, y });
    let back: GameState = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
    assert_eq!(back.stats, s.stats);
}
