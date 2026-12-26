//! Mehrere Gärten und der Gartenfilter der Items (`gardens` = erlaubte Layouts).

use farm_core::{apply, can_place, garden_price_centi, ActionError, Catalog, Command, Event, GameState};

const FARM: usize = 1;
const FIELD_ALT: usize = 4; // ebenfalls Feld-Garten (Weizen erlaubt: Filter 0,1,4)
const OTHER: usize = 3; // Weizen nicht erlaubt

fn catalog() -> Catalog {
    Catalog::embedded().unwrap()
}

fn rich() -> GameState {
    GameState::new(FARM, 1_000_000_00)
}

fn tile(c: &Catalog, layout: usize) -> (u8, u8) {
    let l = &c.garden_layouts()[layout];
    for y in 0..22 {
        for x in 0..22 {
            if l.zone(x, y) == 1 {
                return (x as u8, y as u8);
            }
        }
    }
    panic!("Layout {layout} hat keine Zone 1");
}

fn run(s: &GameState, c: &Catalog, cmd: Command) -> GameState {
    apply(s, c, 0, &cmd).unwrap_or_else(|e| panic!("{cmd:?}: {e}")).0
}

/// Der Startkatalog nutzt keinen Gartenfilter; ein importiertes Paket kann ihn aber setzen.
/// Hier: Weizen nur in den Layouts 0, 1 und 4.
fn catalog_with_wheat_filter() -> (Catalog, tempfile::TempDir) {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/starter");
    let dir = tempfile::tempdir().unwrap();
    for name in farm_core::PACK_FILES {
        std::fs::copy(src.join(name), dir.path().join(name)).unwrap();
    }
    let path = dir.path().join("game_data.json");
    let mut data: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let wheat = data["items"].as_array_mut().unwrap().iter_mut().find(|i| i["id"] == "wheat").unwrap();
    wheat["gardens"] = serde_json::json!([0, 1, 4]);
    std::fs::write(&path, data.to_string()).unwrap();
    (Catalog::from_dir(dir.path()).unwrap(), dir)
}

#[test]
fn the_starter_catalog_allows_items_in_every_garden() {
    let c = catalog();
    let s = GameState::new(OTHER, 1_000_00);
    let (x, y) = tile(&c, OTHER);
    assert_eq!(can_place(&s, &c, "wheat", x, y), Ok(()));
}

#[test]
fn items_are_only_allowed_in_matching_gardens() {
    let (c, _dir) = catalog_with_wheat_filter();
    let in_farm = GameState::new(FARM, 1_000_00);
    let (x, y) = tile(&c, FARM);
    assert_eq!(can_place(&in_farm, &c, "wheat", x, y), Ok(()));

    let in_other = GameState::new(OTHER, 1_000_00);
    let (x, y) = tile(&c, OTHER);
    assert_eq!(can_place(&in_other, &c, "wheat", x, y), Err(ActionError::WrongGarden));
}

#[test]
fn buying_a_garden_costs_coins_and_adds_it() {
    let c = catalog();
    let (s, events) = apply(&rich(), &c, 0, &Command::BuyGarden { layout: FIELD_ALT }).unwrap();
    assert_eq!(s.coins, 1_000_000_00 - garden_price_centi(1).unwrap());
    assert_eq!(s.owned_layouts(), vec![FARM, FIELD_ALT]);
    assert!(matches!(events[0], Event::GardenBought { layout: 4, .. }));
    assert_eq!(s.garden.layout, FARM, "aktiver Garten bleibt");
}

#[test]
fn garden_purchase_is_validated() {
    let c = catalog();
    assert_eq!(apply(&rich(), &c, 0, &Command::BuyGarden { layout: FARM }).unwrap_err(), ActionError::GardenOwned);
    assert_eq!(apply(&rich(), &c, 0, &Command::BuyGarden { layout: 99 }).unwrap_err(), ActionError::UnknownGarden);
    let poor = GameState::new(FARM, 100_00);
    assert_eq!(apply(&poor, &c, 0, &Command::BuyGarden { layout: FIELD_ALT }).unwrap_err(), ActionError::NotEnoughCoins);

    let mut s = rich();
    for layout in [0, 4, 3, 6] {
        s = run(&s, &c, Command::BuyGarden { layout });
    }
    assert_eq!(s.owned_layouts().len(), 5);
    assert_eq!(apply(&s, &c, 0, &Command::BuyGarden { layout: 9 }).unwrap_err(), ActionError::NoMoreGardens);
}

#[test]
fn garden_prices_rise_with_every_garden() {
    let expect = [6_000, 18_000, 36_000, 60_000].map(|c: u64| c * 100);
    for (owned, price) in (1..=4).zip(expect) {
        assert_eq!(garden_price_centi(owned), Some(price));
    }
    assert_eq!(garden_price_centi(5), None);
}

#[test]
fn switching_keeps_each_gardens_contents() {
    let c = catalog();
    let (fx, fy) = tile(&c, FARM);
    let s = run(&rich(), &c, Command::Plant { item: "wheat".into(), x: fx, y: fy });
    let s = run(&s, &c, Command::BuyGarden { layout: FIELD_ALT });
    let s = run(&s, &c, Command::SwitchGarden { layout: FIELD_ALT });
    assert_eq!(s.garden.layout, FIELD_ALT);
    assert!(s.garden.plots.is_empty(), "neuer Garten ist leer");

    let (ax, ay) = tile(&c, FIELD_ALT);
    let s = run(&s, &c, Command::Plant { item: "wheat".into(), x: ax, y: ay });
    let s = run(&s, &c, Command::SwitchGarden { layout: FARM });
    assert_eq!(s.garden.plots.len(), 1);
    assert_eq!((s.garden.plots[0].x, s.garden.plots[0].y), (fx, fy), "alter Garten unverändert");
    assert_eq!(s.other_gardens.len(), 1);
}

#[test]
fn switching_needs_an_owned_garden() {
    let c = catalog();
    assert_eq!(apply(&rich(), &c, 0, &Command::SwitchGarden { layout: OTHER }).unwrap_err(), ActionError::GardenNotOwned);
    assert_eq!(apply(&rich(), &c, 0, &Command::SwitchGarden { layout: FARM }).unwrap_err(), ActionError::AlreadyHere);
}

#[test]
fn new_gardens_have_every_zone_open() {
    let c = catalog();
    let s = run(&rich(), &c, Command::BuyGarden { layout: FIELD_ALT });
    let s = run(&s, &c, Command::SwitchGarden { layout: FIELD_ALT });
    assert!(s.garden.zones >= c.garden_layouts()[FIELD_ALT].zone_count());
}

#[test]
fn old_saves_have_no_other_gardens() {
    let old = r#"{"coins":1,"xp_centi":0,"inventory":{},"garden":{"layout":1,"plots":[]}}"#;
    let s: GameState = serde_json::from_str(old).unwrap();
    assert!(s.other_gardens.is_empty());
}
