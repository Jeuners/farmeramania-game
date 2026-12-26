//! Der Helfer erfüllt den offenen Frachtauftrag selbstständig. Er rechnet nichts am Spielstand,
//! sondern schlägt nur das nächste normale Kommando vor; `apply` prüft es wie jedes andere.
//! Dadurch gelten für ihn dieselben Regeln (Münzen, Level, Platz) wie für den Spieler, und er läuft
//! offline wie online gleich. Die Funktion ist rein und deterministisch (kein Zufall, keine Uhr).

use crate::{can_place, Catalog, Command, Currency, GameState, Item, ItemKind, PlotStatus, Timestamp};

/// Längste Pause, nach der der Helfer spätestens wieder nachsieht (Sekunden).
const MAX_RETRY_SECS: u64 = 300;

/// Nächster Schritt des Helfers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// Das auszuführende Kommando; `None` = jetzt nichts zu tun (warten oder blockiert).
    pub command: Option<Command>,
    /// Kurzer deutscher Statustext. Er nennt Waren und Tiere mit ihrer Kennung; ein Client kann sie
    /// über `subject` durch den Anzeigenamen ersetzen (`note.replace(subject, name)`).
    pub note: String,
    /// Kennung der Ware oder des Items, um das es in `note` geht.
    pub subject: Option<String>,
    /// Frühestens nach so vielen Sekunden lohnt sich die nächste Prüfung (1 bis 300).
    pub retry_after_secs: u64,
}

impl Step {
    fn act(command: Command, note: String, subject: &str) -> Self {
        Self { command: Some(command), note, subject: Some(subject.to_string()), retry_after_secs: 1 }
    }

    fn idle(note: impl Into<String>, subject: Option<&str>, retry_after_secs: u64) -> Self {
        Self { command: None, note: note.into(), subject: subject.map(str::to_string), retry_after_secs: retry_after_secs.clamp(1, MAX_RETRY_SECS) }
    }
}

/// Was für eine einzelne fehlende Ware zu tun ist.
enum Need {
    Do(Step),
    /// Es wächst genug heran; Sekunden bis zur nächsten Reife.
    Wait { secs: u64, ware: String },
    Blocked(Step),
}

/// Welches Kommando bringt den Auftrag als Nächstes voran?
pub fn next_step(state: &GameState, catalog: &Catalog, now: Timestamp) -> Step {
    let Some(order) = state.freight.order.as_ref() else {
        return Step::idle("kein Auftrag", None, MAX_RETRY_SECS);
    };
    // Fertiges Mühlenfutter zählt schon, auch wenn es noch nicht im Spielstand verbucht ist.
    let (view, _) = state.settle(catalog, now);
    let missing: Vec<(&str, u32)> = order
        .lines
        .iter()
        .filter_map(|(id, need)| {
            let stock = crate::freight_have(&view, id);
            (stock < *need).then(|| (id.as_str(), need - stock))
        })
        .collect();
    if missing.is_empty() {
        return Step::act(Command::FreightDeliver, "liefert den Auftrag".into(), "");
    }
    let (mut waits, mut blocked) = (Vec::new(), Vec::new());
    for (ware, short) in missing {
        if crate::variety_line(ware).is_some() {
            // Prachtexemplare entstehen nur bei der Ernte der Sorte; das plant der Spieler selbst
            blocked.push(Step::idle("braucht ein Prachtexemplar (Sorte selbst ernten)", Some(ware), MAX_RETRY_SECS));
            continue;
        }
        match ware_need(&view, catalog, now, ware, short) {
            Need::Do(step) => return step,
            Need::Wait { secs, ware } => waits.push((secs, ware)),
            Need::Blocked(step) => blocked.push(step),
        }
    }
    if let Some((secs, ware)) = waits.into_iter().min_by_key(|(secs, _)| *secs) {
        return Step::idle(format!("wartet auf {ware} ({})", format_wait(secs)), Some(&ware), secs);
    }
    blocked.into_iter().next().unwrap_or_else(|| Step::idle("kein Auftrag", None, MAX_RETRY_SECS))
}

fn format_wait(secs: u64) -> String {
    if secs < 60 { "wenige Sekunden".to_string() } else { format!("{} min", secs.div_ceil(60)) }
}

/// Lager-Kennung dessen, was das Item bei der Ernte liefert.
fn yield_id(item: &Item) -> &str {
    if item.revenue_item.is_empty() { &item.id } else { &item.revenue_item }
}

fn yield_count(item: &Item) -> u32 {
    item.revenue.round().max(0.0) as u32
}

