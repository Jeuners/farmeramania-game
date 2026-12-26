//! Statistik des Spielers. Sie wird zentral in `apply` aus den entstandenen Ereignissen und der
//! Münzdifferenz fortgeschrieben, nicht in den einzelnen Aktionen; so bleibt sie vollständig, auch
//! wenn neue Kommandos dazukommen.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::Event;

/// Laufende Zähler eines Spielstands (alle Geldwerte in Hundertsteln).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stats {
    /// Gepflanzte Pflanzen, Bäume und Tiere/Ställe (Deko zählt mit, Äcker nicht).
    #[serde(default)]
    pub planted: u64,
    /// Geerntete Menge je Ware (Lager-Kennung der Ernte).
    #[serde(default)]
    pub harvested: BTreeMap<String, u64>,
    /// Verkaufte Menge je Ware.
    #[serde(default)]
    pub sold: BTreeMap<String, u64>,
    /// Einnahmen aus Verkäufen und Frachtaufträgen.
    #[serde(default)]
    pub coins_earned_centi: u64,
    /// Ausgaben (Pflanzen, Upgrades, Zonen, Gärten, Waren).
    #[serde(default)]
    pub coins_spent_centi: u64,
    /// Gelieferte Frachtaufträge.
    #[serde(default)]
    pub freight_done: u64,
    /// Abgeschlossene Zuchten (gezählt, wenn das Jungtier fertig ist).
    #[serde(default)]
    pub bred: u64,
    /// Erfahrung, die der Spieler insgesamt gesammelt hat.
    #[serde(default)]
    pub xp_centi_gained: u64,
    /// Fertige Kreuzungen in der Saatstube (auch doppelte).
    #[serde(default)]
    pub crosses: u64,
    /// Davon neue Sorten.
    #[serde(default)]
    pub varieties_found: u64,
    /// Schleifen der Sortenschau: Bronze, Silber, Gold.
    #[serde(default)]
    pub medals: [u64; 3],
}

impl Stats {
    /// Neue Statistik nach einem Kommando. `coins_*` und `xp_*` sind die Werte vor und nach dem
    /// Kommando (ohne Starthilfe); Ausgaben ergeben sich aus der Differenz zu den Einnahmen.
    pub(crate) fn recorded(&self, events: &[Event], coins: (u64, u64), xp: (u64, u64)) -> Stats {
        let mut next = self.clone();
        let mut earned = 0u64;
        for event in events {
            match event {
                Event::Planted { item, .. } if item != crate::FIELD_ID => next.planted += 1,
                Event::Harvested { yield_item, yield_count, .. } if *yield_count > 0 => {
                    *next.harvested.entry(yield_item.clone()).or_insert(0) += u64::from(*yield_count);
                }
                Event::Sold { item, quantity, coins_centi } => {
                    *next.sold.entry(item.clone()).or_insert(0) += u64::from(*quantity);
                    earned += coins_centi;
                }
                Event::FreightDelivered { reward_centi, .. } => {
                    next.freight_done += 1;
                    earned += reward_centi;
                }
                Event::BreedFinished { .. } => next.bred += 1,
                Event::CrossFinished { variety, refund_centi, .. } => {
                    next.crosses += 1;
                    next.varieties_found += u64::from(variety.is_some());
                    earned += refund_centi;
                }
                Event::ShowJudged { medal: Some(m), reward_centi, .. } => {
                    next.medals[*m as usize] += 1;
                    earned += reward_centi;
                }
                _ => {}
            }
        }
        let (coins_before, coins_after) = coins;
        next.coins_earned_centi += earned;
        next.coins_spent_centi += (coins_before + earned).saturating_sub(coins_after);
        next.xp_centi_gained += xp.1.saturating_sub(xp.0);
        next
    }
}
