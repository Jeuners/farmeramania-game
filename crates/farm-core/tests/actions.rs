use farm_core::{apply, harvest_xp_centi, ActionError, Catalog, Command, Event, GameState, FIELD_ID};

const LAYOUT: usize = 1;

fn catalog() -> Catalog {
    Catalog::embedded().unwrap()
}

/// Saatpreis und Verkaufswert aus dem Katalog (Hundertstel), damit die Tests nicht an bestimmten Zahlen hängen.
fn cost(c: &Catalog, id: &str) -> u64 {
    c.item(id).unwrap().price_centi()
}

fn worth(c: &Catalog, id: &str) -> u64 {
    c.item(id).unwrap().sell_value_centi()
}

fn state() -> GameState {
    GameState::new(LAYOUT, 100_00) // 100,00 Münzen
}

fn plant(item: &str, x: u8, y: u8) -> Command {
    Command::Plant { item: item.into(), x, y }
}

/// Erste bebaubare Kachel des Start-Layouts.
fn free_tile(c: &Catalog) -> (u8, u8) {
    let layout = &c.garden_layouts()[LAYOUT];
    for (y, row) in layout.rows().iter().enumerate() {
        if let Some(x) = row.iter().position(|&cell| cell != 0) {
            return (x as u8, y as u8);
        }
    }
    panic!("Layout {LAYOUT} hat keine bebaubare Kachel");
}

#[test]
fn planting_costs_coins_and_places_a_plot() {
    let c = catalog();
    let (x, y) = free_tile(&c);
    let (next, events) = apply(&state(), &c, 1_000, &plant("wheat", x, y)).unwrap();
    // auf freier Wiese wird der Acker mit angelegt
    assert_eq!(next.coins, 100_00 - cost(&c, "wheat") - cost(&c, FIELD_ID));
    assert_eq!(next.garden.plots.len(), 1);
    assert_eq!(next.garden.plots[0].item, "wheat");
    assert!(matches!(&events[0], Event::Planted { item, .. } if item == FIELD_ID));
    assert!(matches!(&events[1], Event::Planted { item, .. } if item == "wheat"));
}

#[test]
fn apply_does_not_mutate_the_input_state() {
    let c = catalog();
    let (x, y) = free_tile(&c);
    let before = state();
    let _ = apply(&before, &c, 0, &plant("wheat", x, y)).unwrap();
    assert_eq!(before, state());
}

#[test]
fn cannot_plant_on_unbuildable_or_out_of_bounds_tiles() {
    let c = catalog();
    assert_eq!(apply(&state(), &c, 0, &plant("wheat", 0, 0)).unwrap_err(), ActionError::NotBuildable);
    assert_eq!(apply(&state(), &c, 0, &plant("wheat", 200, 200)).unwrap_err(), ActionError::NotBuildable);
}

#[test]
fn cannot_plant_on_an_occupied_tile() {
    let c = catalog();
    let (x, y) = free_tile(&c);
    let (s, _) = apply(&state(), &c, 0, &plant("wheat", x, y)).unwrap();
    assert_eq!(apply(&s, &c, 0, &plant("wheat", x, y)).unwrap_err(), ActionError::Occupied);
}

#[test]
fn planting_requires_level_and_money() {
    let c = catalog();
    let (x, y) = free_tile(&c);
    let hay = c.item("hay").unwrap();
    assert!(hay.required_level > 1, "der Test braucht eine Pflanze über Level 1");
    assert_eq!(
        apply(&state(), &c, 0, &plant("hay", x, y)).unwrap_err(),
        ActionError::LevelTooLow { required: hay.required_level, current: 1 }
    );
    let poor = GameState::new(LAYOUT, cost(&c, "wheat") - 1);
    assert_eq!(apply(&poor, &c, 0, &plant("wheat", x, y)).unwrap_err(), ActionError::NotEnoughCoins);
}

