//! Auswahlliste der pflanzbaren Items (rechte Leiste). Reine Logik, ohne Zeichnen.

use farm_core::{Catalog, Currency, ItemKind};


#[derive(Debug, Clone, PartialEq)]
pub struct ShopItem {
    /// Item-ID bzw. Rezept-ID (Mühle).
    pub id: String,
    /// Bild im Atlas (bei Items = id, bei Futterrezepten der Futtertyp).
    pub icon: String,
    /// Zusatzzeile (Mühle: Zutaten).
    pub detail: String,
    /// Erlaubte Garten-Layouts (leer = überall).
    pub garden_filter: Vec<u32>,
    pub level: u32,
    pub price_centi: u64,
    pub minutes: u32,
    /// Kurzer Ertrag für die Karte („2× Weizen“); leer bei Deko, Rezepten und Waren.
    pub yield_text: String,
    /// Ware, die die Ernte ins Lager legt (für die Lagerzahl auf der Karte); leer ohne Ernte.
    pub ware: String,
}

/// Upgrade-Stufen (`apple_1`, `plum_2`, `x_upgrade_3`) sind Weiterentwicklungen, keine eigene Saat.
/// `x_upgrade_0` bleibt: für manche Bäume ist das die Grundstufe.
fn is_upgrade_variant(id: &str) -> bool {
    if let Some((_, n)) = id.rsplit_once("_upgrade_") {
        return n != "0";
    }
    id.rsplit_once('_').is_some_and(|(_, n)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

/// Anzeigename (deutsch), siehe `names`.
pub fn display_name(id: &str) -> String {
    crate::names::display_name(id)
}

/// "10m" bzw. "12h" (ab 2 Stunden), damit die Spalte schmal bleibt.
pub fn format_duration(minutes: u32) -> String {
    if minutes == 0 {
        String::new()
    } else if minutes < 60 {
        format!("{minutes}m")
    } else if minutes.is_multiple_of(60) {
        format!("{}h", minutes / 60)
    } else {
        format!("{}h {}m", minutes / 60, minutes % 60)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Seeds,
    Trees,
    Animals,
    Deco,
    Mill,
    Market,
}

pub const TABS: [Tab; 6] = [Tab::Seeds, Tab::Trees, Tab::Animals, Tab::Deco, Tab::Mill, Tab::Market];

impl Tab {
    pub fn label(self) -> &'static str {
        match self {
            Tab::Seeds => "Saat",
            Tab::Trees => "Bäume",
            Tab::Animals => "Tiere",
            Tab::Deco => "Deko",
            Tab::Mill => "Mühle",
            Tab::Market => "Markt",
        }
    }
}

/// Level ab 900 sind in den Daten Platzhalter für nicht erwerbbare Items.
const UNOBTAINABLE_LEVEL: u32 = 900;

/// In welchem Reiter taucht das Item auf (None = nicht kaufbar/nicht umgesetzt)?
pub fn tab_of(item: &farm_core::Item) -> Option<Tab> {
    let buyable = item.is_buyable
        && item.currency == Currency::Coins
        && !item.is_event_item
        && !item.is_dev_only
        && item.required_level < UNOBTAINABLE_LEVEL
        && !is_upgrade_variant(&item.id);
    if !buyable || !item.is_placeable() {
        return None;
    }
    Some(match item.kind {
        ItemKind::Field | ItemKind::Plant => Tab::Seeds,
        ItemKind::Tree => Tab::Trees,
        ItemKind::Animal => Tab::Animals,
        _ => Tab::Deco,
    })
}

/// Je Reiter eine Liste, nach Level und Preis sortiert.
pub fn build(catalog: &Catalog) -> Vec<Vec<ShopItem>> {
    TABS.iter()
        .map(|&tab| {
            match tab {
                Tab::Mill => return mill_rows(catalog),
                Tab::Market => return market_rows(catalog),
                _ => {}
            }
            let mut items: Vec<ShopItem> = catalog
                .items()
                .iter()
                .filter(|i| tab_of(i) == Some(tab))
                .map(|i| ShopItem {
                    id: i.id.clone(),
                    icon: i.id.clone(),
                    detail: String::new(),
                    garden_filter: i.garden_filter.clone(),
                    level: i.required_level,
                    price_centi: i.price_centi(),
                    minutes: (i.growth_secs / 60.0).round() as u32,
                    yield_text: yield_text(i),
                    ware: yield_ware(i),
                })
                .collect();
            // der Acker steht vorn im Reiter Saat, danach nach Level und Preis
            items.sort_by(|a, b| (a.id != farm_core::FIELD_ID, a.level, a.price_centi, &a.id).cmp(&(b.id != farm_core::FIELD_ID, b.level, b.price_centi, &b.id)));
            items
        })
        .collect()
}

/// Waren, die man für Münzen kaufen kann (Wasser); Klick kauft eine Packung.
fn market_rows(catalog: &Catalog) -> Vec<ShopItem> {
    let mut rows: Vec<ShopItem> = catalog
        .items()
        .iter()
        .filter(|i| matches!(i.kind, ItemKind::Other(_)) && i.is_buyable && i.currency == Currency::Coins && !i.is_event_item)
        .map(|i| ShopItem {
            id: i.id.clone(),
            icon: i.id.clone(),
            detail: format!("{} pro Stück", i.price_centi() / 100),
            garden_filter: Vec::new(),
            level: i.required_level,
            price_centi: i.price_centi(),
            minutes: 0,
            yield_text: String::new(),
            ware: String::new(),
        })
        .collect();
    rows.sort_by(|a, b| a.id.cmp(&b.id));
    rows
}

/// Ware, die eine Ernte dieses Items liefert (leer, wenn nicht erntbar).
fn yield_ware(item: &farm_core::Item) -> String {
    match (item.is_harvestable(), item.revenue_item.is_empty()) {
        (false, _) => String::new(),
        (true, true) => item.id.clone(),
        (true, false) => item.revenue_item.clone(),
    }
}

/// Ertrag je Ernte als Text: „2× Weizen“ (nur für erntbare Items).
fn yield_text(item: &farm_core::Item) -> String {
    if !item.is_harvestable() {
        return String::new();
    }
    let ware = if item.revenue_item.is_empty() { &item.id } else { &item.revenue_item };
    format!("{}× {}", item.revenue.round(), crate::names::ware_name(ware))
}

/// Nur die Einträge, die im Garten mit diesem Layout erlaubt sind.
pub fn visible_in(items: &[ShopItem], layout: usize) -> Vec<ShopItem> {
    items
        .iter()
        .filter(|i| i.garden_filter.is_empty() || i.garden_filter.iter().any(|&l| l as usize == layout))
        .cloned()
        .collect()
}

/// Futterrezepte der Mühle als Liste (Reiter „Mühle“).
fn mill_rows(catalog: &Catalog) -> Vec<ShopItem> {
    catalog
        .feed_recipes()
        .iter()
        .map(|r| ShopItem {
            id: r.id.to_string(),
            icon: r.feed.clone(),
            garden_filter: Vec::new(),
            detail: r.ingredients.iter().map(|(n, a)| format!("{a}x {n}")).collect::<Vec<_>>().join(", "),
            level: r.min_level,
            price_centi: 0,
            minutes: r.seconds.div_ceil(60),
            yield_text: String::new(),
            ware: String::new(),
        })
        .collect()
}

/// Kürzt auf höchstens `max` Zeichen und hängt „…“ an.
pub fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut short: String = text.chars().take(max.saturating_sub(1)).collect();
    short.push('…');
    short
}

/// Passt `text` in `max_w`: erst die Schriftgrößen aus `sizes` (absteigend) probieren, dann bei der kleinsten
/// mit „…“ kürzen. `measure(text, size)` liefert die Breite. Gibt (Text, Größe) zurück.
pub fn fit_text(text: &str, max_w: f32, sizes: &[f32], measure: impl Fn(&str, f32) -> f32) -> (String, f32) {
    if let Some(&size) = sizes.iter().find(|&&size| measure(text, size) <= max_w) {
        return (text.to_string(), size);
    }
    let size = sizes.last().copied().unwrap_or(14.0);
    let chars = text.chars().count();
    let cut = (1..chars).rev().map(|n| truncate(text, n)).find(|t| measure(t, size) <= max_w).unwrap_or_else(|| "…".to_string());
    (cut, size)
}

/// "m:ss" für Zeiten in Sekunden (Mühle).
pub fn format_clock(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(id: &str) -> Option<Tab> {
        let c = Catalog::embedded().unwrap();
        tab_of(c.item(id).unwrap())
    }

    #[test]
    fn the_field_is_the_first_card_of_the_seed_tab() {
        let c = Catalog::embedded().unwrap();
        let seeds = &build(&c)[0];
        assert_eq!(TABS[0], Tab::Seeds);
        assert_eq!(seeds[0].id, farm_core::FIELD_ID);
        assert!(seeds[0].yield_text.is_empty(), "ein Acker bringt selbst nichts");
        assert_eq!(tab(farm_core::FIELD_ID), Some(Tab::Seeds));
    }

    #[test]
    fn harvestable_cards_name_the_ware_for_the_stock_badge() {
        let c = Catalog::embedded().unwrap();
        let lists = build(&c);
        for (i, tab) in TABS.iter().enumerate() {
            let any_ware = lists[i].iter().any(|r| !r.ware.is_empty());
            let expect = matches!(tab, Tab::Seeds | Tab::Trees | Tab::Animals);
            assert_eq!(any_ware, expect, "{tab:?}");
        }
    }

    #[test]
    fn items_are_sorted_into_tabs() {
        assert_eq!(tab("wheat"), Some(Tab::Seeds));
        assert_eq!(tab("apple"), Some(Tab::Trees));
        assert_eq!(tab("rabbit_upgrade_0"), Some(Tab::Animals));
        assert_eq!(tab("fountain"), Some(Tab::Deco));
    }

    #[test]
    fn unavailable_items_are_hidden() {
        assert_eq!(tab("chicken"), None, "Stall-Tiere sind nicht umgesetzt");
        assert_eq!(tab("dung"), None, "Verbrauchsgüter sind nicht kaufbar");
        assert_eq!(tab("apple_1"), None, "Upgrade-Variante");
    }

    #[test]
    fn upgrade_variants_are_detected() {
        assert!(is_upgrade_variant("apple_1"));
        assert!(is_upgrade_variant("mulberry_upgrade_4"));
        assert!(!is_upgrade_variant("apple"));
        assert!(!is_upgrade_variant("mulberry_upgrade_0"));
        assert!(!is_upgrade_variant("wheat"));
    }

    #[test]
    fn items_are_hidden_in_gardens_where_they_are_not_allowed() {
        let item = |id: &str, filter: Vec<u32>| ShopItem {
            id: id.into(),
            icon: id.into(),
            detail: String::new(),
            garden_filter: filter,
            level: 1,
            price_centi: 0,
            minutes: 0,
            yield_text: String::new(),
            ware: String::new(),
        };
        let items = vec![item("wheat", vec![0, 1, 4]), item("deco", vec![]), item("tropic", vec![3, 6, 9])];
        let ids = |layout| visible_in(&items, layout).into_iter().map(|i| i.id).collect::<Vec<_>>();
        assert_eq!(ids(1), ["wheat", "deco"]);
        assert_eq!(ids(3), ["deco", "tropic"]);
    }

    #[test]
    fn long_text_is_truncated_with_ellipsis() {
        assert_eq!(truncate("kurz", 10), "kurz");
        assert_eq!(truncate("abcdefghij", 5), "abcd…");
    }

    /// Testmaß: jedes Zeichen ist halb so breit wie die Schriftgröße.
    fn half(s: &str, size: f32) -> f32 {
        s.chars().count() as f32 * size * 0.5
    }

    #[test]
    fn labels_shrink_before_they_are_cut_and_never_exceed_the_width() {
        assert_eq!(fit_text("Salat", 100.0, &[16.0, 14.0], half), ("Salat".to_string(), 16.0));
        // 13 Zeichen: 104 px bei 16, 91 px bei 14
        assert_eq!(fit_text("Gänseblümchen", 100.0, &[16.0, 14.0], half), ("Gänseblümchen".to_string(), 14.0));
        let (cut, size) = fit_text("Riesenmammutbaumsetzling", 100.0, &[16.0, 14.0], half);
        assert_eq!(size, 14.0);
        assert!(cut.ends_with('…') && half(&cut, size) <= 100.0, "{cut}");
        assert_eq!(fit_text("", 10.0, &[16.0], half), (String::new(), 16.0));
    }

    #[test]
    fn clock_format_is_minutes_and_seconds() {
        assert_eq!(format_clock(0), "0:00");
        assert_eq!(format_clock(185), "3:05");
    }

    #[test]
    fn names_and_durations_are_short() {
        assert_eq!(display_name("cow_upgrade_0"), "Kuh");
        assert_eq!(display_name("apple"), "Apfelbaum");
        assert_eq!(format_duration(0), "", "Deko hat keine Wachstumszeit");
        assert_eq!(format_duration(10), "10m");
        assert_eq!(format_duration(60), "1h");
        assert_eq!(format_duration(75), "1h 15m");
        assert_eq!(format_duration(200), "3h 20m", "nicht auf 3h abgerundet");
        assert_eq!(format_duration(720), "12h");
    }

}
