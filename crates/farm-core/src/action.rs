use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{Catalog, Currency, GameState, Garden, GrowthStage, Item, Plot, Timestamp};

/// Alles, was ein Spieler tun kann. Offline und online identisch: der Client schickt
/// Kommandos, der Kern (lokal oder auf dem Server) entscheidet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Command {
    Plant { item: String, x: u8, y: u8 },
    Harvest { x: u8, y: u8 },
    Sell { item: String, quantity: u32 },
    /// Entfernt ein Objekt ohne Erstattung.
    Remove { x: u8, y: u8 },
    /// Stall füttern (verbraucht Futter aus dem Mühlenlager).
    Feed { x: u8, y: u8 },
    /// Futterrezept in die Mühlen-Warteschlange stellen.
    MillQueue { recipe: u32 },
    /// Wartenden Auftrag (Platz ≥ 1) aus der Mühle nehmen; die Zutaten kommen zurück ins Lager.
    MillCancel { index: usize },
    /// Nächste Landzone des Gartens kaufen.
    UnlockZone,
    /// Einen weiteren Garten (Layout) kaufen.
    BuyGarden { layout: usize },
    /// Zu einem gekauften Garten wechseln.
    SwitchGarden { layout: usize },
    /// Objekt auf die nächste Upgrade-Stufe bringen.
    Upgrade { x: u8, y: u8 },
    /// Stall ausmisten (liefert Dünger).
    Clean { x: u8, y: u8 },
    /// Pflanze/Baum düngen (verbraucht 1 Dünger).
    Fertilize { x: u8, y: u8 },
    /// Pflanze/Baum gießen (verbraucht 1 Wasser).
    Water { x: u8, y: u8 },
    /// Verbrauchsware für Münzen kaufen (z. B. Wasser).
    BuyGoods { item: String, quantity: u32 },
    /// Zucht Stufe 1 starten: 4 gleiche Tiere + Superfutter.
    BreedStart { parent: String },
    /// Der Zug bringt einen Frachtauftrag (nur wenn keiner offen ist).
    FreightRequest,
    /// Offenen Auftrag aus dem Lager beliefern.
    FreightDeliver,
    /// Offenen Auftrag ablehnen (kostenlos).
    FreightDecline,
    /// Saatstube: zwei Pflanzen oder Sorten kreuzen.
    CrossStart { mother: crate::Parent, father: crate::Parent },
    /// Eigene Sorte säen (wie Saat der Mutterpflanze).
    PlantVariety { variety: u32, x: u8, y: u8 },
    /// Sorte umbenennen (leer = automatischer Name).
    VarietyRename { variety: u32, name: String },
    /// Sorte aus dem Sortenbuch streichen.
    VarietyDiscard { variety: u32 },
    /// Bis zu drei Sorten in der Sortenschau ausstellen.
    ShowEnter { entries: Vec<u32> },
    /// Dorf-Anzeigen über eigene Erfolge an oder aus (online).
    SetVillageNews { on: bool },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Event {
    Planted { item: String, x: u8, y: u8, cost_centi: u64 },
    Harvested { item: String, yield_item: String, yield_count: u32, xp_centi: u64 },
    Sold { item: String, quantity: u32, coins_centi: u64 },
    LevelUp { level: u32 },
    Removed { item: String, x: u8, y: u8 },
    Fed { item: String, x: u8, y: u8 },
    MillQueued { recipe: u32 },
    MillFinished { feed: String, amount: u32 },
    MillCancelled { recipe: u32 },
    ZoneUnlocked { zone: u8, cost_centi: u64 },
    GardenBought { layout: usize, cost_centi: u64 },
    GardenSwitched { layout: usize },
    Upgraded { from: String, to: String },
    Cleaned { item: String, dung: u32 },
    Fertilized { item: String, x: u8, y: u8 },
    Watered { item: String, x: u8, y: u8 },
    GoodsBought { item: String, quantity: u32, cost_centi: u64 },
    BreedStarted { parent: String },
    BreedFinished { child: String },
    FreightOffered { lines: Vec<(String, u32)>, reward_centi: u64, xp_centi: u64 },
    FreightDelivered { reward_centi: u64, xp_centi: u64 },
    FreightDeclined,
    /// Starthilfe, wenn der Spieler sonst nicht mehr weiterspielen könnte.
    RescueGrant { coins_centi: u64 },
    /// Mit diesem Level ist etwas Neues freigeschaltet (Saatstube, Merkmale …).
    Unlocked { level: u32, what: String },
    CrossStarted { ready_at: Timestamp, gift: bool },
    /// Kreuzung fertig: neue Sorte (oder eine, die es schon gab: dann halbe Münzen zurück).
    CrossFinished { variety: Option<u32>, new_traits: Vec<String>, duplicate: bool, xp_centi: u64, refund_centi: u64 },
    VarietyFirstHarvest { variety: u32, xp_centi: u64 },
    /// Bei der Ernte ist ein Prachtexemplar für die Schau entstanden.
    Showpiece { variety: u32 },
    VarietyRenamed { variety: u32 },
    VarietyDiscarded { variety: u32 },
    ShowJudged { theme: crate::Theme, score: u8, medal: Option<u8>, reward_centi: u64, xp_centi: u64, per_entry: Vec<(u32, u8)> },
    VillageNewsSet { on: bool },
}

