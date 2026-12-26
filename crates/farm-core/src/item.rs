use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemKind {
    /// Acker: liegt im Garten, auf ihm wird Saat gesät. Kein Katalog-Item der Daten, der Kern fügt ihn selbst hinzu.
    Field,
    Tree,
    Plant,
    Animal,
    Breeding,
    Vanity,
    Crafting,
    Recipe,
    Manufactured,
    MillProduction,
    Giver,
    Basket,
    Event,
    EventPackage,
    Package,
    Other(String),
}

impl ItemKind {
    /// Unbekannte Typen werden nicht abgelehnt, sondern als `Other` durchgereicht.
    pub fn from_raw(raw: &str) -> Self {
        match raw {
            "tree" => Self::Tree,
            "plant" => Self::Plant,
            "animal" => Self::Animal,
            "breeding" => Self::Breeding,
            "vanity" => Self::Vanity,
            "crafting" => Self::Crafting,
            "recipe" => Self::Recipe,
            "manufactured" => Self::Manufactured,
            "mill_production" => Self::MillProduction,
            "giver" => Self::Giver,
            "basket" => Self::Basket,
            "event" => Self::Event,
            "event_package" => Self::EventPackage,
            "package" => Self::Package,
            other => Self::Other(other.to_string()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Currency {
    /// Normale Spielwährung (Münzen)
    Coins,
    /// Zweite Währung; der Start-Katalog nutzt sie nicht
    Premium,
    /// Weitere Währungen, unverändert durchgereicht
    Special(String),
    None,
}

impl Currency {
    pub fn from_raw(raw: &str) -> Self {
        match raw {
            "coins" => Self::Coins,
            "premium" => Self::Premium,
            "" => Self::None,
            other => Self::Special(other.to_string()),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub id: String,
    pub uid: u32,
    pub kind: ItemKind,
    pub subtype: String,
    pub required_level: u32,
    pub price: f64,
    pub price_alt: f64,
    pub currency: Currency,
    pub is_buyable: bool,
    pub is_sellable: bool,
    pub is_event_item: bool,
    pub is_dev_only: bool,
    /// Wachstumsdauer in Sekunden.
    pub growth_secs: f64,
    /// Produktionsdauer in Sekunden.
    pub production_secs: f64,
    pub revenue: f64,
    pub revenue_item: String,
    pub xp: f64,
    pub dung: i64,
    pub size_x: u32,
    pub size_y: u32,
    pub layer: i32,
    pub garden_filter: Vec<u32>,
    pub upgrade_to: String,
    pub upgrade_step: u32,
    /// Futtertyp, den dieser Stall braucht (leer = kein Stall).
    pub feed: String,
    /// Zusätzliche Lagerwaren, die ein Upgrade auf dieses Item kostet.
    pub resources: Vec<(String, u32)>,
}

impl Item {
    /// Kaufpreis in Hundertsteln (ganzzahlig, kein Gleitkomma-Geld).
    pub fn price_centi(&self) -> u64 {
        to_centi(self.price)
    }

    /// Verkaufswert je Einheit in Hundertsteln.
    pub fn sell_value_centi(&self) -> u64 {
        to_centi(self.price_alt)
    }

    /// Belegte Kacheln (Breite, Höhe); 0 in den Daten zählt als 1.
    pub fn footprint(&self) -> (u32, u32) {
        (self.size_x.max(1), self.size_y.max(1))
    }

    /// Kann der Spieler dieses Item in den Garten stellen? Tiere nur mit Untertyp `upgrade`
    /// (Ställe/Werkstätten funktionieren anders und sind noch nicht umgesetzt).
    pub fn is_placeable(&self) -> bool {
        match self.kind {
            ItemKind::Field | ItemKind::Plant | ItemKind::Tree | ItemKind::Vanity => true,
            ItemKind::Animal => self.subtype == "upgrade",
            _ => false,
        }
    }

    /// Darf das Item in einem Garten mit diesem Layout stehen? `gardens` im Katalog nennt
    /// die erlaubten Layouts; ohne Angabe ist es überall erlaubt.
    pub fn allowed_in(&self, layout: usize) -> bool {
        self.garden_filter.is_empty() || self.garden_filter.iter().any(|&l| l as usize == layout)
    }

    /// Ställe (Tiere) produzieren nur, nachdem man sie gefüttert hat.
    pub fn needs_feed(&self) -> bool {
        self.kind == ItemKind::Animal && self.subtype == "upgrade"
    }

    /// Bäume und Tiere liefern nach der Ernte erneut; Pflanzen verschwinden.
    pub fn regrows(&self) -> bool {
        matches!(self.kind, ItemKind::Tree | ItemKind::Animal)
    }

    /// Deko und leere Äcker wachsen nicht und liefern nichts.
    pub fn is_harvestable(&self) -> bool {
        !matches!(self.kind, ItemKind::Vanity | ItemKind::Field)
    }

    /// Saat wird auf einen Acker gesät, statt frei im Garten zu stehen.
    pub fn is_sown(&self) -> bool {
        self.kind == ItemKind::Plant
    }

    /// Der Acker, den der Kern jedem Katalog hinzufügt (siehe `FIELD_ID`).
    pub(crate) fn field() -> Self {
        Self {
            id: FIELD_ID.to_string(),
            uid: FIELD_UID,
            kind: ItemKind::Field,
            subtype: String::new(),
            required_level: 1,
            price: FIELD_PRICE,
            price_alt: 0.0,
            currency: Currency::Coins,
            is_buyable: true,
            is_sellable: false,
            is_event_item: false,
            is_dev_only: false,
            growth_secs: 0.0,
            production_secs: 0.0,
            revenue: 0.0,
            revenue_item: String::new(),
            xp: 0.0,
            dung: 0,
            size_x: 1,
            size_y: 1,
            layer: 0,
            garden_filter: Vec::new(),
            upgrade_to: String::new(),
            upgrade_step: 0,
            feed: String::new(),
            resources: Vec::new(),
        }
    }
}

/// Kennung des Ackers. Auf einem Acker wächst Saat; nach der Ernte bleibt er liegen.
pub const FIELD_ID: &str = "acker";
/// Kennnummer des Ackers; weit weg von den Nummern eines Katalogs.
const FIELD_UID: u32 = 4_000_000_001;
/// Ein Acker kostet einmalig 5 Münzen (Prototyp-Wert).
const FIELD_PRICE: f64 = 5.0;

fn to_centi(value: f64) -> u64 {
    (value * 100.0).round().max(0.0) as u64
}

/// Ein Item, wie es in `game_data.json` steht (erzeugt von `tools/make_starter_pack.py`).
#[derive(Debug, Deserialize)]
pub(crate) struct RawItem {
    id: String,
    uid: u32,
    level: u32,
    price: f64,
    sell_price: f64,
    currency: String,
    buyable: bool,
    sellable: bool,
    event_only: bool,
    dev_only: bool,
    kind: String,
    subtype: String,
    growth_secs: f64,
    production_secs: f64,
    yield_count: f64,
    yield_item: String,
    xp: f64,
    dung: i64,
    width: u32,
    height: u32,
    layer: i32,
    /// erlaubte Gartenformen; leer = überall
    gardens: Vec<u32>,
    upgrade_of: String,
    upgrade_step: u32,
    #[serde(default)]
    feed: Option<String>,
    #[serde(default)]
    materials: Vec<(String, u32)>,
}

impl From<RawItem> for Item {
    fn from(r: RawItem) -> Self {
        Self {
            kind: ItemKind::from_raw(&r.kind),
            currency: Currency::from_raw(&r.currency),
            id: r.id,
            uid: r.uid,
            subtype: r.subtype,
            required_level: r.level,
            price: r.price,
            price_alt: r.sell_price,
            is_buyable: r.buyable,
            is_sellable: r.sellable,
            is_event_item: r.event_only,
            is_dev_only: r.dev_only,
            growth_secs: r.growth_secs,
            production_secs: r.production_secs,
            revenue: r.yield_count,
            revenue_item: r.yield_item,
            xp: r.xp,
            dung: r.dung,
            size_x: r.width,
            size_y: r.height,
            layer: r.layer,
            garden_filter: r.gardens,
            upgrade_to: r.upgrade_of,
            upgrade_step: r.upgrade_step,
            feed: r.feed.unwrap_or_default(),
            resources: r.materials,
        }
    }
}