#[test]
fn rejects_unknown_and_unplantable_items() {
    let c = catalog();
    let (x, y) = free_tile(&c);
    assert_eq!(apply(&state(), &c, 0, &plant("nope", x, y)).unwrap_err(), ActionError::UnknownItem);
    assert_eq!(apply(&state(), &c, 0, &plant("chicken", x, y)).unwrap_err(), ActionError::NotPlantable);
}

#[test]
fn harvest_requires_a_ready_plot() {
    let c = catalog();
    let (x, y) = free_tile(&c);
    let (s, _) = apply(&state(), &c, 1_000, &plant("wheat", x, y)).unwrap();
    assert_eq!(apply(&s, &c, 1_599, &Command::Harvest { x, y }).unwrap_err(), ActionError::NotReady);
    assert_eq!(apply(&s, &c, 1_000, &Command::Harvest { x: 0, y: 0 }).unwrap_err(), ActionError::NothingThere);
}

#[test]
fn harvest_grants_yield_and_xp_and_leaves_the_field() {
    let c = catalog();
    let (x, y) = free_tile(&c);
    let (s, _) = apply(&state(), &c, 1_000, &plant("wheat", x, y)).unwrap();
    let (s, events) = apply(&s, &c, 1_600, &Command::Harvest { x, y }).unwrap();
    assert_eq!(s.inventory.get("wheat"), Some(&2)); // revenue = 2
    assert_eq!(s.xp_centi, harvest_xp_centi(c.item("wheat").unwrap(), 1)); // Erfahrung laut Katalog
    assert_eq!(s.garden.plots.len(), 1);
    assert_eq!(s.garden.plots[0].item, FIELD_ID);
    assert!(events.iter().any(|e| matches!(e, Event::Harvested { yield_count: 2, .. })));
}

#[test]
fn harvest_levels_up_when_xp_threshold_is_crossed() {
    let c = catalog();
    let (x, y) = free_tile(&c);
    let mut s = state();
    let (_, next) = c.level_span(0);
    s.xp_centi = next.expect("es gibt ein Level 2") * 100 - 25; // 0,25 XP unter der Schwelle für Level 2
    let (s, _) = apply(&s, &c, 0, &plant("wheat", x, y)).unwrap();
    let (s, events) = apply(&s, &c, 600, &Command::Harvest { x, y }).unwrap();
    assert_eq!(s.level(&c), 2);
    assert!(events.iter().any(|e| matches!(e, Event::LevelUp { level: 2 })));
}

#[test]
fn selling_converts_stock_into_coins() {
    let c = catalog();
    let mut s = state();
    s.inventory.insert("wheat".into(), 5);
    let (s, events) = apply(&s, &c, 0, &Command::Sell { item: "wheat".into(), quantity: 3 }).unwrap();
    assert_eq!(s.coins, 100_00 + 3 * worth(&c, "wheat"));
    assert_eq!(s.inventory.get("wheat"), Some(&2));
    assert!(matches!(events[0], Event::Sold { quantity: 3, .. }));
}

#[test]
fn selling_validates_stock_and_quantity() {
    let c = catalog();
    let mut s = state();
    s.inventory.insert("wheat".into(), 1);
    assert_eq!(
        apply(&s, &c, 0, &Command::Sell { item: "wheat".into(), quantity: 2 }).unwrap_err(),
        ActionError::NotEnoughStock
    );
    assert_eq!(
        apply(&s, &c, 0, &Command::Sell { item: "wheat".into(), quantity: 0 }).unwrap_err(),
        ActionError::InvalidQuantity
    );
}

#[test]
fn emptied_stock_entries_are_removed() {
    let c = catalog();
    let mut s = state();
    s.inventory.insert("wheat".into(), 2);
    let (s, _) = apply(&s, &c, 0, &Command::Sell { item: "wheat".into(), quantity: 2 }).unwrap();
    assert!(!s.inventory.contains_key("wheat"));
}