#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum ActionError {
    #[error("unbekanntes Item")]
    UnknownItem,
    #[error("Item kann nicht gepflanzt werden")]
    NotPlantable,
    #[error("Item ist nicht mit Münzen kaufbar")]
    NotPurchasable,
    #[error("Level {required} nötig, aktuell {current}")]
    LevelTooLow { required: u32, current: u32 },
    #[error("nicht genug Münzen")]
    NotEnoughCoins,
    #[error("Fläche ist nicht bebaubar")]
    NotBuildable,
    #[error("es gibt keine höhere Stufe")]
    NoUpgrade,
    #[error("kein Dünger im Lager")]
    NoDung,
    #[error("das lässt sich nicht düngen")]
    NotFertilizable,
    #[error("kein Wasser im Lager")]
    NoWater,
    #[error("schon gegossen")]
    AlreadyWatered,
    #[error("der Zuchtplatz ist belegt")]
    BreedBusy,
    #[error("es liegt schon ein Frachtauftrag vor")]
    FreightPending,
    #[error("es gibt keinen Frachtauftrag")]
    NoFreight,
    #[error("für dein Level gibt es noch keine Fracht")]
    NoFreightGoods,
    #[error("für den Auftrag fehlt: {item}")]
    MissingGoods { item: String },
    #[error("schon gedüngt")]
    AlreadyFertilized,
    #[error("schon erntereif")]
    AlreadyReady,
    #[error("hier gibt es nichts auszumisten")]
    AlreadyClean,
    #[error("Server: {0}")]
    Server(String),
    #[error("das passt nicht in diesen Garten")]
    WrongGarden,
    #[error("diesen Garten besitzt du schon")]
    GardenOwned,
    #[error("diesen Garten besitzt du nicht")]
    GardenNotOwned,
    #[error("unbekannter Garten")]
    UnknownGarden,
    #[error("mehr Gärten sind nicht möglich")]
    NoMoreGardens,
    #[error("du bist schon in diesem Garten")]
    AlreadyHere,
    #[error("Zone {zone} ist noch nicht freigeschaltet")]
    ZoneLocked { zone: u8 },
    #[error("alle Zonen sind schon freigeschaltet")]
    NoMoreZones,
    #[error("Fläche ist belegt")]
    Occupied,
    #[error("hier ist nichts")]
    NothingThere,
    #[error("das kann man nicht ernten")]
    NotHarvestable,
    #[error("noch nicht erntereif")]
    NotReady,
    #[error("Item ist nicht verkäuflich")]
    NotSellable,
    #[error("nicht genug im Lager")]
    NotEnoughStock,
    #[error("ungültige Menge")]
    InvalidQuantity,
    #[error("der Stall ist hungrig: erst füttern")]
    NeedsFeeding,
    #[error("kein Futter im Lager")]
    NoFeed,
    #[error("der Stall ist schon gefüttert")]
    AlreadyFed,
    #[error("das ist kein Stall")]
    NotAStable,
    #[error("unbekanntes Rezept")]
    UnknownRecipe,
    #[error("die Mühle ist voll")]
    QueueFull,
    #[error("nicht genug Zutaten")]
    NotEnoughIngredients,
    #[error("der laufende Auftrag lässt sich nicht abbrechen")]
    MillJobRunning,
    #[error("diesen Auftrag gibt es nicht")]
    NoMillJob,
    #[error("alle Kreuzungsplätze sind belegt")]
    CrossSlotsFull,
    #[error("das Sortenbuch ist voll: erst eine Sorte verwerfen")]
    BookFull,
    #[error("diese Sorte gibt es nicht")]
    UnknownVariety,
    #[error("diese Pflanze lässt sich nicht kreuzen")]
    NotABreedablePlant,
    #[error("Name: nur Buchstaben, Ziffern, Leerzeichen, - ' . und höchstens 24 Zeichen")]
    InvalidName,
    #[error("nächste Sortenschau in {}", crate::show::format_wait(*secs))]
    ShowCooldown { secs: u64 },
    #[error("jede Sorte braucht ein Prachtexemplar (entsteht bei der Ernte)")]
    NoShowpiece,
    #[error("eine bis drei verschiedene Sorten ausstellen")]
    InvalidEntries,
}

