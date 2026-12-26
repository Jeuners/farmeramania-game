//! Saatstube (ab Level 50): zwei Pflanzen kreuzen, eigene Sorten sammeln, benennen und pflanzen.
//! Sorten sind rein optisch: sie wachsen und tragen wie ihre Mutterpflanze. Alles ist deterministisch
//! (Zufall aus Zählern im Spielstand, Zeit von außen), damit ein Server dasselbe rechnet.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::genome::{self, Genome, Rng};
use crate::{ActionError, Catalog, Currency, Event, GameState, Item, ItemKind, Timestamp};

/// Ab diesem Level gibt es die Saatstube.
pub const SEEDLAB_LEVEL: u32 = 50;
/// Höchstens so viele Sorten im Sortenbuch (laufende Kreuzungen zählen mit).
pub const BOOK_SIZE: usize = 60;
/// Waren je Elternteil (die erste, geschenkte Kreuzung braucht nur eine).
pub const WARES_PER_PARENT: u32 = 5;
/// Kürzeste und längste Dauer einer Kreuzung in Sekunden.
const MIN_CROSS_SECS: u32 = 3_600;
const MAX_CROSS_SECS: u32 = 6 * 3_600;
/// Längster Sortenname in Zeichen.
pub const NAME_MAX: usize = 24;

/// Erfahrung (ganze Punkte, ohne Prototyp-Faktor).
/// Abgestimmt mit der Simulation `tests/seedlab_balance.rs` (Anteil der Saatstube an den XP von Level 50 bis 100).
const CROSS_XP: u64 = 600;
const CROSS_XP_PER_GENERATION: u64 = 50;
const CROSS_XP_MAX: u64 = 1_200;
const NEW_TRAIT_XP: u64 = 1_500;
const NEW_HUE_XP: u64 = 300;
const FIRST_HARVEST_XP: u64 = 500;
/// So oft würfelt eine Kreuzung neu, wenn eine schon bekannte Sorte herauskäme.
const DUPLICATE_RETRIES: u32 = 8;

/// Ein Elternteil: eine Katalogpflanze oder eine eigene Sorte.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Parent {
    Plant(String),
    Variety(u32),
}

/// Eine gezüchtete Sorte im Sortenbuch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Variety {
    pub id: u32,
    /// Katalogpflanze der Mutterlinie: so wächst, kostet und trägt die Sorte.
    pub base: String,
    /// Eigener Name; `None` = der Client bildet ihn aus Farbe und Pflanze („Rote Riesen-Melone“).
    #[serde(default)]
    pub name: Option<String>,
    pub genome: Genome,
    pub generation: u8,
    pub parents: (Parent, Parent),
    pub bred_at: Timestamp,
    #[serde(default)]
    pub harvested: u32,
    /// Prachtexemplare (für die Sortenschau); entstehen bei der Ernte.
    #[serde(default)]
    pub showpieces: u32,
    /// Gewonnene Schleifen: Bronze, Silber, Gold.
    #[serde(default)]
    pub medals: [u32; 3],
}

/// Eine laufende Kreuzung. Alles, was das Ergebnis bestimmt, steht schon beim Start fest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrossJob {
    pub mother: Parent,
    pub father: Parent,
    pub base: String,
    pub mother_genome: Genome,
    pub father_genome: Genome,
    pub generation: u8,
    pub level: u32,
    pub seed: u64,
    pub started_at: Timestamp,
    pub seconds: u32,
    pub cost_centi: u64,
}

impl CrossJob {
    pub fn ready_at(&self) -> Timestamp {
        self.started_at + u64::from(self.seconds)
    }
}

/// Zustand der Saatstube im Spielstand.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seedlab {
    #[serde(default)]
    pub varieties: Vec<Variety>,
    #[serde(default)]
    pub jobs: Vec<CrossJob>,
    #[serde(default)]
    pub next_id: u32,
    /// Zählt jeden Kreuzungsstart; Grundlage des Zufalls.
    #[serde(default)]
    pub seq: u64,
    /// Schon gezüchtete Merkmale (`Genome::trait_keys`).
    #[serde(default)]
    pub found: BTreeSet<String>,
    /// Die erste Kreuzung ist geschenkt.
    #[serde(default)]
    pub gift_used: bool,
    #[serde(default)]
    pub show: crate::show::Show,
}

