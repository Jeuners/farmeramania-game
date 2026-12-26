//! Zucht (Stufe 1: vier gleiche Tiere → erstes Kind), Waren kaufen (Wasser) und Gießen.

use farm_core::{apply, ActionError, Catalog, Command, Event, GameState, XP_MULTIPLIER};

const LAYOUT: usize = 1;

fn catalog() -> Catalog {
    Catalog::embedded().unwrap()
}

fn rich() -> GameState {
    let mut s = GameState::new(LAYOUT, 1_000_000_00);
    s.xp_centi = 100_000_00; // weit über Level 21
    s
}

fn run(s: &GameState, c: &Catalog, now: u64, cmd: Command) -> (GameState, Vec<Event>) {
    apply(s, c, now, &cmd).unwrap_or_else(|e| panic!("{cmd:?} bei t={now}: {e}"))
}

fn with_breeding_supplies() -> GameState {
    let mut s = rich();
    s.inventory.insert("chicken".into(), 4);
    s.feed.insert("superfutter".into(), 2);
    s
}

fn breed(parent: &str) -> Command {
    Command::BreedStart { parent: parent.into() }
}

// ---------- Zucht ----------

#[test]
fn breeding_recipes_come_from_the_catalog() {
    let c = catalog();
    let r = c.breeding("chicken").expect("Huhn ist züchtbar");
    assert_eq!(r.child, "brownChicken", "erstes Kind der Hühner");
    assert!(c.breeding("wheat").is_none());
    assert!(c.breeding_rules().seconds > 0 && c.breeding_rules().min_level > 1);
    assert_eq!(c.breeding_rules().superfeed, 2);
}

#[test]
fn breeding_consumes_animals_and_superfeed_and_finishes_later() {
    let c = catalog();
    let (s, events) = run(&with_breeding_supplies(), &c, 1_000, breed("chicken"));
    assert!(!s.inventory.contains_key("chicken"), "4 Tiere verbraucht");
    assert!(!s.feed.contains_key("superfutter"), "2 Superfutter verbraucht");
    assert!(matches!(&events[0], Event::BreedStarted { parent } if parent == "chicken"));

    let secs = u64::from(c.breeding_rules().seconds);
    let (early, _) = s.settle(&c, 1_000 + secs - 1);
    assert!(!early.inventory.contains_key("brownChicken"));
    assert!(early.breeding.is_some());

    let (done, events) = s.settle(&c, 1_000 + secs);
    assert_eq!(done.inventory.get("brownChicken"), Some(&1));
    assert!(done.breeding.is_none());
    assert_eq!(done.xp_centi - s.xp_centi, u64::from(c.breeding_rules().base_xp) * 100 * XP_MULTIPLIER as u64, "Basis-EP x Prototyp-Faktor");
    assert!(events.iter().any(|e| matches!(e, Event::BreedFinished { child } if child == "brownChicken")));
}

#[test]
fn breeding_is_validated() {
    let c = catalog();
    let mut novice = with_breeding_supplies();
    novice.xp_centi = 0;
    let required = c.breeding_rules().min_level;
    assert!(matches!(apply(&novice, &c, 0, &breed("chicken")).unwrap_err(), ActionError::LevelTooLow { required: r, .. } if r == required));

    assert_eq!(apply(&with_breeding_supplies(), &c, 0, &breed("wheat")).unwrap_err(), ActionError::UnknownRecipe);

    let mut few = with_breeding_supplies();
    few.inventory.insert("chicken".into(), 3);
    assert_eq!(apply(&few, &c, 0, &breed("chicken")).unwrap_err(), ActionError::NotEnoughIngredients);

    let mut hungry = with_breeding_supplies();
    hungry.feed.clear();
    assert_eq!(apply(&hungry, &c, 0, &breed("chicken")).unwrap_err(), ActionError::NoFeed);

    let (busy, _) = run(&with_breeding_supplies(), &c, 0, breed("chicken"));
    let mut again = busy;
    again.inventory.insert("chicken".into(), 4);
    again.feed.insert("superfutter".into(), 2);
    assert_eq!(apply(&again, &c, 0, &breed("chicken")).unwrap_err(), ActionError::BreedBusy);
}

#[test]
fn bred_animals_are_worth_selling() {
    let c = catalog();
    let (s, _) = run(&with_breeding_supplies(), &c, 0, breed("chicken"));
    let secs = u64::from(c.breeding_rules().seconds);
    let (s, _) = s.settle(&c, secs);
    let before = s.coins;
    let (s, _) = run(&s, &c, secs, Command::Sell { item: "brownChicken".into(), quantity: 1 });
    assert_eq!(s.coins - before, c.item("brownChicken").unwrap().sell_value_centi());
}