/// XP pro Ernte in Hundertsteln (mit Prototyp-Skalierung) für einen Spieler auf `level`; für Anzeigen und die Ernte.
/// Bäume bekommen nur `TREE_XP_FACTOR` davon, ab `LATE_GAME_LEVEL` gilt zusätzlich `LATE_GAME_XP_FACTOR`.
pub fn harvest_xp_centi(item: &Item, level: u32) -> u64 {
    let tree = if item.kind == crate::ItemKind::Tree { TREE_XP_FACTOR } else { 1.0 };
    let late = if level >= LATE_GAME_LEVEL { LATE_GAME_XP_FACTOR } else { 1.0 };
    (item.xp * 100.0 * XP_MULTIPLIER * tree * late).round().max(0.0) as u64
}

/// Ab diesem Level bringt die Ernte weniger XP (mit der Saatstube kommt eine zweite Quelle).
pub const LATE_GAME_LEVEL: u32 = 50;
/// Ohne Dämpfung schaffte ein aktiver Spieler Level 50 → 100 in neun Tagen (Simulation `seedlab_balance`), die
/// Saatstube trug kaum etwas bei. Mit einem Viertel dauert es wie geplant einige Wochen. Entscheidung vom 2026-10-23.
pub const LATE_GAME_XP_FACTOR: f64 = 0.25;

/// Bäume liefern ohne Neusäen immer wieder; voll gerechnet brachten sie je Stunde und Feld bis zu viermal so viele XP
/// wie späte Pflanzen (Orange 138/h, Lavendel 36/h). Mit 40 % liegen sie etwa gleichauf: XP kommen aus aktivem Säen,
/// Bäume bringen vor allem Waren. Entscheidung vom 2026-10-23.
pub const TREE_XP_FACTOR: f64 = 0.4;

/// Preis der Zone `zone` in Hundertsteln: 150 Münzen x Zonennummer².
pub fn zone_price_centi(zone: u8) -> u64 {
    150_00 * u64::from(zone) * u64::from(zone)
}

/// Grundpreis der weiteren Gärten in Münzen; der n-te Kauf kostet das n·(n+1)/2-fache (6.000, 18.000, 36.000, 60.000).
const GARDEN_BASE_PRICE: u64 = 6_000;
/// So viele Gärten kann man dazukaufen (mit dem ersten zusammen fünf).
const GARDENS_TO_BUY: usize = 4;

/// Preis des nächsten Gartens, wenn man schon `owned` besitzt; `None` = Maximum erreicht.
pub fn garden_price_centi(owned: usize) -> Option<u64> {
    let nth = (1..=GARDENS_TO_BUY).contains(&owned).then_some(owned as u64)?;
    Some(GARDEN_BASE_PRICE * (nth * (nth + 1) / 2) * 100)
}

/// Futter pro Fütterung.
const FEED_PER_FEEDING: u32 = 1;

/// Faktor auf alle Erfahrungswerte des Katalogs, damit ein Level-Aufstieg früh im Spiel Minuten statt Tage dauert.
pub const XP_MULTIPLIER: f64 = 50.0;

/// Unterhalb dieses Guthabens kann man die billigste Saat nicht mehr kaufen.
const RESCUE_GRANT_CENTI: u64 = 10_00;

/// Wendet ein Kommando an und liefert den NEUEN Zustand; der alte bleibt unverändert.
pub fn apply(
    state: &GameState,
    catalog: &Catalog,
    now: Timestamp,
    command: &Command,
) -> Result<(GameState, Vec<Event>), ActionError> {
    // Zuerst fertige Mühlenaufträge abschließen, damit jede Aktion den aktuellen Stand sieht.
    let (settled, mut events) = state.settle(catalog, now);
    let level_before = state.level(catalog); // vor der Mühle/Zucht, damit auch deren XP ein Level-Up melden
    let mut next = settled;
    events.extend(match command {
        Command::Plant { item, x, y } => plant(&mut next, catalog, now, item, *x, *y)?,
        Command::Harvest { x, y } => harvest(&mut next, catalog, now, *x, *y)?,
        Command::Sell { item, quantity } => sell(&mut next, catalog, item, *quantity)?,
        Command::Remove { x, y } => remove(&mut next, catalog, now, *x, *y)?,
        Command::Feed { x, y } => feed(&mut next, catalog, now, *x, *y)?,
        Command::MillQueue { recipe } => mill_queue(&mut next, catalog, now, *recipe)?,
        Command::MillCancel { index } => crate::mill::cancel(&mut next, catalog, *index)?,
        Command::UnlockZone => unlock_zone(&mut next, catalog)?,
        Command::BuyGarden { layout } => buy_garden(&mut next, catalog, *layout)?,
        Command::SwitchGarden { layout } => switch_garden(&mut next, *layout)?,
        Command::Upgrade { x, y } => upgrade(&mut next, catalog, *x, *y)?,
        Command::Clean { x, y } => clean(&mut next, catalog, *x, *y)?,
        Command::Fertilize { x, y } => fertilize(&mut next, catalog, now, *x, *y)?,
        Command::Water { x, y } => water(&mut next, catalog, now, *x, *y)?,
        Command::BuyGoods { item, quantity } => buy_goods(&mut next, catalog, item, *quantity)?,
        Command::BreedStart { parent } => breed_start(&mut next, catalog, now, parent)?,
        Command::FreightRequest => crate::freight::request(&mut next, catalog)?,
        Command::FreightDeliver => crate::freight::deliver(&mut next)?,
        Command::FreightDecline => crate::freight::decline(&mut next)?,
        Command::CrossStart { mother, father } => crate::seedlab::start(&mut next, catalog, now, mother, father)?,
        Command::PlantVariety { variety, x, y } => crate::seedlab::plant(&mut next, catalog, now, *variety, *x, *y)?,
        Command::VarietyRename { variety, name } => crate::seedlab::rename(&mut next, *variety, name)?,
        Command::VarietyDiscard { variety } => crate::seedlab::discard(&mut next, *variety)?,
        Command::ShowEnter { entries } => crate::show::enter(&mut next, catalog, now, entries)?,
        Command::SetVillageNews { on } => {
            next.settings.village_news = *on;
            vec![Event::VillageNewsSet { on: *on }]
        }
    });
    let level_after = next.level(catalog);
    if level_after > level_before {
        events.push(Event::LevelUp { level: level_after });
        events.extend(crate::seedlab::unlock_events(level_before, level_after));
    }
    next.stats = state.stats.recorded(&events, (state.coins, next.coins), (state.xp_centi, next.xp_centi));
    if is_stuck(&next, catalog) {
        next.coins += RESCUE_GRANT_CENTI;
        events.push(Event::RescueGrant { coins_centi: RESCUE_GRANT_CENTI });
    }
    Ok((next, events))
}