impl Seedlab {
    pub fn variety(&self, id: u32) -> Option<&Variety> {
        self.varieties.iter().find(|v| v.id == id)
    }

    fn variety_mut(&mut self, id: u32) -> Option<&mut Variety> {
        self.varieties.iter_mut().find(|v| v.id == id)
    }
}

/// Wie viele Kreuzungen gleichzeitig laufen können.
pub fn cross_slots(level: u32) -> usize {
    match level {
        l if l >= 80 => 3,
        l if l >= 65 => 2,
        l if l >= SEEDLAB_LEVEL => 1,
        _ => 0,
    }
}

/// Was ab einem Level neu ist (für Banner und Meldungen).
pub fn unlocks_at(level: u32) -> &'static [&'static str] {
    match level {
        50 => &["Saatstube: eigene Sorten kreuzen", "Sortenschau alle 20 Stunden"],
        55 => &["Muster: gestreift, gesprenkelt, zweifarbig"],
        60 => &["Größe: klein bis Riese"],
        65 => &["zweiter Kreuzungsplatz"],
        70 => &["Duft", "Schau-Thema Duftgarten"],
        75 => &["Nachtglanz", "Nachtschau"],
        80 => &["dritter Kreuzungsplatz"],
        85 => &["Schmetterlinge"],
        90 => &["Goldschimmer", "Goldene Schau"],
        95 => &["Sorten in Frachtaufträgen"],
        100 => &["Titel Saatmeister", "Denkmal am Bahnhof"],
        _ => &[],
    }
}

/// Ereignisse für alle Freischaltungen zwischen zwei Levels (ausschließlich `from`, einschließlich `to`).
pub(crate) fn unlock_events(from: u32, to: u32) -> Vec<Event> {
    (from + 1..=to)
        .flat_map(|level| unlocks_at(level).iter().map(move |what| Event::Unlocked { level, what: (*what).to_string() }))
        .collect()
}

/// Ware, die die Ernte einer Pflanze ins Lager legt.
pub(crate) fn ware_of(item: &Item) -> &str {
    if item.revenue_item.is_empty() { &item.id } else { &item.revenue_item }
}

/// Darf diese Katalogpflanze in die Saatstube?
pub fn is_breedable(item: &Item) -> bool {
    item.kind == ItemKind::Plant && item.is_buyable && item.currency == Currency::Coins && !item.is_event_item && !item.is_dev_only && item.revenue > 0.0
}

/// Ein aufgelöstes Elternteil.
struct Resolved<'a> {
    base: &'a Item,
    genome: Genome,
    generation: u8,
}

fn resolve<'a>(state: &GameState, catalog: &'a Catalog, parent: &Parent, level: u32) -> Result<Resolved<'a>, ActionError> {
    match parent {
        Parent::Plant(id) => {
            let item = catalog.item(id).ok_or(ActionError::UnknownItem)?;
            if !is_breedable(item) {
                return Err(ActionError::NotABreedablePlant);
            }
            if item.required_level > level {
                return Err(ActionError::LevelTooLow { required: item.required_level, current: level });
            }
            Ok(Resolved { base: item, genome: Genome::of_plant(&item.id), generation: 0 })
        }
        Parent::Variety(id) => {
            let variety = state.seedlab.variety(*id).ok_or(ActionError::UnknownVariety)?;
            let item = catalog.item(&variety.base).ok_or(ActionError::UnknownItem)?;
            Ok(Resolved { base: item, genome: variety.genome, generation: variety.generation })
        }
    }
}

/// Was eine Kreuzung kostet und wie lange sie dauert (für Kern und Anzeige gleich).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrossQuote {
    /// Waren je Lager-Kennung (beide Eltern zusammengezählt).
    pub wares: Vec<(String, u32)>,
    pub coins_centi: u64,
    pub seconds: u32,
    pub generation: u8,
    pub gift: bool,
}

