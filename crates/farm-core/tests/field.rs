//! Spielfeld: Layouts bestehen aus nummerierten Zonen; Zone 1 gehört dem Spieler, weitere werden gekauft.

use farm_core::{apply, can_place, zone_price_centi, ActionError, Catalog, Command, Event, GameState};

const LAYOUT: usize = 1; // Feld-Garten mit mehreren Zonen
const START_COINS: u64 = 100_000_000_00; // reicht für alle Zonen

fn catalog() -> Catalog {
    Catalog::embedded().unwrap()
}

fn fresh() -> GameState {
    GameState::new(LAYOUT, START_COINS).with_zones(1)
}

/// Erste Kachel einer Zone.
fn tile_in_zone(c: &Catalog, zone: u8) -> (u8, u8) {
    let l = &c.garden_layouts()[LAYOUT];
    for y in 0..22 {
        for x in 0..22 {
            if l.zone(x, y) == zone {
                return (x as u8, y as u8);
            }
        }
    }
    panic!("Zone {zone} nicht gefunden");
}

#[test]
fn layouts_expose_their_zones() {
    let c = catalog();
    let l = &c.garden_layouts()[LAYOUT];
    let last = l.zone_count();
    assert!(last >= 3, "mehrere Zonen zum Freikaufen");
    assert_eq!(l.zone(0, 0), 0, "außerhalb des Feldes");
    assert_eq!(l.zone(99, 99), 0, "außerhalb des Rasters");
    let (x, y) = tile_in_zone(&c, last);
    assert!(l.is_buildable(x as usize, y as usize));
    assert!(c.garden_layouts().iter().all(|l| l.zone_count() >= 1), "jedes Layout hat mindestens eine Zone");
}

#[test]
fn a_fresh_garden_only_allows_zone_one() {
    let c = catalog();
    let (x1, y1) = tile_in_zone(&c, 1);
    let (x2, y2) = tile_in_zone(&c, 2);
    assert_eq!(can_place(&fresh(), &c, "wheat", x1, y1), Ok(()));
    assert_eq!(can_place(&fresh(), &c, "wheat", x2, y2), Err(ActionError::ZoneLocked { zone: 2 }));
    assert_eq!(can_place(&fresh(), &c, "wheat", 0, 0), Err(ActionError::NotBuildable));
}

#[test]
fn unlocking_the_next_zone_costs_coins_and_opens_it() {
    let c = catalog();
    let price = zone_price_centi(2);
    let (s, events) = apply(&fresh(), &c, 0, &Command::UnlockZone).unwrap();
    assert_eq!(s.garden.zones, 2);
    assert_eq!(s.coins, START_COINS - price);
    assert!(matches!(events[0], Event::ZoneUnlocked { zone: 2, .. }));
    let (x, y) = tile_in_zone(&c, 2);
    assert_eq!(can_place(&s, &c, "wheat", x, y), Ok(()));
    let (x3, y3) = tile_in_zone(&c, 3);
    assert_eq!(can_place(&s, &c, "wheat", x3, y3), Err(ActionError::ZoneLocked { zone: 3 }));
}

#[test]
fn unlocking_needs_money_and_stops_at_the_last_zone() {
    let c = catalog();
    let poor = GameState::new(LAYOUT, 10_00).with_zones(1);
    assert_eq!(apply(&poor, &c, 0, &Command::UnlockZone).unwrap_err(), ActionError::NotEnoughCoins);

    let last = c.garden_layouts()[LAYOUT].zone_count();
    let mut s = fresh();
    for _ in 1..last {
        s = apply(&s, &c, 0, &Command::UnlockZone).unwrap().0;
    }
    assert_eq!(s.garden.zones, last);
    assert_eq!(apply(&s, &c, 0, &Command::UnlockZone).unwrap_err(), ActionError::NoMoreZones);
}

#[test]
fn zone_prices_grow_with_each_zone() {
    let prices: Vec<u64> = (2..=8).map(zone_price_centi).collect();
    assert!(prices.windows(2).all(|w| w[0] < w[1]));
    assert!(prices[0] > 0);
}

#[test]
fn footprints_cannot_reach_into_locked_zones() {
    let c = catalog();
    // Ein 2x2-Tier an der Grenze von Zone 1 zu einer gesperrten Zone
    let l = &c.garden_layouts()[LAYOUT];
    let spot = (0..21usize)
        .flat_map(|y| (0..21usize).map(move |x| (x, y)))
        .find(|&(x, y)| {
            let zones = [l.zone(x, y), l.zone(x + 1, y), l.zone(x, y + 1), l.zone(x + 1, y + 1)];
            zones.iter().all(|&z| z > 0) && zones.contains(&1) && zones.iter().any(|&z| z > 1)
        })
        .expect("Grenzstelle");
    let err = can_place(&fresh(), &c, "chicken_upgrade_0", spot.0 as u8, spot.1 as u8).unwrap_err();
    assert!(matches!(err, ActionError::ZoneLocked { .. }), "{err:?}");
}

#[test]
fn old_saves_without_zones_have_every_zone_open() {
    let old = r#"{"coins":1000,"xp_centi":0,"inventory":{},"garden":{"layout":5,"plots":[]}}"#;
    let s: GameState = serde_json::from_str(old).unwrap();
    assert!(s.garden.zones >= 5, "alle Zonen offen, damit alte Gärten nicht schrumpfen");
}

#[test]
fn new_game_starts_on_the_farm_garden_with_every_zone_open() {
    let c = catalog();
    let s = GameState::new_game();
    assert_eq!(s.garden.layout, 1);
    assert!(s.garden.zones >= c.garden_layouts()[1].zone_count(), "alle Zonen frei");
    assert_eq!(s.coins, 1_000_00);
    assert_eq!(s.level(&c), 5, "Prototyp: Start mit Level 5 (Startkatalog)");
    assert!(s.other_gardens.is_empty() && s.inventory.is_empty());
}