/// Festgefahren: kein Geld für Saat (und, ohne leeren Acker, für einen Acker), nichts wächst, nichts im Lager.
fn is_stuck(state: &GameState, catalog: &Catalog) -> bool {
    let only_fields = state.garden.plots.iter().all(|p| p.item == crate::FIELD_ID);
    let field_cost = if state.garden.plots.is_empty() { catalog.item(crate::FIELD_ID).map_or(0, Item::price_centi) } else { 0 };
    state.coins < catalog.cheapest_seed_centi() + field_cost
        && only_fields
        && state.inventory.is_empty()
        && state.feed.is_empty()
        && state.mill.queue.is_empty()
}

fn plant(
    state: &mut GameState,
    catalog: &Catalog,
    now: Timestamp,
    item_id: &str,
    x: u8,
    y: u8,
) -> Result<Vec<Event>, ActionError> {
    let item = catalog.item(item_id).ok_or(ActionError::UnknownItem)?;
    if !item.is_placeable() {
        return Err(ActionError::NotPlantable);
    }
    if !item.is_buyable || item.currency != Currency::Coins {
        return Err(ActionError::NotPurchasable);
    }
    let current = state.level(catalog);
    if current < item.required_level {
        return Err(ActionError::LevelTooLow { required: item.required_level, current });
    }
    let cost = item.price_centi();
    if item.is_sown() {
        return sow(state, catalog, now, item, x, y, None);
    }
    if state.coins < cost {
        return Err(ActionError::NotEnoughCoins);
    }
    check_placement(state, catalog, item, x, y)?;

    state.coins -= cost;
    state.garden.plots.push(Plot { item: item.id.clone(), x, y, planted_at: now, ..Plot::default() });
    Ok(vec![Event::Planted { item: item.id.clone(), x, y, cost_centi: cost }])
}

/// Wohin die Saat kommt: auf einen vorhandenen leeren Acker oder auf einen neuen, der mit angelegt wird.
enum SowSpot {
    Field(usize),
    NewField,
}

/// Wo `seed` an (x, y) gesät würde. Ein anderes Objekt oder ein bestellter Acker: `Occupied`.
fn sow_spot(state: &GameState, catalog: &Catalog, seed: &Item, x: u8, y: u8) -> Result<SowSpot, ActionError> {
    if !seed.allowed_in(state.garden.layout) {
        return Err(ActionError::WrongGarden);
    }
    match plot_index_at(state, catalog, x, y) {
        Some(index) if state.garden.plots[index].item == crate::FIELD_ID => Ok(SowSpot::Field(index)),
        Some(_) => Err(ActionError::Occupied),
        None => {
            let field = catalog.item(crate::FIELD_ID).ok_or(ActionError::UnknownItem)?;
            check_placement(state, catalog, field, x, y)?;
            Ok(SowSpot::NewField)
        }
    }
}

