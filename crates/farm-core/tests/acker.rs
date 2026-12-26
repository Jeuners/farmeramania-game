//! Äcker: Saat wächst auf einem Acker, der nach der Ernte liegen bleibt.

use farm_core::{apply, can_place, next_step, ActionError, Catalog, Command, Event, GameState, Order, FIELD_ID};

const LAYOUT: usize = 1;

fn catalog() -> Catalog {
    Catalog::embedded().unwrap()
}

fn price(c: &Catalog, id: &str) -> u64 {
    c.item(id).unwrap().price_centi()
}

/// Die ersten `n` bebaubaren Kacheln der Startzone, Zeile für Zeile.
fn tiles(c: &Catalog, n: usize) -> Vec<(u8, u8)> {
    let layout = &c.garden_layouts()[LAYOUT];
    let mut out = Vec::new();
    for y in 0..22 {
        for x in 0..22 {
            if layout.is_buildable(x, y) && out.len() < n {
                out.push((x as u8, y as u8));
            }
        }
    }
    out
}

fn run(s: &GameState, c: &Catalog, now: u64, cmd: Command) -> GameState {
    apply(s, c, now, &cmd).unwrap_or_else(|e| panic!("{cmd:?}: {e}")).0
}

#[test]
fn every_catalog_has_a_field_in_the_seed_price_range() {
    let c = catalog();
    let field = c.item(FIELD_ID).expect("der Kern fügt den Acker hinzu");
    assert_eq!(field.kind, farm_core::ItemKind::Field);
    assert_eq!(field.footprint(), (1, 1));
    assert!(!field.is_harvestable());
    assert!(field.price_centi() > 0);
}

#[test]
fn a_field_can_be_laid_out_alone_and_sown_later_for_the_seed_price_only() {
    let c = catalog();
    let (x, y) = tiles(&c, 1)[0];
    let s = GameState::new(LAYOUT, 100_00);
    let s = run(&s, &c, 0, Command::Plant { item: FIELD_ID.into(), x, y });
    assert_eq!(s.coins, 100_00 - price(&c, FIELD_ID));
    let before = s.coins;
    let (s, events) = apply(&s, &c, 10, &Command::Plant { item: "wheat".into(), x, y }).unwrap();
    assert_eq!(before - s.coins, price(&c, "wheat"), "auf vorhandenem Acker kostet nur die Saat");
    assert_eq!(events.len(), 1);
    assert_eq!(s.garden.plots.len(), 1);
    assert_eq!(s.garden.plots[0].planted_at, 10);
}

#[test]
fn a_sown_field_is_occupied_and_trees_cannot_stand_on_a_field() {
    let c = catalog();
    let (x, y) = tiles(&c, 1)[0];
    let s = run(&GameState::new(LAYOUT, 10_000_00), &c, 0, Command::Plant { item: "wheat".into(), x, y });
    assert_eq!(apply(&s, &c, 0, &Command::Plant { item: "carrot".into(), x, y }).unwrap_err(), ActionError::Occupied);
    let s = run(&s, &c, 600, Command::Harvest { x, y });
    assert_eq!(can_place(&s, &c, "wheat", x, y), Ok(()), "leerer Acker nimmt Saat");
    assert_eq!(can_place(&s, &c, "apple", x, y), Err(ActionError::Occupied), "Baum nicht auf den Acker");
}

#[test]
fn removing_takes_the_seed_first_and_then_the_field() {
    let c = catalog();
    let (x, y) = tiles(&c, 1)[0];
    let s = run(&GameState::new(LAYOUT, 100_00), &c, 0, Command::Plant { item: "wheat".into(), x, y });
    let (s, events) = apply(&s, &c, 5, &Command::Remove { x, y }).unwrap();
    assert!(matches!(&events[0], Event::Removed { item, .. } if item == "wheat"));
    assert_eq!(s.garden.plots[0].item, FIELD_ID);
    let s = run(&s, &c, 5, Command::Remove { x, y });
    assert!(s.garden.plots.is_empty());
}

#[test]
fn harvest_resets_care_marks_on_the_field() {
    let c = catalog();
    let (x, y) = tiles(&c, 1)[0];
    let mut s = run(&GameState::new(LAYOUT, 100_00), &c, 0, Command::Plant { item: "wheat".into(), x, y });
    s.inventory.insert("water".into(), 1);
    let s = run(&s, &c, 1, Command::Water { x, y });
    let s = run(&s, &c, 600, Command::Harvest { x, y });
    let field = &s.garden.plots[0];
    assert_eq!(field.item, FIELD_ID);
    assert!(!field.watered && !field.fertilized);
}

#[test]
fn spending_the_last_coin_on_a_field_triggers_the_rescue_grant() {
    let c = catalog();
    let (x, y) = tiles(&c, 1)[0];
    let s = GameState::new(LAYOUT, price(&c, FIELD_ID));
    // Danach: nur ein leerer Acker, kein Geld, kein Lager. Ohne Hilfe ginge es nicht weiter.
    let (s, events) = apply(&s, &c, 0, &Command::Plant { item: FIELD_ID.into(), x, y }).unwrap();
    assert!(events.iter().any(|e| matches!(e, Event::RescueGrant { .. })));
    assert!(s.coins >= c.cheapest_seed_centi(), "mit dem Geschenk lässt sich der leere Acker besäen");
    assert!(apply(&s, &c, 0, &Command::Plant { item: "cress".into(), x, y }).is_ok());
}

#[test]
fn the_helper_sows_empty_fields_before_laying_out_new_ones() {
    let c = catalog();
    let spots = tiles(&c, 5);
    let mut s = GameState::new(LAYOUT, 100_000_00);
    s.xp_centi = 100_000_00;
    let (fx, fy) = spots[4]; // leerer Acker weiter hinten
    s = run(&s, &c, 0, Command::Plant { item: FIELD_ID.into(), x: fx, y: fy });
    s.freight.order = Some(Order { lines: vec![("wheat".into(), 2)], reward_centi: 1_000, xp_centi: 100 });
    let step = next_step(&s, &c, 0);
    match step.command {
        Some(Command::Plant { item, x, y }) => {
            assert_eq!((x, y), (fx, fy), "erst den leeren Acker nutzen");
            assert!(c.item(&item).unwrap().is_sown());
        }
        other => panic!("erwartet Säen, bekam {other:?}"),
    }
}
