//! Frachtaufträge des Zugs: Beim Halt hängt ein kleiner Auftrag am Wagen („3× Weizen, 2× Kresse“).
//! Wer liefert, bekommt mehr als den Marktwert plus XP; wer ablehnt, verliert nichts. Der Auftrag
//! ergibt sich deterministisch aus Zähler und Level, es läuft keine Uhr und nichts verfällt.

use serde::{Deserialize, Serialize};

use crate::{ActionError, Catalog, Event, GameState, ItemKind};

const MAX_LINES: u64 = 3;
const MIN_QUANTITY: u64 = 2;
const QUANTITY_SPAN: u64 = 5;
/// Aufschlag auf den Marktwert in Prozent.
const BONUS_PERCENT: u64 = 150;
/// XP-Anteil am Auftragswert in Prozent.
const XP_PERCENT: u64 = 25;
/// Nur Waren, die in höchstens dieser Zeit wachsen (der Auftrag soll erreichbar bleiben).
const MAX_GROWTH_SECS: f64 = 3.0 * 3600.0;
/// Ab diesem Level bestellt der Zug manchmal ein Prachtexemplar einer eigenen Sorte (doppelte Belohnung).
pub const VARIETY_FREIGHT_LEVEL: u32 = 95;
/// Etwa jeder vierte Auftrag hat dann eine Sorten-Zeile.
const VARIETY_FREIGHT_ONE_IN: u64 = 4;
/// Lager-Kennung einer Sorten-Zeile: `sorte:<id>`; geliefert werden Prachtexemplare der Sorte.
pub const VARIETY_LINE_PREFIX: &str = "sorte:";

/// Sorte einer Auftragszeile (`sorte:<id>`), sonst `None`.
pub fn variety_line(id: &str) -> Option<u32> {
    id.strip_prefix(VARIETY_LINE_PREFIX)?.parse().ok()
}

/// Wie viel der Spieler für eine Auftragszeile hat: Lagerbestand bzw. Prachtexemplare der Sorte.
pub fn freight_have(state: &GameState, id: &str) -> u32 {
    match variety_line(id) {
        Some(v) => state.seedlab.variety(v).map_or(0, |v| v.showpieces),
        None => state.inventory.get(id).copied().unwrap_or(0),
    }
}

/// Ein offener Auftrag: Waren (Lager-Kennung, Menge) und feste Belohnung.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Order {
    pub lines: Vec<(String, u32)>,
    pub reward_centi: u64,
    pub xp_centi: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Freight {
    pub order: Option<Order>,
    /// Zähler für den nächsten Auftrag (steigt beim Liefern und Ablehnen).
    #[serde(default)]
    pub seq: u64,
    #[serde(default)]
    pub delivered: u32,
}

/// Kleiner, fester Mischer (splitmix64): gleiche Eingabe, gleiche Zahl, überall.
fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Waren, die der Spieler schon anbauen kann (Lager-Kennung), sortiert und ohne Doppelte.
fn candidates(catalog: &Catalog, level: u32) -> Vec<String> {
    let mut goods: Vec<String> = catalog
        .items()
        .iter()
        .filter(|i| matches!(i.kind, ItemKind::Plant | ItemKind::Tree))
        .filter(|i| i.is_buyable && !i.is_event_item && !i.is_dev_only)
        .filter(|i| i.required_level <= level && i.revenue > 0.0 && i.growth_secs <= MAX_GROWTH_SECS)
        .map(|i| if i.revenue_item.is_empty() { i.id.clone() } else { i.revenue_item.clone() })
        .filter(|good| catalog.item(good).is_some_and(|g| g.is_sellable && g.sell_value_centi() > 0))
        .collect();
    goods.sort();
    goods.dedup();
    goods
}

pub(crate) fn request(state: &mut GameState, catalog: &Catalog) -> Result<Vec<Event>, ActionError> {
    if state.freight.order.is_some() {
        return Err(ActionError::FreightPending);
    }
    let goods = candidates(catalog, state.level(catalog));
    if goods.is_empty() {
        return Err(ActionError::NoFreightGoods);
    }
    let mut rng = mix(state.freight.seq ^ mix(u64::from(state.level(catalog))));
    let mut next = || {
        rng = mix(rng);
        rng
    };
    let wanted = 1 + next() % MAX_LINES;
    let mut lines: Vec<(String, u32)> = Vec::new();
    for _ in 0..wanted {
        let good = &goods[(next() % goods.len() as u64) as usize];
        if lines.iter().any(|(id, _)| id == good) {
            continue;
        }
        let quantity = (MIN_QUANTITY + next() % QUANTITY_SPAN) as u32;
        lines.push((good.clone(), quantity));
    }
    let worth: u64 = lines.iter().map(|(id, q)| catalog.item(id).map_or(0, |i| i.sell_value_centi()) * u64::from(*q)).sum();
    let mut reward_centi = worth * BONUS_PERCENT / 100;
    let level = state.level(catalog);
    if level >= VARIETY_FREIGHT_LEVEL && !state.seedlab.varieties.is_empty() && next().is_multiple_of(VARIETY_FREIGHT_ONE_IN) {
        let varieties = &state.seedlab.varieties;
        let pick = &varieties[(next() % varieties.len() as u64) as usize];
        lines.push((format!("{VARIETY_LINE_PREFIX}{}", pick.id), 1));
        reward_centi *= 2;
    }
    let xp_centi = reward_centi * XP_PERCENT / 100;
    state.freight.order = Some(Order { lines: lines.clone(), reward_centi, xp_centi });
    Ok(vec![Event::FreightOffered { lines, reward_centi, xp_centi }])
}

pub(crate) fn deliver(state: &mut GameState) -> Result<Vec<Event>, ActionError> {
    let order = state.freight.order.clone().ok_or(ActionError::NoFreight)?;
    if let Some((item, _)) = order.lines.iter().find(|(id, q)| freight_have(state, id) < *q) {
        return Err(ActionError::MissingGoods { item: item.clone() });
    }
    for (id, quantity) in &order.lines {
        if let Some(v) = variety_line(id).and_then(|v| state.seedlab.varieties.iter_mut().find(|x| x.id == v)) {
            v.showpieces -= quantity;
            continue;
        }
        let left = state.inventory.get(id).copied().unwrap_or(0) - quantity;
        if left == 0 {
            state.inventory.remove(id);
        } else {
            state.inventory.insert(id.clone(), left);
        }
    }
    state.coins += order.reward_centi;
    state.xp_centi += order.xp_centi;
    state.freight.order = None;
    state.freight.seq += 1;
    state.freight.delivered += 1;
    Ok(vec![Event::FreightDelivered { reward_centi: order.reward_centi, xp_centi: order.xp_centi }])
}

pub(crate) fn decline(state: &mut GameState) -> Result<Vec<Event>, ActionError> {
    if state.freight.order.take().is_none() {
        return Err(ActionError::NoFreight);
    }
    state.freight.seq += 1;
    Ok(vec![Event::FreightDeclined])
}