/// Säen (`variety`: eigene Sorte aus der Saatstube). Auf freier Wiese wird in derselben Aktion ein Acker angelegt
/// (Kosten: Saat + Acker).
pub(crate) fn sow(state: &mut GameState, catalog: &Catalog, now: Timestamp, seed: &Item, x: u8, y: u8, variety: Option<u32>) -> Result<Vec<Event>, ActionError> {
    let spot = sow_spot(state, catalog, seed, x, y)?;
    let field = catalog.item(crate::FIELD_ID).ok_or(ActionError::UnknownItem)?;
    let field_cost = if matches!(spot, SowSpot::NewField) { field.price_centi() } else { 0 };
    let cost = seed.price_centi();
    if state.coins < cost + field_cost {
        return Err(ActionError::NotEnoughCoins);
    }
    state.coins -= cost + field_cost;
    let mut events = Vec::new();
    let index = match spot {
        SowSpot::Field(index) => index,
        SowSpot::NewField => {
            state.garden.plots.push(Plot { item: field.id.clone(), x, y, planted_at: now, ..Plot::default() });
            events.push(Event::Planted { item: field.id.clone(), x, y, cost_centi: field_cost });
            state.garden.plots.len() - 1
        }
    };
    let plot = &mut state.garden.plots[index];
    *plot = Plot { item: seed.id.clone(), x: plot.x, y: plot.y, planted_at: now, variety, ..Plot::default() };
    events.push(Event::Planted { item: seed.id.clone(), x: plot.x, y: plot.y, cost_centi: cost });
    Ok(events)
}

/// Nimmt `amount` einer Ware aus dem Lager (der Aufrufer hat den Bestand geprüft).
pub(crate) fn take_stock(state: &mut GameState, ware: &str, amount: u32) {
    let left = state.inventory.get(ware).copied().unwrap_or(0).saturating_sub(amount);
    if left == 0 {
        state.inventory.remove(ware);
    } else {
        state.inventory.insert(ware.to_string(), left);
    }
}

/// Setzt das Beet zurück auf einen leeren Acker (nach der Ernte oder beim Entfernen der Saat).
fn clear_to_field(plot: &mut Plot, now: Timestamp) {
    *plot = Plot { item: crate::FIELD_ID.to_string(), x: plot.x, y: plot.y, planted_at: now, ..Plot::default() };
}

fn harvest(
    state: &mut GameState,
    catalog: &Catalog,
    now: Timestamp,
    x: u8,
    y: u8,
) -> Result<Vec<Event>, ActionError> {
    let index = plot_index_at(state, catalog, x, y).ok_or(ActionError::NothingThere)?;
    let plot = &state.garden.plots[index];
    let item = catalog.item(&plot.item).ok_or(ActionError::UnknownItem)?;
    if !item.is_harvestable() {
        return Err(ActionError::NotHarvestable);
    }
    let start = if item.needs_feed() {
        plot.fed_at.ok_or(ActionError::NeedsFeeding)?
    } else {
        plot.planted_at
    };
    if GrowthStage::at(start, now, plot.growth_secs(item)) != GrowthStage::Ready {
        return Err(ActionError::NotReady);
    }

    let yield_count = item.revenue.round().max(0.0) as u32;
    let xp_centi = harvest_xp_centi(item, state.level(catalog));
    let yield_item = if item.revenue_item.is_empty() { item.id.clone() } else { item.revenue_item.clone() };
    let item_id = item.id.clone();
    let variety = plot.variety;

    if item.needs_feed() {
        state.garden.plots[index].fed_at = None; // Stall ist wieder hungrig
        state.garden.plots[index].dirty = true;
    } else if item.regrows() {
        state.garden.plots[index].planted_at = now;
        state.garden.plots[index].fertilized = false;
        state.garden.plots[index].watered = false;
    } else if item.is_sown() {
        clear_to_field(&mut state.garden.plots[index], now); // der Acker bleibt liegen
    } else {
        state.garden.plots.remove(index);
    }
    state.xp_centi += xp_centi;
    if yield_count > 0 {
        *state.inventory.entry(yield_item.clone()).or_insert(0) += yield_count;
    }
    let mut events = vec![Event::Harvested { item: item_id, yield_item, yield_count, xp_centi }];
    events.extend(crate::seedlab::on_harvest(state, variety));
    Ok(events)
}

fn feed(state: &mut GameState, catalog: &Catalog, now: Timestamp, x: u8, y: u8) -> Result<Vec<Event>, ActionError> {
    let index = plot_index_at(state, catalog, x, y).ok_or(ActionError::NothingThere)?;
    let plot = &state.garden.plots[index];
    let item = catalog.item(&plot.item).ok_or(ActionError::UnknownItem)?;
    if !item.needs_feed() {
        return Err(ActionError::NotAStable);
    }
    if plot.fed_at.is_some() {
        return Err(ActionError::AlreadyFed);
    }
    let stock = state.feed.get(&item.feed).copied().unwrap_or(0);
    if stock < FEED_PER_FEEDING {
        return Err(ActionError::NoFeed);
    }
    let (item_id, feed_type) = (item.id.clone(), item.feed.clone());
    if stock == FEED_PER_FEEDING {
        state.feed.remove(&feed_type);
    } else {
        state.feed.insert(feed_type, stock - FEED_PER_FEEDING);
    }
    state.garden.plots[index].fed_at = Some(now);
    Ok(vec![Event::Fed { item: item_id, x: state.garden.plots[index].x, y: state.garden.plots[index].y }])
}