#[test]
fn state_roundtrips_through_json() {
    let c = catalog();
    let (x, y) = free_tile(&c);
    let (s, _) = apply(&state(), &c, 7, &plant("wheat", x, y)).unwrap();
    let json = serde_json::to_string(&s).unwrap();
    assert_eq!(serde_json::from_str::<GameState>(&json).unwrap(), s);
}

#[test]
fn broke_player_with_nothing_growing_gets_a_rescue_grant() {
    let c = catalog();
    // Kresse bringt weniger als die billigste Saat kostet: danach pleite, nichts wächst, Lager leer
    let mut s = GameState::new(LAYOUT, 0);
    s.inventory.insert("cress".into(), 1);
    assert!(worth(&c, "cress") < c.cheapest_seed_centi(), "Voraussetzung des Tests");
    let (s, events) = apply(&s, &c, 0, &Command::Sell { item: "cress".into(), quantity: 1 }).unwrap();
    assert!(s.coins >= c.cheapest_seed_centi(), "Spieler darf nicht festsitzen");
    assert!(events.iter().any(|e| matches!(e, Event::RescueGrant { .. })));
}

#[test]
fn no_rescue_while_something_is_still_growing_or_in_stock() {
    let c = catalog();
    let (x, y) = free_tile(&c);
    let (s, _) = apply(&GameState::new(LAYOUT, cost(&c, "wheat") + cost(&c, FIELD_ID)), &c, 0, &plant("wheat", x, y)).unwrap();
    assert_eq!(s.coins, 0);
    let (s, events) = apply(&s, &c, 600, &Command::Harvest { x, y }).unwrap();
    assert_eq!(s.coins, 0, "Lager enthält 2 Weizen, also kein Geschenk");
    assert!(!events.iter().any(|e| matches!(e, Event::RescueGrant { .. })));
}

fn rich_state() -> GameState {
    let mut s = GameState::new(LAYOUT, 1_000_000_00);
    s.xp_centi = 100_000_00;
    s
}

/// Linke obere Kachel eines freien 2x2-Blocks im Start-Layout.
fn free_block_2x2(c: &Catalog) -> (u8, u8) {
    let l = &c.garden_layouts()[LAYOUT];
    for y in 0..21usize {
        for x in 0..21usize {
            if l.is_buildable(x, y) && l.is_buildable(x + 1, y) && l.is_buildable(x, y + 1) && l.is_buildable(x + 1, y + 1) {
                return (x as u8, y as u8);
            }
        }
    }
    panic!("kein 2x2-Block");
}

#[test]
fn trees_keep_growing_after_harvest() {
    let c = catalog();
    let (x, y) = free_tile(&c);
    let (s, _) = apply(&rich_state(), &c, 0, &plant("apple", x, y)).unwrap();
    let (s, _) = apply(&s, &c, 43_200, &Command::Harvest { x, y }).unwrap();
    assert_eq!(s.garden.plots.len(), 1, "Baum bleibt stehen");
    assert_eq!(s.garden.plots[0].planted_at, 43_200, "Wachstum startet neu");
    assert_eq!(s.inventory.get("apple"), Some(&4));
    assert_eq!(apply(&s, &c, 43_200 + 100, &Command::Harvest { x, y }).unwrap_err(), ActionError::NotReady);
    assert!(apply(&s, &c, 43_200 + 43_200, &Command::Harvest { x, y }).is_ok());
}

#[test]
fn annual_plants_leave_an_empty_field_after_harvest() {
    let c = catalog();
    let (x, y) = free_tile(&c);
    let (s, _) = apply(&rich_state(), &c, 0, &plant("wheat", x, y)).unwrap();
    let (s, _) = apply(&s, &c, 600, &Command::Harvest { x, y }).unwrap();
    assert_eq!(s.garden.plots.len(), 1);
    assert_eq!(s.garden.plots[0].item, FIELD_ID);
    assert_eq!(apply(&s, &c, 600, &Command::Harvest { x, y }).unwrap_err(), ActionError::NotHarvestable);
}

