//! Mühlenzeile ohne Zeichnen: Zutaten-Plaketten mit Bestand/Bedarf, „herstellbar“ und Auswahl nach Breite.

use std::collections::BTreeMap;

pub const MILL_ROW_H: f32 = 76.0;
const CHIP_GAP: f32 = 6.0;
/// Größte angezeigte Bestandszahl; darüber steht „99+“.
const SHOWN_MAX: u32 = 99;

#[derive(Debug, Clone, PartialEq)]
pub struct IngredientChip {
    pub text: String,
    /// Bestand reicht für die Rezeptmenge.
    pub ok: bool,
}

/// Eine Plakette je Zutat: „2/3 Weizen“ (Bestand/Bedarf).
pub fn chips(ingredients: &[(String, u32)], stock: &BTreeMap<String, u32>, name: impl Fn(&str) -> String) -> Vec<IngredientChip> {
    ingredients
        .iter()
        .map(|(ware, need)| {
            let have = stock.get(ware).copied().unwrap_or(0);
            let shown = if have > SHOWN_MAX { format!("{SHOWN_MAX}+") } else { have.to_string() };
            IngredientChip { text: format!("{shown}/{need} {}", name(ware)), ok: have >= *need }
        })
        .collect()
}

pub fn craftable(chips: &[IngredientChip]) -> bool {
    !chips.is_empty() && chips.iter().all(|c| c.ok)
}

/// Wie viele Plaketten passen in `max_w`? (Breiten der Plaketten inklusive Innenabstand.) Mindestens 1.
pub fn fit_chips(widths: &[f32], max_w: f32) -> usize {
    let mut used = 0.0;
    let mut n = 0;
    for w in widths {
        let next = used + if n == 0 { 0.0 } else { CHIP_GAP } + w;
        if next > max_w {
            break;
        }
        used = next;
        n += 1;
    }
    n.max(1).min(widths.len())
}

pub const fn chip_gap() -> f32 {
    CHIP_GAP
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stock(pairs: &[(&str, u32)]) -> BTreeMap<String, u32> {
        pairs.iter().map(|(k, v)| (k.to_string(), *v)).collect()
    }
    fn ing(pairs: &[(&str, u32)]) -> Vec<(String, u32)> {
        pairs.iter().map(|(k, v)| (k.to_string(), *v)).collect()
    }

    #[test]
    fn chips_show_stock_over_need_and_mark_shortage() {
        let c = chips(&ing(&[("wheat", 2), ("oat", 1)]), &stock(&[("wheat", 5)]), |w| w.to_uppercase());
        assert_eq!(c[0], IngredientChip { text: "5/2 WHEAT".into(), ok: true });
        assert_eq!(c[1], IngredientChip { text: "0/1 OAT".into(), ok: false });
        assert!(!craftable(&c));
    }

    #[test]
    fn craftable_needs_every_ingredient_and_at_least_one() {
        let ok = chips(&ing(&[("a", 1)]), &stock(&[("a", 1)]), str::to_string);
        assert!(craftable(&ok));
        assert!(!craftable(&[]));
    }

    #[test]
    fn huge_stock_is_capped_in_the_label() {
        let c = chips(&ing(&[("a", 2)]), &stock(&[("a", 1234)]), str::to_string);
        assert_eq!(c[0].text, "99+/2 a");
    }

    #[test]
    fn fit_chips_counts_what_fits_but_never_zero() {
        assert_eq!(fit_chips(&[80.0, 80.0, 80.0], 260.0), 3);
        assert_eq!(fit_chips(&[80.0, 80.0, 80.0], 200.0), 2);
        assert_eq!(fit_chips(&[300.0, 80.0], 200.0), 1, "mindestens eine");
        assert_eq!(fit_chips(&[], 200.0), 0);
    }
}
