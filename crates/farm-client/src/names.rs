//! Deutsche Anzeigenamen für Kennungen (Pflanzen, Bäume, Tiere, Deko, Waren). Die Tabelle `data/names_de.tsv`
//! ist eigene Arbeit; Stufen („_upgrade_2“, „_1“) werden als „Stufe N“ angehängt, Unbekanntes bekommt
//! eine lesbare Ersatzform statt einer Kennung.

use std::collections::HashMap;
use std::sync::OnceLock;

const TABLE: &str = include_str!("../data/names_de.tsv");

fn table() -> &'static HashMap<&'static str, &'static str> {
    static MAP: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    MAP.get_or_init(|| TABLE.lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once('\t')).collect())
}

/// Zusätzliche Namen aus einem importierten Katalog-Paket (`names_de.tsv` im Paket-Ordner), einmal beim Start geladen.
static EXTRA: OnceLock<HashMap<String, &'static str>> = OnceLock::new();

/// Liest zusätzliche Namen (gleiches Format wie die eingebaute Tabelle). Gibt die Zahl der Einträge zurück; fehlt die
/// Datei oder wurde schon geladen, ändert sich nichts. Namen aus der eingebauten Tabelle haben Vorrang.
pub fn load_extra(path: &std::path::Path) -> usize {
    let Ok(text) = std::fs::read_to_string(path) else { return 0 };
    let map: HashMap<String, &'static str> = text
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once('\t'))
        .map(|(id, name)| (id.to_string(), &*Box::leak(name.trim().to_string().into_boxed_str())))
        .collect();
    let count = map.len();
    if EXTRA.set(map).is_err() {
        return 0;
    }
    count
}

/// Name aus der Tabelle (eingebaut oder importiert) für eine Basis-Kennung.
pub fn lookup(base: &str) -> Option<&'static str> {
    table().get(base).copied().or_else(|| EXTRA.get().and_then(|m| m.get(base).copied()))
}

/// Zerlegt „apple_2“ / „acai_upgrade_1“ in Basis und Stufe (Stufe 0 = Grundstufe, Anzeige ab 2).
fn split_stage(id: &str) -> (&str, u32) {
    if let Some(base) = id.strip_suffix("_upgrade_0") {
        return (base, 0);
    }
    for marker in ["_upgrade_", "_"] {
        if let Some((base, n)) = id.rsplit_once(marker) {
            if let Ok(n) = n.parse::<u32>() {
                if n >= 1 && lookup(base).is_some() {
                    return (base, n);
                }
            }
        }
    }
    (id, 0)
}