#[test]
fn old_saves_have_no_breeding() {
    let old = r#"{"coins":1,"xp_centi":0,"inventory":{},"garden":{"layout":1,"plots":[]}}"#;
    let s: GameState = serde_json::from_str(old).unwrap();
    assert!(s.breeding.is_none());
}

// ---------- Waren kaufen ----------

#[test]
fn consumables_can_be_bought_with_coins() {
    let c = catalog();
    let (s, events) = run(&rich(), &c, 0, Command::BuyGoods { item: "water".into(), quantity: 35 });
    assert_eq!(s.inventory.get("water"), Some(&35));
    assert_eq!(s.coins, 1_000_000_00 - 35 * c.item("water").unwrap().price_centi());
    assert!(matches!(&events[0], Event::GoodsBought { quantity: 35, .. }));
}

#[test]
fn only_coin_consumables_are_for_sale() {
    let c = catalog();
    let buy = |item: &str, quantity: u32| apply(&rich(), &c, 0, &Command::BuyGoods { item: item.into(), quantity });
    assert_eq!(buy("dung", 1).unwrap_err(), ActionError::NotPurchasable, "Dünger gibt es nur aus dem Stall");
    assert_eq!(buy("superfutter", 1).unwrap_err(), ActionError::NotPurchasable, "Superfutter kommt aus der Mühle");
    assert_eq!(buy("wheat", 1).unwrap_err(), ActionError::NotPurchasable, "Saat kauft man durch Pflanzen");
    assert_eq!(buy("nope", 1).unwrap_err(), ActionError::UnknownItem);
    assert_eq!(buy("water", 0).unwrap_err(), ActionError::InvalidQuantity);
    let water = c.item("water").unwrap().price_centi();
    let poor = GameState::new(LAYOUT, 10 * water);
    assert_eq!(apply(&poor, &c, 0, &Command::BuyGoods { item: "water".into(), quantity: 11 }).unwrap_err(), ActionError::NotEnoughCoins);
}

// ---------- Gießen ----------

fn planted(item: &str) -> (GameState, Catalog, u8, u8) {
    let c = catalog();
    let l = &c.garden_layouts()[LAYOUT];
    let (x, y) = (0..22usize).flat_map(|y| (0..22usize).map(move |x| (x, y))).find(|&(x, y)| l.is_buildable(x, y)).unwrap();
    let (s, _) = run(&rich(), &c, 0, Command::Plant { item: item.into(), x: x as u8, y: y as u8 });
    (s, c, x as u8, y as u8)
}

#[test]
fn watering_shortens_growth_by_twenty_percent() {
    let (mut s, c, x, y) = planted("wheat");
    s.inventory.insert("water".into(), 2);
    let (s, events) = run(&s, &c, 0, Command::Water { x, y });
    assert_eq!(s.inventory.get("water"), Some(&1));
    assert!(matches!(events[0], Event::Watered { .. }));
    assert_eq!(apply(&s, &c, 479, &Command::Harvest { x, y }).unwrap_err(), ActionError::NotReady);
    assert!(apply(&s, &c, 480, &Command::Harvest { x, y }).is_ok(), "600 s x 0,8");
}

#[test]
fn dung_and_water_combine_multiplicatively() {
    let (mut s, c, x, y) = planted("wheat");
    s.inventory.insert("water".into(), 1);
    s.inventory.insert("dung".into(), 1);
    let (s, _) = run(&s, &c, 0, Command::Fertilize { x, y });
    let (s, _) = run(&s, &c, 0, Command::Water { x, y });
    assert!(apply(&s, &c, 455, &Command::Harvest { x, y }).is_err());
    assert!(apply(&s, &c, 456, &Command::Harvest { x, y }).is_ok(), "600 x 0,95 x 0,8 = 456");
}

#[test]
fn watering_is_validated_and_resets_after_harvest() {
    let (s, c, x, y) = planted("wheat");
    assert_eq!(apply(&s, &c, 0, &Command::Water { x, y }).unwrap_err(), ActionError::NoWater);
    let mut s = s;
    s.inventory.insert("water".into(), 3);
    assert_eq!(apply(&s, &c, 600, &Command::Water { x, y }).unwrap_err(), ActionError::AlreadyReady);
    let (w, _) = run(&s, &c, 0, Command::Water { x, y });
    assert_eq!(apply(&w, &c, 1, &Command::Water { x, y }).unwrap_err(), ActionError::AlreadyWatered);

    let (mut tree, c, tx, ty) = planted("apple");
    tree.inventory.insert("water".into(), 2);
    let (tree, _) = run(&tree, &c, 0, Command::Water { x: tx, y: ty });
    let (tree, _) = run(&tree, &c, 34_560, Command::Harvest { x: tx, y: ty }); // 43200 x 0,8
    assert!(!tree.garden.plots[0].watered, "nächste Runde ungegossen");
}