fn mill_queue(state: &mut GameState, catalog: &Catalog, now: Timestamp, recipe_id: u32) -> Result<Vec<Event>, ActionError> {
    let recipe = catalog.feed_recipe(recipe_id).ok_or(ActionError::UnknownRecipe)?;
    let current = state.level(catalog);
    if current < recipe.min_level {
        return Err(ActionError::LevelTooLow { required: recipe.min_level, current });
    }
    if state.mill.queue.len() >= catalog.mill_queue_size() {
        return Err(ActionError::QueueFull);
    }
    let has_all = recipe.ingredients.iter().all(|(name, amount)| state.inventory.get(name).copied().unwrap_or(0) >= *amount);
    if !has_all {
        return Err(ActionError::NotEnoughIngredients);
    }
    for (name, amount) in &recipe.ingredients {
        let left = state.inventory.get(name).copied().unwrap_or(0) - amount;
        if left == 0 {
            state.inventory.remove(name);
        } else {
            state.inventory.insert(name.clone(), left);
        }
    }
    if state.mill.queue.is_empty() {
        state.mill.started_at = now; // leere Mühle: Uhr startet jetzt, nicht rückwirkend
    }
    state.mill.queue.push(recipe.id);
    Ok(vec![Event::MillQueued { recipe: recipe.id }])
}

fn upgrade(state: &mut GameState, catalog: &Catalog, x: u8, y: u8) -> Result<Vec<Event>, ActionError> {
    let index = plot_index_at(state, catalog, x, y).ok_or(ActionError::NothingThere)?;
    let item = catalog.item(&state.garden.plots[index].item).ok_or(ActionError::UnknownItem)?;
    let next = catalog.next_upgrade(item).ok_or(ActionError::NoUpgrade)?;
    let current = state.level(catalog);
    if current < next.required_level {
        return Err(ActionError::LevelTooLow { required: next.required_level, current });
    }
    if !next.is_buyable || next.currency != Currency::Coins {
        return Err(ActionError::NotPurchasable);
    }
    let cost = next.price_centi();
    if state.coins < cost {
        return Err(ActionError::NotEnoughCoins);
    }
    if !next.resources.iter().all(|(name, amount)| state.inventory.get(name).copied().unwrap_or(0) >= *amount) {
        return Err(ActionError::NotEnoughIngredients);
    }
    state.coins -= cost;
    for (name, amount) in &next.resources {
        let left = state.inventory.get(name).copied().unwrap_or(0) - amount;
        if left == 0 {
            state.inventory.remove(name);
        } else {
            state.inventory.insert(name.clone(), left);
        }
    }
    let from = std::mem::replace(&mut state.garden.plots[index].item, next.id.clone());
    Ok(vec![Event::Upgraded { from, to: next.id.clone() }])
}

fn clean(state: &mut GameState, catalog: &Catalog, x: u8, y: u8) -> Result<Vec<Event>, ActionError> {
    let index = plot_index_at(state, catalog, x, y).ok_or(ActionError::NothingThere)?;
    let item = catalog.item(&state.garden.plots[index].item).ok_or(ActionError::UnknownItem)?;
    if !item.needs_feed() {
        return Err(ActionError::NotAStable);
    }
    if !state.garden.plots[index].dirty {
        return Err(ActionError::AlreadyClean);
    }
    let dung = u32::try_from(item.dung.max(0)).unwrap_or(0);
    let item_id = item.id.clone();
    state.garden.plots[index].dirty = false;
    if dung > 0 {
        *state.inventory.entry("dung".to_string()).or_insert(0) += dung;
    }
    Ok(vec![Event::Cleaned { item: item_id, dung }])
}

fn fertilize(state: &mut GameState, catalog: &Catalog, now: Timestamp, x: u8, y: u8) -> Result<Vec<Event>, ActionError> {
    let now_index = plot_index_at(state, catalog, x, y).ok_or(ActionError::NothingThere)?;
    let plot = &state.garden.plots[now_index];
    let item = catalog.item(&plot.item).ok_or(ActionError::UnknownItem)?;
    if !matches!(item.kind, crate::ItemKind::Plant | crate::ItemKind::Tree) {
        return Err(ActionError::NotFertilizable);
    }
    if plot.fertilized {
        return Err(ActionError::AlreadyFertilized);
    }
    if crate::PlotStatus::of(plot, item, now) == crate::PlotStatus::Ready {
        return Err(ActionError::AlreadyReady);
    }
    let stock = state.inventory.get("dung").copied().unwrap_or(0);
    if stock == 0 {
        return Err(ActionError::NoDung);
    }
    let (item_id, px, py) = (item.id.clone(), plot.x, plot.y);
    if stock == 1 {
        state.inventory.remove("dung");
    } else {
        state.inventory.insert("dung".to_string(), stock - 1);
    }
    state.garden.plots[now_index].fertilized = true;
    Ok(vec![Event::Fertilized { item: item_id, x: px, y: py }])
}