fn ware_need(state: &GameState, catalog: &Catalog, now: Timestamp, ware: &str, short: u32) -> Need {
    let producers: Vec<_> = state
        .garden
        .plots
        .iter()
        .filter_map(|plot| catalog.item(&plot.item).map(|item| (plot, item)))
        .filter(|(_, item)| item.is_harvestable() && yield_count(item) > 0 && yield_id(item) == ware)
        .collect();
    if let Some((plot, _)) = producers.iter().find(|(plot, item)| PlotStatus::of(plot, item, now) == PlotStatus::Ready) {
        return Need::Do(Step::act(Command::Harvest { x: plot.x, y: plot.y }, format!("erntet {ware}"), ware));
    }
    let growing: Vec<(u64, u32)> = producers
        .iter()
        .filter_map(|(plot, item)| PlotStatus::remaining_secs(plot, item, now).map(|secs| (secs, yield_count(item))))
        .collect();
    let expected: u32 = growing.iter().map(|(_, n)| n).sum();
    let soonest = growing.iter().map(|(secs, _)| *secs).min();
    if expected >= short {
        return Need::Wait { secs: soonest.unwrap_or(1), ware: ware.to_string() };
    }
    if let Some((plot, item)) = producers.iter().find(|(plot, item)| PlotStatus::of(plot, item, now) == PlotStatus::Hungry) {
        return feed_or_wait(state, catalog, now, plot.x, plot.y, item);
    }
    match plant_step(state, catalog, ware) {
        Some(step) if step.command.is_some() => Need::Do(step),
        Some(step) => Need::Blocked(step),
        None if soonest.is_some() => Need::Wait { secs: soonest.unwrap_or(1), ware: ware.to_string() },
        None => Need::Blocked(Step::idle(format!("kann {ware} nicht anbauen"), Some(ware), MAX_RETRY_SECS)),
    }
}

/// Hungriger Stall: füttern, Futter in der Mühle herstellen oder auf Futter warten.
fn feed_or_wait(state: &GameState, catalog: &Catalog, now: Timestamp, x: u8, y: u8, stable: &Item) -> Need {
    let animal = stable.id.as_str();
    if state.feed.get(&stable.feed).copied().unwrap_or(0) > 0 {
        return Need::Do(Step::act(Command::Feed { x, y }, format!("füttert {animal}"), animal));
    }
    let level = state.level(catalog);
    let in_mill = state.mill.queue.iter().filter_map(|id| catalog.feed_recipe(*id)).any(|r| r.feed == stable.feed);
    if in_mill {
        let secs = state.mill.queue.first().and_then(|id| catalog.feed_recipe(*id)).map_or(1, |r| (state.mill.started_at + u64::from(r.seconds)).saturating_sub(now).max(1));
        return Need::Wait { secs, ware: stable.feed.clone() };
    }
    let recipe = catalog.feed_recipes().iter().find(|r| {
        r.feed == stable.feed
            && r.min_level <= level
            && r.ingredients.iter().all(|(name, amount)| state.inventory.get(name).copied().unwrap_or(0) >= *amount)
    });
    match recipe {
        Some(r) if state.mill.queue.len() < catalog.mill_queue_size() => {
            Need::Do(Step::act(Command::MillQueue { recipe: r.id }, format!("mahlt Futter für {animal}"), animal))
        }
        _ => Need::Blocked(Step::idle(format!("braucht Futter für {animal}"), Some(animal), MAX_RETRY_SECS)),
    }
}

/// Pflanzt das passende Item aufs erste freie Feld. `None` = es gibt nichts, was die Ware anbaut.
fn plant_step(state: &GameState, catalog: &Catalog, ware: &str) -> Option<Step> {
    let level = state.level(catalog);
    let layout = state.garden.layout;
    let mut seeds: Vec<&Item> = catalog
        .items()
        .iter()
        .filter(|i| matches!(i.kind, ItemKind::Plant | ItemKind::Tree))
        .filter(|i| yield_count(i) > 0 && yield_id(i) == ware)
        .filter(|i| i.is_buyable && i.currency == Currency::Coins && !i.is_event_item && !i.is_dev_only)
        .filter(|i| i.upgrade_step == 0 && i.required_level <= level && i.allowed_in(layout))
        .collect();
    seeds.sort_by(|a, b| a.price_centi().cmp(&b.price_centi()).then(a.growth_secs.total_cmp(&b.growth_secs)).then_with(|| a.id.cmp(&b.id)));
    let seed = *seeds.first()?;
    if state.coins < seed.price_centi() {
        return Some(Step::idle("braucht Münzen", Some(&seed.id), MAX_RETRY_SECS));
    }
    match free_spot(state, catalog, &seed.id) {
        Some((x, y)) => Some(Step::act(Command::Plant { item: seed.id.clone(), x, y }, format!("pflanzt {}", seed.id), &seed.id)),
        None => Some(Step::idle("kein Platz", Some(&seed.id), MAX_RETRY_SECS)),
    }
}

/// Erstes passendes freies Feld, Zeile für Zeile (so wächst alles dicht beieinander). Saat geht zuerst auf
/// leere Äcker; erst wenn keiner frei ist, auf Wiese (dort wird ein Acker mit angelegt).
fn free_spot(state: &GameState, catalog: &Catalog, item_id: &str) -> Option<(u8, u8)> {
    let empty_field = state
        .garden
        .plots
        .iter()
        .filter(|p| p.item == crate::FIELD_ID)
        .map(|p| (p.x, p.y))
        .filter(|&(x, y)| can_place(state, catalog, item_id, x, y).is_ok())
        .min_by_key(|&(x, y)| (y, x));
    if empty_field.is_some() {
        return empty_field;
    }
    (0..22u8)
        .flat_map(|y| (0..22u8).map(move |x| (x, y)))
        .find(|&(x, y)| can_place(state, catalog, item_id, x, y).is_ok())
}