/// „weizenfeld_x“ → „Weizenfeld x“: Ersatzform für Unbekanntes.
fn fallback(base: &str) -> String {
    let spaced = base.replace('_', " ");
    let mut chars = spaced.chars();
    chars.next().map(|c| c.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default()
}

pub fn display_name(id: &str) -> String {
    if farm_core::variety_line(id).is_some() {
        return "Prachtexemplar deiner Sorte".to_string(); // Name der Sorte kennt nur der Spielstand
    }
    if let Some(name) = lookup(id) {
        return name.to_string();
    }
    let (base, stage) = split_stage(id);
    let name = lookup(base).map_or_else(|| fallback(base), str::to_string);
    if stage >= 1 { format!("{name} · Stufe {}", stage + 1) } else { name }
}

/// Was ein Baum trägt; im Katalog haben Baum und Frucht dieselbe Kennung.
const FRUITS: [(&str, &str); 12] = [
    ("apple", "Apfel"),
    ("apricot", "Aprikose"),
    ("cherry", "Kirsche"),
    ("fig", "Feige"),
    ("hazelnut", "Haselnuss"),
    ("lemon", "Zitrone"),
    ("olive", "Olive"),
    ("orange", "Orange"),
    ("peach", "Pfirsich"),
    ("pear", "Birne"),
    ("plum", "Pflaume"),
    ("walnut", "Walnuss"),
];

/// Name als Ware (Ernte, Lager, Aufträge): „Apfel“ statt „Apfelbaum“.
pub fn ware_name(id: &str) -> String {
    FRUITS.iter().find(|(tree, _)| *tree == id).map_or_else(|| display_name(id), |(_, fruit)| (*fruit).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use farm_core::{Catalog, ItemKind};

    #[test]
    fn known_ids_get_german_names() {
        assert_eq!(display_name("wheat"), "Weizen");
        assert_eq!(display_name("cress"), "Kresse");
        assert_eq!(display_name("chicken_upgrade_0"), "Huhn");
        assert_eq!(display_name("fountain"), "Springbrunnen");
    }

    #[test]
    fn every_tree_has_a_fruit_name_of_its_own() {
        let catalog = Catalog::embedded().unwrap();
        for tree in catalog.items().iter().filter(|i| i.kind == ItemKind::Tree) {
            let ware = &tree.revenue_item;
            assert_ne!(ware_name(ware), display_name(ware), "{ware} heißt als Ware wie der Baum");
        }
        assert_eq!(ware_name("wheat"), "Weizen");
    }

    #[test]
    fn extra_names_from_a_pack_are_found_but_never_override_the_built_in_ones() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("names_de.tsv");
        std::fs::write(&file, "# Kommentar\nzzz_importpflanze\tImportpflanze\nwheat\tFALSCH\n").unwrap();
        assert_eq!(load_extra(&dir.path().join("fehlt.tsv")), 0, "fehlende Datei ist kein Fehler");
        assert_eq!(load_extra(&file), 2);
        assert_eq!(display_name("zzz_importpflanze"), "Importpflanze");
        assert_eq!(display_name("wheat"), "Weizen", "eingebaute Namen haben Vorrang");
        assert_eq!(load_extra(&file), 0, "nur einmal");
    }

    #[test]
    fn stages_are_appended() {
        assert_eq!(display_name("apple_1"), "Apfelbaum · Stufe 2");
        assert_eq!(display_name("cow_upgrade_2"), "Kuh · Stufe 3");
    }

    #[test]
    fn unknown_ids_get_a_readable_fallback() {
        assert_eq!(display_name("mystery_thing"), "Mystery thing");
        assert_eq!(display_name(""), "");
    }

    #[test]
    fn the_table_is_well_formed() {
        let mut seen = std::collections::HashSet::new();
        for line in TABLE.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
            let (id, name) = line.split_once('\t').unwrap_or_else(|| panic!("keine Tabulator-Trennung: {line}"));
            assert!(!id.is_empty() && !name.trim().is_empty(), "{line}");
            assert!(seen.insert(id), "doppelte Kennung {id}");
        }
    }

    #[test]
    fn every_item_a_player_can_buy_has_a_german_name() {
        let catalog = Catalog::embedded().unwrap();
        let mut missing = Vec::new();
        for item in catalog.items() {
            let visible = item.is_buyable && !item.is_event_item && !item.is_dev_only;
            let relevant = match item.kind {
                ItemKind::Plant | ItemKind::Tree | ItemKind::Vanity => true,
                ItemKind::Animal => item.subtype == "upgrade",
                _ => false,
            };
            if visible && relevant {
                let (base, _) = split_stage(&item.id);
                if lookup(base).is_none() && lookup(&item.id).is_none() {
                    missing.push(item.id.clone());
                }
            }
        }
        assert!(missing.is_empty(), "ohne deutschen Namen: {missing:?}");
    }

    #[test]
    fn every_ware_a_buyable_plant_or_tree_yields_has_a_german_name() {
        let catalog = Catalog::embedded().unwrap();
        let mut missing = std::collections::BTreeSet::new();
        for item in catalog.items().iter().filter(|i| matches!(i.kind, ItemKind::Plant | ItemKind::Tree) && i.is_buyable && !i.is_event_item) {
            let good = if item.revenue_item.is_empty() { &item.id } else { &item.revenue_item };
            let (base, _) = split_stage(good);
            if lookup(base).is_none() && lookup(good).is_none() {
                missing.insert(good.clone());
            }
        }
        assert!(missing.is_empty(), "Waren ohne deutschen Namen: {missing:?}");
    }
}
