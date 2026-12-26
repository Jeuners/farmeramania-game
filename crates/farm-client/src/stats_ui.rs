//! Statistikseite: Kennzahlen als Kacheln und die meistgeernteten Waren als Balken.

use std::collections::BTreeMap;

pub const CARD_W: f32 = 760.0;
pub const CARD_H: f32 = 560.0;

/// Die `n` größten Einträge (absteigend, bei Gleichstand nach Name), für die Balkenliste.
pub fn top(map: &BTreeMap<String, u64>, n: usize) -> Vec<(String, u64)> {
    let mut list: Vec<(String, u64)> = map.iter().map(|(k, v)| (k.clone(), *v)).collect();
    list.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    list.truncate(n);
    list
}

/// Anteil des Balkens 0..1 relativ zum größten Wert.
pub fn bar_fraction(value: u64, max: u64) -> f32 {
    if max == 0 { 0.0 } else { (value as f32 / max as f32).clamp(0.0, 1.0) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_top_list_is_sorted_by_amount_then_name_and_cut() {
        let map: BTreeMap<String, u64> = [("b", 5), ("a", 5), ("c", 9), ("d", 1)].into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        let t = top(&map, 3);
        assert_eq!(t, vec![("c".to_string(), 9), ("a".to_string(), 5), ("b".to_string(), 5)]);
        assert!(top(&BTreeMap::new(), 3).is_empty());
    }

    #[test]
    fn bars_are_relative_to_the_maximum() {
        assert_eq!(bar_fraction(5, 10), 0.5);
        assert_eq!(bar_fraction(0, 0), 0.0);
        assert_eq!(bar_fraction(20, 10), 1.0);
    }
}