fn water(state: &mut GameState, catalog: &Catalog, now: Timestamp, x: u8, y: u8) -> Result<Vec<Event>, ActionError> {
    let index = plot_index_at(state, catalog, x, y).ok_or(ActionError::NothingThere)?;
    let plot = &state.garden.plots[index];
    let item = catalog.item(&plot.item).ok_or(ActionError::UnknownItem)?;
    if !matches!(item.kind, crate::ItemKind::Plant | crate::ItemKind::Tree) {
        return Err(ActionError::NotFertilizable);
    }
    if plot.watered {
        return Err(ActionError::AlreadyWatered);
    }
    if crate::PlotStatus::of(plot, item, now) == crate::PlotStatus::Ready {
        return Err(ActionError::AlreadyReady);
    }
    let stock = state.inventory.get("water").copied().unwrap_or(0);
    if stock == 0 {
        return Err(ActionError::NoWater);
    }
    let (item_id, px, py) = (item.id.clone(), plot.x, plot.y);
    if stock == 1 {
        state.inventory.remove("water");
    } else {
        state.inventory.insert("water".to_string(), stock - 1);
    }
    state.garden.plots[index].watered = true;
    Ok(vec![Event::Watered { item: item_id, x: px, y: py }])
}

fn buy_goods(state: &mut GameState, catalog: &Catalog, item_id: &str, quantity: u32) -> Result<Vec<Event>, ActionError> {
    if quantity == 0 {
        return Err(ActionError::InvalidQuantity);
    }
    let item = catalog.item(item_id).ok_or(ActionError::UnknownItem)?;
    if !matches!(item.kind, crate::ItemKind::Other(_)) || !item.is_buyable || item.currency != Currency::Coins {
        return Err(ActionError::NotPurchasable);
    }
    let cost = item.price_centi() * u64::from(quantity);
    if state.coins < cost {
        return Err(ActionError::NotEnoughCoins);
    }
    state.coins -= cost;
    *state.inventory.entry(item.id.clone()).or_insert(0) += quantity;
    Ok(vec![Event::GoodsBought { item: item.id.clone(), quantity, cost_centi: cost }])
}

fn breed_start(state: &mut GameState, catalog: &Catalog, now: Timestamp, parent: &str) -> Result<Vec<Event>, ActionError> {
    let recipe = catalog.breeding(parent).ok_or(ActionError::UnknownRecipe)?;
    let rules = catalog.breeding_rules();
    let required = rules.min_level.max(recipe.min_level);
    let current = state.level(catalog);
    if current < required {
        return Err(ActionError::LevelTooLow { required, current });
    }
    if state.breeding.is_some() {
        return Err(ActionError::BreedBusy);
    }
    let animals = state.inventory.get(parent).copied().unwrap_or(0);
    if animals < crate::PARENTS_PER_BREEDING {
        return Err(ActionError::NotEnoughIngredients);
    }
    let superfeed = state.feed.get("superfutter").copied().unwrap_or(0);
    if superfeed < rules.superfeed {
        return Err(ActionError::NoFeed);
    }
    if animals == crate::PARENTS_PER_BREEDING {
        state.inventory.remove(parent);
    } else {
        state.inventory.insert(parent.to_string(), animals - crate::PARENTS_PER_BREEDING);
    }
    if superfeed == rules.superfeed {
        state.feed.remove("superfutter");
    } else {
        state.feed.insert("superfutter".to_string(), superfeed - rules.superfeed);
    }
    state.breeding = Some(crate::BreedJob { parent: parent.to_string(), child: recipe.child.clone(), started_at: now });
    Ok(vec![Event::BreedStarted { parent: parent.to_string() }])
}

fn buy_garden(state: &mut GameState, catalog: &Catalog, layout: usize) -> Result<Vec<Event>, ActionError> {
    if layout >= catalog.garden_layouts().len() {
        return Err(ActionError::UnknownGarden);
    }
    let owned = state.owned_layouts();
    if owned.contains(&layout) {
        return Err(ActionError::GardenOwned);
    }
    let cost = garden_price_centi(owned.len()).ok_or(ActionError::NoMoreGardens)?;
    if state.coins < cost {
        return Err(ActionError::NotEnoughCoins);
    }
    state.coins -= cost;
    state.other_gardens.push(Garden { layout, plots: Vec::new(), zones: u8::MAX }); // alle Zonen frei
    Ok(vec![Event::GardenBought { layout, cost_centi: cost }])
}

fn switch_garden(state: &mut GameState, layout: usize) -> Result<Vec<Event>, ActionError> {
    if state.garden.layout == layout {
        return Err(ActionError::AlreadyHere);
    }
    let index = state.other_gardens.iter().position(|g| g.layout == layout).ok_or(ActionError::GardenNotOwned)?;
    std::mem::swap(&mut state.garden, &mut state.other_gardens[index]);
    Ok(vec![Event::GardenSwitched { layout }])
}

