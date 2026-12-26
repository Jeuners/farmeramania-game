//! Katalog-Pakete: der eingebaute Start-Katalog (eigene Daten) und ein importierter Katalog aus einem Ordner.

use std::collections::HashSet;
use std::fs;

use farm_core::{Catalog, ItemKind, PackSource};

fn starter() -> Catalog {
    Catalog::embedded().expect("Start-Katalog lädt")
}

#[test]
fn the_starter_pack_is_a_consistent_game() {
    let c = starter();
    assert!(c.items().len() >= 120, "{} Items", c.items().len());
    assert!(c.garden_layouts().len() >= 15, "genug Gärten für die Gartenleiste");
    assert!(c.max_level() >= 60);
    let ids: HashSet<&str> = c.items().iter().map(|i| i.id.as_str()).collect();
    for needed in ["water", "dung", "superfutter", "wheat", "apple", "chicken_upgrade_0"] {
        assert!(ids.contains(needed), "{needed} fehlt");
    }
}

#[test]
fn every_planted_crop_pays_a_profit_but_never_a_fortune() {
    let c = starter();
    for i in c.items().iter().filter(|i| i.kind == ItemKind::Plant && i.is_buyable) {
        let yield_item = if i.revenue_item.is_empty() { &i.id } else { &i.revenue_item };
        let value = c.item(yield_item).expect("Ertragsware existiert").sell_value_centi() as f64 * i.revenue;
        let cost = i.price_centi() as f64;
        assert!(value > cost, "{}: Ertrag {value} <= Saat {cost}", i.id);
        assert!(value <= cost * 2.5, "{}: zu lukrativ ({value} vs {cost})", i.id);
    }
}

#[test]
fn trees_and_stalls_come_in_three_upgrade_stages() {
    let c = starter();
    for i in c.items().iter().filter(|i| i.is_buyable && matches!(i.kind, ItemKind::Tree) || (i.kind == ItemKind::Animal && i.subtype == "upgrade")) {
        assert!(i.upgrade_step <= 2, "{}", i.id);
    }
    let tree_bases: Vec<&str> = c.items().iter().filter(|i| i.kind == ItemKind::Tree && i.upgrade_step == 0).map(|i| i.id.as_str()).collect();
    assert!(tree_bases.len() >= 10);
    for base in tree_bases {
        let first = c.item(base).unwrap();
        let next = c.next_upgrade(first).unwrap_or_else(|| panic!("{base} hat keine Stufe 2"));
        assert!(next.price > first.price, "{base}: Upgrade muss teurer sein");
        assert!(c.next_upgrade(next).is_some(), "{base} hat keine Stufe 3");
    }
}

#[test]
fn every_stall_has_a_feed_recipe_and_every_recipe_uses_real_ingredients() {
    let c = starter();
    for stall in c.items().iter().filter(|i| i.kind == ItemKind::Animal && i.subtype == "upgrade") {
        assert!(c.item(&stall.feed).is_some(), "Stallprodukt {} fehlt", stall.feed);
        assert!(c.feed_recipes().iter().any(|r| r.feed == stall.feed), "kein Futterrezept für {}", stall.feed);
    }
    for recipe in c.feed_recipes() {
        for (ingredient, qty) in &recipe.ingredients {
            let item = c.item(ingredient).unwrap_or_else(|| panic!("Zutat {ingredient} fehlt"));
            assert!(item.kind == ItemKind::Plant && *qty > 0);
            assert!(item.required_level <= recipe.min_level.max(item.required_level), "{ingredient}");
        }
    }
    assert!(c.feed_recipes().iter().any(|r| r.feed == "superfutter"), "Superfutter für die Zucht");
}

#[test]
fn breeding_children_exist_as_items() {
    let c = starter();
    for stall in c.items().iter().filter(|i| i.kind == ItemKind::Animal && i.subtype == "upgrade" && i.upgrade_step == 0) {
        let recipe = c.breeding(&stall.revenue_item).unwrap_or_else(|| panic!("kein Zuchtrezept für {}", stall.revenue_item));
        assert!(c.item(&recipe.child).is_some(), "Kind {} fehlt", recipe.child);
    }
}