/// Preis einer Kreuzung, ohne den Spielstand zu ändern. Fehler wie beim Start (außer Lager und Münzen).
pub fn quote(state: &GameState, catalog: &Catalog, mother: &Parent, father: &Parent) -> Result<CrossQuote, ActionError> {
    let level = state.level(catalog);
    if level < SEEDLAB_LEVEL {
        return Err(ActionError::LevelTooLow { required: SEEDLAB_LEVEL, current: level });
    }
    let (m, f) = (resolve(state, catalog, mother, level)?, resolve(state, catalog, father, level)?);
    let generation = m.generation.max(f.generation).saturating_add(1);
    let gift = !state.seedlab.gift_used;
    let per_parent = if gift { 1 } else { WARES_PER_PARENT };
    let mut wares: Vec<(String, u32)> = Vec::new();
    for ware in [ware_of(m.base), ware_of(f.base)] {
        match wares.iter_mut().find(|(id, _)| id == ware) {
            Some((_, n)) => *n += per_parent,
            None => wares.push((ware.to_string(), per_parent)),
        }
    }
    let coins_centi = if gift { 0 } else { 200_00 + 10 * (m.base.price_centi() + f.base.price_centi()) + 150_00 * u64::from(generation) };
    let longest = m.base.growth_secs.max(f.base.growth_secs).round() as u32;
    Ok(CrossQuote { wares, coins_centi, seconds: longest.clamp(MIN_CROSS_SECS, MAX_CROSS_SECS), generation, gift })
}

/// Kreuzung starten.
pub(crate) fn start(state: &mut GameState, catalog: &Catalog, now: Timestamp, mother: &Parent, father: &Parent) -> Result<Vec<Event>, ActionError> {
    let level = state.level(catalog);
    if level < SEEDLAB_LEVEL {
        return Err(ActionError::LevelTooLow { required: SEEDLAB_LEVEL, current: level });
    }
    if state.seedlab.jobs.len() >= cross_slots(level) {
        return Err(ActionError::CrossSlotsFull);
    }
    if state.seedlab.varieties.len() + state.seedlab.jobs.len() >= BOOK_SIZE {
        return Err(ActionError::BookFull);
    }
    let q = quote(state, catalog, mother, father)?;
    for (ware, need) in &q.wares {
        if state.inventory.get(ware).copied().unwrap_or(0) < *need {
            return Err(ActionError::MissingGoods { item: ware.clone() });
        }
    }
    if state.coins < q.coins_centi {
        return Err(ActionError::NotEnoughCoins);
    }
    let (m, f) = (resolve(state, catalog, mother, level)?, resolve(state, catalog, father, level)?);
    let (base, mother_genome, father_genome) = (m.base.id.clone(), m.genome, f.genome);
    for (ware, need) in &q.wares {
        crate::action::take_stock(state, ware, *need);
    }
    state.coins -= q.coins_centi;
    let lab = &mut state.seedlab;
    lab.seq += 1;
    lab.gift_used = true;
    let parents_key = format!("{mother:?}|{father:?}");
    let seed = lab.seq.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ genome::hash_text(&parents_key);
    let job = CrossJob {
        mother: mother.clone(),
        father: father.clone(),
        base,
        mother_genome,
        father_genome,
        generation: q.generation,
        level,
        seed,
        started_at: now,
        seconds: q.seconds,
        cost_centi: q.coins_centi,
    };
    let ready_at = job.ready_at();
    lab.jobs.push(job);
    Ok(vec![Event::CrossStarted { ready_at, gift: q.gift }])
}