fn unlock_zone(state: &mut GameState, catalog: &Catalog) -> Result<Vec<Event>, ActionError> {
    let layout = catalog.garden_layouts().get(state.garden.layout).ok_or(ActionError::NotBuildable)?;
    if state.garden.zones >= layout.zone_count() {
        return Err(ActionError::NoMoreZones);
    }
    let zone = state.garden.zones + 1;
    let cost = zone_price_centi(zone);
    if state.coins < cost {
        return Err(ActionError::NotEnoughCoins);
    }
    state.coins -= cost;
    state.garden.zones = zone;
    Ok(vec![Event::ZoneUnlocked { zone, cost_centi: cost }])
}

/// Entfernt ohne Erstattung. Gesäte Saat verschwindet und lässt den Acker zurück; ein leerer Acker verschwindet ganz.
fn remove(state: &mut GameState, catalog: &Catalog, now: Timestamp, x: u8, y: u8) -> Result<Vec<Event>, ActionError> {
    let index = plot_index_at(state, catalog, x, y).ok_or(ActionError::NothingThere)?;
    let sown = catalog.item(&state.garden.plots[index].item).is_some_and(Item::is_sown);
    if sown {
        let plot = &mut state.garden.plots[index];
        let event = Event::Removed { item: plot.item.clone(), x: plot.x, y: plot.y };
        clear_to_field(plot, now);
        return Ok(vec![event]);
    }
    let plot = state.garden.plots.remove(index);
    Ok(vec![Event::Removed { item: plot.item, x: plot.x, y: plot.y }])
}

fn sell(
    state: &mut GameState,
    catalog: &Catalog,
    item_id: &str,
    quantity: u32,
) -> Result<Vec<Event>, ActionError> {
    if quantity == 0 {
        return Err(ActionError::InvalidQuantity);
    }
    let item = catalog.item(item_id).ok_or(ActionError::UnknownItem)?;
    if !item.is_sellable {
        return Err(ActionError::NotSellable);
    }
    let stock = state.inventory.get(item_id).copied().unwrap_or(0);
    if stock < quantity {
        return Err(ActionError::NotEnoughStock);
    }
    let coins = item.sell_value_centi() * u64::from(quantity);

    if stock == quantity {
        state.inventory.remove(item_id);
    } else {
        state.inventory.insert(item_id.to_string(), stock - quantity);
    }
    state.coins += coins;
    Ok(vec![Event::Sold { item: item_id.to_string(), quantity, coins_centi: coins }])
}

fn footprint_tiles(item: &Item, x: u8, y: u8) -> impl Iterator<Item = (usize, usize)> {
    let (w, h) = item.footprint();
    (0..h as usize).flat_map(move |dy| (0..w as usize).map(move |dx| (x as usize + dx, y as usize + dy)))
}

/// Prüft, ob `item_id` an (x, y) gebaut werden dürfte (ohne etwas zu verändern); für Vorschau-Anzeigen.
/// Saat: `Ok` auf einem leeren Acker und auf freier Wiese, auf der ein Acker Platz hat.
pub fn can_place(state: &GameState, catalog: &Catalog, item_id: &str, x: u8, y: u8) -> Result<(), ActionError> {
    let item = catalog.item(item_id).ok_or(ActionError::UnknownItem)?;
    if item.is_sown() {
        return sow_spot(state, catalog, item, x, y).map(|_| ());
    }
    check_placement(state, catalog, item, x, y)
}

fn check_placement(
    state: &GameState,
    catalog: &Catalog,
    item: &Item,
    x: u8,
    y: u8,
) -> Result<(), ActionError> {
    if !item.allowed_in(state.garden.layout) {
        return Err(ActionError::WrongGarden);
    }
    let layout = catalog.garden_layouts().get(state.garden.layout).ok_or(ActionError::NotBuildable)?;
    if !footprint_tiles(item, x, y).all(|(tx, ty)| layout.is_buildable(tx, ty)) {
        return Err(ActionError::NotBuildable);
    }
    let locked = footprint_tiles(item, x, y).map(|(tx, ty)| layout.zone(tx, ty)).filter(|&z| z > state.garden.zones).min();
    if let Some(zone) = locked {
        return Err(ActionError::ZoneLocked { zone });
    }
    let occupied = state.garden.plots.iter().filter_map(|p| catalog.item(&p.item).map(|i| (p, i)));
    for (plot, other) in occupied {
        let taken: Vec<_> = footprint_tiles(other, plot.x, plot.y).collect();
        if footprint_tiles(item, x, y).any(|tile| taken.contains(&tile)) {
            return Err(ActionError::Occupied);
        }
    }
    Ok(())
}

fn plot_index_at(state: &GameState, catalog: &Catalog, x: u8, y: u8) -> Option<usize> {
    state.garden.plots.iter().position(|plot| {
        catalog
            .item(&plot.item)
            .is_some_and(|item| footprint_tiles(item, plot.x, plot.y).any(|t| t == (x as usize, y as usize)))
    })
}