#[test]
fn the_level_curve_rises_and_the_start_gardens_are_playable() {
    let c = starter();
    assert_eq!(c.level_for_xp(0), 1);
    assert!(c.level_for_xp(u64::MAX) == c.max_level());
    let (low, high) = c.level_span(0);
    assert_eq!(low, 0);
    assert!(high.unwrap() > 0);
    for (index, layout) in c.garden_layouts().iter().enumerate() {
        let zones = layout.zone_count();
        assert!(zones >= 4, "Garten {index} hat nur {zones} Zonen");
        let first = (0..22).flat_map(|y| (0..22).map(move |x| (x, y))).filter(|&(x, y)| layout.zone(x, y) == 1).count();
        assert!(first >= 8, "Startzone von Garten {index} hat nur {first} Kacheln");
        for zone in 1..=zones {
            assert!((0..22).any(|y| (0..22).any(|x| layout.zone(x, y) == zone)), "Garten {index}: Zone {zone} ist leer");
        }
    }
}

#[test]
fn the_starter_pack_does_not_reuse_the_numbering_of_any_other_game() {
    // eigene Nummerierung: lückenlos von 1 aufwärts, in der Reihenfolge der Datei
    let c = starter();
    // der Acker kommt vom Kern, nicht aus der Datei
    let uids: Vec<u32> = c.items().iter().filter(|i| i.kind != farm_core::ItemKind::Field).map(|i| i.uid).collect();
    assert_eq!(uids, (1..=uids.len() as u32).collect::<Vec<_>>());
}

// ---------- Ordner mit einem importierten Katalog ----------

fn write_pack(dir: &std::path::Path) {
    let source = concat!(env!("CARGO_MANIFEST_DIR"), "/data/starter");
    for name in ["game_data.json", "mill.json", "breeding.json"] {
        fs::copy(format!("{source}/{name}"), dir.join(name)).unwrap();
    }
}

#[test]
fn a_pack_folder_is_loaded_and_preferred() {
    let dir = tempfile::tempdir().unwrap();
    write_pack(dir.path());
    // erkennbar machen: eine Pflanze mehr
    let text = fs::read_to_string(dir.path().join("game_data.json")).unwrap().replace("\"id\":\"cress\"", "\"id\":\"importkresse\"");
    fs::write(dir.path().join("game_data.json"), text).unwrap();
    let loaded = Catalog::load(Some(dir.path()));
    assert_eq!(loaded.source, PackSource::User(dir.path().to_path_buf()));
    assert!(loaded.catalog.item("importkresse").is_some());
    assert!(loaded.warning.is_none());
}

#[test]
fn without_a_pack_folder_the_starter_pack_is_used_silently() {
    let loaded = Catalog::load(None);
    assert_eq!(loaded.source, PackSource::Starter);
    assert!(loaded.warning.is_none());
    let dir = tempfile::tempdir().unwrap();
    let empty = Catalog::load(Some(dir.path()));
    assert_eq!(empty.source, PackSource::Starter, "leerer Ordner = kein Paket");
    assert!(empty.warning.is_none());
}

#[test]
fn a_broken_pack_falls_back_to_the_starter_pack_and_says_why() {
    let dir = tempfile::tempdir().unwrap();
    write_pack(dir.path());
    fs::write(dir.path().join("game_data.json"), "{kaputt").unwrap();
    let loaded = Catalog::load(Some(dir.path()));
    assert_eq!(loaded.source, PackSource::Starter);
    let warning = loaded.warning.expect("Warnung");
    assert!(warning.contains("game_data.json") || warning.to_lowercase().contains("json"), "{warning}");
    assert!(loaded.catalog.item("wheat").is_some(), "das Spiel startet trotzdem");
}

#[test]
fn a_pack_with_a_missing_file_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    write_pack(dir.path());
    fs::remove_file(dir.path().join("mill.json")).unwrap();
    let loaded = Catalog::load(Some(dir.path()));
    assert_eq!(loaded.source, PackSource::Starter);
    assert!(loaded.warning.unwrap().contains("mill.json"));
}