#[test]
fn animals_with_upgrade_subtype_are_placed_on_2x2_and_need_feed() {
    let c = catalog();
    let (x, y) = free_block_2x2(&c);
    let (s, _) = apply(&rich_state(), &c, 0, &plant("rabbit_upgrade_0", x, y)).unwrap();
    // zweite Kachel des Blocks ist belegt
    assert_eq!(apply(&s, &c, 0, &plant("wheat", x + 1, y + 1)).unwrap_err(), ActionError::Occupied);
    // ungefüttert gibt es nichts zu ernten (Fütterung: tests/stable.rs)
    assert_eq!(
        apply(&s, &c, 23_400, &Command::Harvest { x: x + 1, y: y + 1 }).unwrap_err(),
        ActionError::NeedsFeeding
    );
}

#[test]
fn decoration_can_be_bought_but_not_harvested() {
    let c = catalog();
    let (x, y) = free_tile(&c);
    let (s, _) = apply(&rich_state(), &c, 0, &plant("fountain", x, y)).unwrap();
    assert_eq!(s.coins, 1_000_000_00 - cost(&c, "fountain"));
    assert_eq!(apply(&s, &c, 1_000_000, &Command::Harvest { x, y }).unwrap_err(), ActionError::NotHarvestable);
    assert_eq!(s.garden.plots.len(), 1);
}

#[test]
fn remove_clears_a_plot_without_refund() {
    let c = catalog();
    let (x, y) = free_tile(&c);
    let (s, _) = apply(&rich_state(), &c, 0, &plant("fountain", x, y)).unwrap();
    let coins = s.coins;
    let (s, events) = apply(&s, &c, 0, &Command::Remove { x, y }).unwrap();
    assert!(s.garden.plots.is_empty());
    assert_eq!(s.coins, coins);
    assert!(matches!(events[0], Event::Removed { .. }));
    assert_eq!(apply(&s, &c, 0, &Command::Remove { x, y }).unwrap_err(), ActionError::NothingThere);
}

#[test]
fn trees_earn_less_xp_per_harvest_than_their_raw_value() {
    let c = catalog();
    let orange = c.item("orange").expect("Orange existiert");
    let full = (orange.xp * 100.0 * farm_core::XP_MULTIPLIER).round() as u64;
    assert_eq!(harvest_xp_centi(orange, 10), (full as f64 * farm_core::TREE_XP_FACTOR).round() as u64);
    // Pflanzen bleiben ungedämpft
    let wheat = c.item("wheat").unwrap();
    assert_eq!(harvest_xp_centi(wheat, 10), (wheat.xp * 100.0 * farm_core::XP_MULTIPLIER).round() as u64);
}

#[test]
fn late_trees_no_longer_beat_late_plants_on_xp_per_hour() {
    let c = catalog();
    let per_hour = |id: &str| {
        let item = c.item(id).unwrap();
        harvest_xp_centi(item, 45) as f64 / (item.growth_secs / 3600.0)
    };
    // Orange (bester Baum) höchstens das Doppelte von Lavendel (späte Pflanze, muss neu gesät werden)
    assert!(per_hour("orange_2") <= 2.0 * per_hour("lavender"), "Orange {} gegen Lavendel {}", per_hour("orange_2"), per_hour("lavender"));
}

#[test]
fn from_level_50_harvests_bring_a_quarter_of_the_xp() {
    let c = catalog();
    let wheat = c.item("wheat").unwrap();
    let early = harvest_xp_centi(wheat, 49);
    assert_eq!(harvest_xp_centi(wheat, 50), (early as f64 * farm_core::LATE_GAME_XP_FACTOR).round() as u64);
    assert_eq!(harvest_xp_centi(wheat, 100), harvest_xp_centi(wheat, 50));
}