/// Schließt fertige Kreuzungen ab (aus `GameState::settle`).
pub(crate) fn settle(state: &mut GameState, now: Timestamp, events: &mut Vec<Event>) {
    let (done, waiting): (Vec<CrossJob>, Vec<CrossJob>) = std::mem::take(&mut state.seedlab.jobs).into_iter().partition(|j| j.ready_at() <= now);
    state.seedlab.jobs = waiting;
    let mut done = done;
    done.sort_by_key(CrossJob::ready_at);
    for job in done {
        let lab = &mut state.seedlab;
        let known = |g: &Genome| lab.varieties.iter().any(|v| v.base == job.base && v.genome == *g);
        let mut rng = Rng::new(job.seed);
        let mut child = genome::cross(&job.mother_genome, &job.father_genome, job.generation, job.level, &mut rng);
        for _ in 0..DUPLICATE_RETRIES {
            if !known(&child) {
                break;
            }
            child = genome::cross(&job.mother_genome, &job.father_genome, job.generation, job.level, &mut rng);
        }
        let mut xp = (CROSS_XP + CROSS_XP_PER_GENERATION * u64::from(job.generation)).min(CROSS_XP_MAX);
        if known(&child) {
            let refund = job.cost_centi / 2;
            state.coins += refund;
            state.xp_centi += xp * 100;
            events.push(Event::CrossFinished { variety: None, new_traits: Vec::new(), duplicate: true, xp_centi: xp * 100, refund_centi: refund });
            continue;
        }
        let new_traits: Vec<String> = child.trait_keys().into_iter().filter(|k| !lab.found.contains(k)).collect();
        for key in &new_traits {
            xp += if key.starts_with("hue:") { NEW_HUE_XP } else { NEW_TRAIT_XP };
            lab.found.insert(key.clone());
        }
        lab.next_id += 1;
        let id = lab.next_id;
        let bred_at = job.ready_at();
        lab.varieties.push(Variety {
            id,
            base: job.base,
            name: None,
            genome: child,
            generation: job.generation,
            parents: (job.mother, job.father),
            bred_at,
            harvested: 0,
            showpieces: 0,
            medals: [0; 3],
        });
        state.xp_centi += xp * 100;
        events.push(Event::CrossFinished { variety: Some(id), new_traits, duplicate: false, xp_centi: xp * 100, refund_centi: 0 });
    }
}

/// Sorte pflanzen: wie Saat der Mutterpflanze, das Beet merkt sich die Sorte.
pub(crate) fn plant(state: &mut GameState, catalog: &Catalog, now: Timestamp, variety: u32, x: u8, y: u8) -> Result<Vec<Event>, ActionError> {
    let v = state.seedlab.variety(variety).ok_or(ActionError::UnknownVariety)?;
    let base = catalog.item(&v.base).ok_or(ActionError::UnknownItem)?;
    let level = state.level(catalog);
    if level < base.required_level {
        return Err(ActionError::LevelTooLow { required: base.required_level, current: level });
    }
    crate::action::sow(state, catalog, now, base, x, y, Some(variety))
}

/// Ernte eines Sortenbeets: Zähler, erste Ernte (XP) und Prachtexemplare.
pub(crate) fn on_harvest(state: &mut GameState, variety: Option<u32>) -> Vec<Event> {
    let Some(v) = variety.and_then(|id| state.seedlab.variety_mut(id)) else { return Vec::new() };
    v.harvested += 1;
    let mut events = Vec::new();
    let id = v.id;
    let every = if v.genome.size == genome::Size::Giant { 2 } else { 3 };
    if v.harvested.is_multiple_of(every) {
        v.showpieces += 1;
        events.push(Event::Showpiece { variety: id });
    }
    if v.harvested == 1 {
        state.xp_centi += FIRST_HARVEST_XP * 100;
        events.push(Event::VarietyFirstHarvest { variety: id, xp_centi: FIRST_HARVEST_XP * 100 });
    }
    events
}

/// Bereinigt einen Sortennamen: Leerraum zusammenfassen, nur Buchstaben (auch Umlaute), Ziffern, Leerzeichen, `-`, `'`
/// und `.`; höchstens `NAME_MAX` Zeichen. Leer = automatischer Name (`None`).
pub fn clean_name(raw: &str) -> Result<Option<String>, ActionError> {
    let name = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return Ok(None);
    }
    let ok = name.chars().all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '\'' | '.'));
    if !ok || name.chars().count() > NAME_MAX {
        return Err(ActionError::InvalidName);
    }
    Ok(Some(name))
}

pub(crate) fn rename(state: &mut GameState, variety: u32, name: &str) -> Result<Vec<Event>, ActionError> {
    let clean = clean_name(name)?;
    let v = state.seedlab.variety_mut(variety).ok_or(ActionError::UnknownVariety)?;
    v.name = clean;
    Ok(vec![Event::VarietyRenamed { variety }])
}

/// Sorte aus dem Sortenbuch streichen. Gepflanzte Beete wachsen weiter (dann als gewöhnliche Mutterpflanze).
pub(crate) fn discard(state: &mut GameState, variety: u32) -> Result<Vec<Event>, ActionError> {
    let index = state.seedlab.varieties.iter().position(|v| v.id == variety).ok_or(ActionError::UnknownVariety)?;
    state.seedlab.varieties.remove(index);
    Ok(vec![Event::VarietyDiscarded { variety }])
}
