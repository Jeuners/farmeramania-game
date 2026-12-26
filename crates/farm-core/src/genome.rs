//! Genom einer gezüchteten Pflanzensorte. Alle Merkmale sind rein optisch (Entscheidung 2026-10-23): eine Sorte
//! wächst und trägt wie ihre Mutterpflanze. Vererbung ist deterministisch aus einem Startwert (`Rng`), damit Server und
//! Client dasselbe Ergebnis rechnen.

use serde::{Deserialize, Serialize};

/// Anzahl der Farbtöne im Farbkreis.
pub const HUES: u8 = 16;

/// Die 16 Farbtöne (RGB) mit deutschem Adjektiv; Kern und Client nutzen dieselbe Tabelle.
pub const PALETTE: [(u8, u8, u8, &str); HUES as usize] = [
    (210, 48, 48, "Rote"),
    (128, 34, 58, "Weinrote"),
    (240, 120, 160, "Rosa"),
    (200, 60, 140, "Pinke"),
    (122, 58, 140, "Violette"),
    (168, 96, 200, "Lila"),
    (70, 110, 220, "Blaue"),
    (110, 180, 236, "Himmelblaue"),
    (54, 170, 160, "Türkise"),
    (122, 190, 72, "Grüne"),
    (196, 220, 70, "Limettengrüne"),
    (246, 210, 50, "Gelbe"),
    (226, 176, 64, "Goldgelbe"),
    (240, 130, 36, "Orange"),
    (170, 120, 76, "Braune"),
    (250, 248, 240, "Weiße"),
];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Pattern {
    #[default]
    Plain,
    Striped,
    Speckled,
    TwoTone,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Size {
    Small,
    #[default]
    Normal,
    Large,
    Giant,
}

impl Pattern {
    pub const ALL: [Pattern; 4] = [Pattern::Plain, Pattern::Striped, Pattern::Speckled, Pattern::TwoTone];

    pub fn label(self) -> &'static str {
        match self {
            Pattern::Plain => "einfarbig",
            Pattern::Striped => "gestreift",
            Pattern::Speckled => "gesprenkelt",
            Pattern::TwoTone => "zweifarbig",
        }
    }
}

impl Size {
    pub const ALL: [Size; 4] = [Size::Small, Size::Normal, Size::Large, Size::Giant];

    pub fn label(self) -> &'static str {
        match self {
            Size::Small => "klein",
            Size::Normal => "normal",
            Size::Large => "groß",
            Size::Giant => "Riese",
        }
    }

    /// Faktor auf die Höhe der Pflanze im Garten.
    pub fn scale(self) -> f32 {
        match self {
            Size::Small => 0.75,
            Size::Normal => 1.0,
            Size::Large => 1.25,
            Size::Giant => 1.55,
        }
    }
}

/// Merkmale einer Sorte. Neue Felder immer mit `serde(default)`, damit alte Spielstände laden.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Genome {
    /// Hauptfarbe (Index in `PALETTE`).
    pub hue: u8,
    /// Zweitfarbe für Muster.
    pub hue2: u8,
    #[serde(default)]
    pub pattern: Pattern,
    #[serde(default)]
    pub size: Size,
    /// Duftwolke (ab Level 70).
    #[serde(default)]
    pub scent: bool,
    /// Leuchtet nachts (ab Level 75).
    #[serde(default)]
    pub glow: bool,
    /// Lockt Schmetterlinge an (ab Level 85).
    #[serde(default)]
    pub butterflies: bool,
    /// Goldschimmer (ab Level 90, sehr selten).
    #[serde(default)]
    pub gold: bool,
}

/// Ab welchem Level ein Merkmal entstehen kann.
pub const PATTERN_LEVEL: u32 = 55;
pub const SIZE_LEVEL: u32 = 60;
pub const SCENT_LEVEL: u32 = 70;
pub const GLOW_LEVEL: u32 = 75;
pub const BUTTERFLY_LEVEL: u32 = 85;
pub const GOLD_LEVEL: u32 = 90;

/// Wahrscheinlichkeiten in Promille.
const MUTATE_HUE: u32 = 60;
const MUTATE_SHAPE: u32 = 100;
const MUTATE_SCENT: u32 = 60;
const MUTATE_GLOW: u32 = 30;
const MUTATE_BUTTERFLIES: u32 = 50;
const MUTATE_GOLD: u32 = 10;
/// Ab dieser Generation festigt sich eine Sorte: halbe Mutation, seltene Merkmale vererben sicherer.
pub const STABLE_GENERATION: u8 = 3;

/// Kleiner deterministischer Zufallsgenerator (SplitMix64).
#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Zahl in `0..n`.
    pub fn below(&mut self, n: u32) -> u32 {
        (self.next_u64() % u64::from(n.max(1))) as u32
    }

    /// Wahr mit `permille`/1000.
    pub fn chance(&mut self, permille: u32) -> bool {
        self.below(1000) < permille
    }
}

/// FNV-1a über Text (stabil über Plattformen und Versionen).
pub fn hash_text(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3))
}

/// Name ohne Upgrade-Zusatz in Kleinbuchstaben (`apple_2` → `apple`).
fn base_name(id: &str) -> String {
    let lower = id.to_lowercase();
    match lower.rsplit_once('_') {
        Some((base, n)) if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => base.to_string(),
        _ => lower,
    }
}

/// Natürliche Farbe einer Katalogpflanze (Index in `PALETTE`). Bekannte Namen haben feste Farben, sonst entscheidet
/// ein Hash. Der Client zeichnet reife Pflanzen in genau dieser Farbe.
pub fn natural_hue(plant_id: &str) -> u8 {
    let n = base_name(plant_id);
    let known: &[(&[&str], u8)] = &[
        (&["wheat", "hay", "rye", "barley", "millet", "oat", "buckwheat"], 12),
        (&["maize", "corn", "sunflower", "daffodil", "marigold", "banana", "lemon"], 11),
        (&["carrot", "pumpkin", "orange", "apricot", "chili", "peach"], 13),
        (&["tomato", "strawberry", "radish", "cherry", "rose", "poppy", "tulip", "apple", "paprika", "pepper", "raspberry"], 0),
        (&["potato", "onion", "garlic", "walnut", "chestnut", "almond", "hazelnut"], 14),
        (&["beet", "plum", "aubergine", "eggplant", "grape", "violet", "lavender", "orchid", "iris", "blueberry"], 4),
        (&["cucumber", "pear", "lime", "pea", "bean", "kiwi", "salad", "cabbage", "zucchini", "broccoli", "celery", "artichoke", "asparagus", "leek"], 9),
        (&["lily", "daisy", "chamomile", "aster", "jasmine", "cauliflower"], 15),
        (&["melon"], 2),
    ];
    if let Some((_, hue)) = known.iter().find(|(words, _)| words.iter().any(|w| n.contains(w))) {
        return *hue;
    }
    (hash_text(&n) % u64::from(HUES)) as u8
}

impl Genome {
    /// Genom einer Katalogpflanze: ihre natürliche Farbe, einfarbig, normal groß, ohne Besonderheiten.
    pub fn of_plant(plant_id: &str) -> Self {
        let hue = natural_hue(plant_id);
        Self { hue, hue2: hue, pattern: Pattern::Plain, size: Size::Normal, scent: false, glow: false, butterflies: false, gold: false }
    }

    /// Kennungen der Merkmale dieses Genoms (für das Fundbuch: „hue:3“, „pattern:striped“ …).
    pub fn trait_keys(&self) -> Vec<String> {
        let mut keys = vec![format!("hue:{}", self.hue)];
        if self.pattern != Pattern::Plain {
            keys.push(format!("pattern:{:?}", self.pattern).to_lowercase());
        }
        if self.size != Size::Normal {
            keys.push(format!("size:{:?}", self.size).to_lowercase());
        }
        for (on, key) in [(self.scent, "scent"), (self.glow, "glow"), (self.butterflies, "butterflies"), (self.gold, "gold")] {
            if on {
                keys.push(key.to_string());
            }
        }
        keys
    }

    /// Kurze deutsche Beschreibung der besonderen Merkmale („gestreift, Riese, Duft“).
    pub fn describe(&self) -> String {
        let mut parts = Vec::new();
        if self.pattern != Pattern::Plain {
            parts.push(self.pattern.label().to_string());
        }
        if self.size != Size::Normal {
            parts.push(self.size.label().to_string());
        }
        for (on, label) in [(self.scent, "Duft"), (self.glow, "Nachtglanz"), (self.butterflies, "Schmetterlinge"), (self.gold, "Goldschimmer")] {
            if on {
                parts.push(label.to_string());
            }
        }
        parts.join(", ")
    }
}

/// Deutsches Wort für ein Merkmal aus `trait_keys` (für Meldungen wie „NEU: Nachtglanz“).
pub fn trait_label(key: &str) -> String {
    if let Some(hue) = key.strip_prefix("hue:").and_then(|h| h.parse::<usize>().ok()) {
        return format!("Farbe {}", HUE_NAMES.get(hue).copied().unwrap_or("?"));
    }
    match key {
        "pattern:striped" => "gestreift".into(),
        "pattern:speckled" => "gesprenkelt".into(),
        "pattern:twotone" => "zweifarbig".into(),
        "size:small" => "klein".into(),
        "size:large" => "groß".into(),
        "size:giant" => "Riese".into(),
        "scent" => "Duft".into(),
        "glow" => "Nachtglanz".into(),
        "butterflies" => "Schmetterlinge".into(),
        "gold" => "Goldschimmer".into(),
        other => other.into(),
    }
}

/// Farbnamen als Hauptwort („Rot“), gleiche Reihenfolge wie `PALETTE`.
pub const HUE_NAMES: [&str; HUES as usize] = [
    "Rot", "Weinrot", "Rosa", "Pink", "Violett", "Lila", "Blau", "Himmelblau", "Türkis", "Grün", "Limettengrün", "Gelb", "Goldgelb", "Orange", "Braun", "Weiß",
];

/// Mitte zweier Farbtöne auf dem Farbkreis (kürzerer Bogen).
fn blend_hue(a: u8, b: u8) -> u8 {
    let n = i32::from(HUES);
    let (a, b) = (i32::from(a), i32::from(b));
    let mut d = (b - a).rem_euclid(n);
    if d > n / 2 {
        d -= n;
    }
    (a + d / 2).rem_euclid(n) as u8
}

fn pick<T: Copy>(rng: &mut Rng, mother: T, father: T) -> T {
    if rng.below(2) == 0 { mother } else { father }
}

/// Vererbt ein Ja/Nein-Merkmal: Träger geben es mit 50 % weiter (gefestigt 75 %), sonst nur durch Mutation.
fn inherit_flag(rng: &mut Rng, mother: bool, father: bool, unlocked: bool, mutate: u32, stable: bool) -> bool {
    if !unlocked {
        return false;
    }
    let carriers = u32::from(mother) + u32::from(father);
    if carriers > 0 {
        let keep = if stable { 750 } else { 500 } + 150 * (carriers - 1);
        if rng.chance(keep) {
            return true;
        }
    }
    rng.chance(mutate)
}

/// Kreuzung. `level` ist das Spielerlevel beim Start (es bestimmt, welche Merkmale entstehen können),
/// `generation` die Generation des Kindes.
pub fn cross(mother: &Genome, father: &Genome, generation: u8, level: u32, rng: &mut Rng) -> Genome {
    let stable = generation >= STABLE_GENERATION;
    let shape_mutation = if stable { MUTATE_SHAPE / 2 } else { MUTATE_SHAPE };
    let hue = match rng.below(1000) {
        r if r < 380 => mother.hue,
        r if r < 760 => father.hue,
        r if r < 1000 - MUTATE_HUE => blend_hue(mother.hue, father.hue),
        _ => {
            let step = 1 + rng.below(2) as i32;
            let sign = if rng.below(2) == 0 { -1 } else { 1 };
            (i32::from(mother.hue) + sign * step).rem_euclid(i32::from(HUES)) as u8
        }
    };
    let hue2 = match rng.below(100) {
        r if r < 45 => father.hue,
        r if r < 90 => mother.hue2,
        _ => rng.below(u32::from(HUES)) as u8,
    };
    let pattern = if level < PATTERN_LEVEL {
        Pattern::Plain
    } else if rng.chance(shape_mutation) {
        Pattern::ALL[rng.below(4) as usize]
    } else {
        pick(rng, mother.pattern, father.pattern)
    };
    let size = if level < SIZE_LEVEL {
        Size::Normal
    } else if rng.chance(shape_mutation) {
        let base = pick(rng, mother.size, father.size) as i32;
        let step = if rng.below(2) == 0 { -1 } else { 1 };
        Size::ALL[(base + step).clamp(0, 3) as usize]
    } else {
        pick(rng, mother.size, father.size)
    };
    Genome {
        hue,
        hue2,
        pattern,
        size,
        scent: inherit_flag(rng, mother.scent, father.scent, level >= SCENT_LEVEL, MUTATE_SCENT, stable),
        glow: inherit_flag(rng, mother.glow, father.glow, level >= GLOW_LEVEL, MUTATE_GLOW, stable),
        butterflies: inherit_flag(rng, mother.butterflies, father.butterflies, level >= BUTTERFLY_LEVEL, MUTATE_BUTTERFLIES, stable),
        gold: inherit_flag(rng, mother.gold, father.gold, level >= GOLD_LEVEL, MUTATE_GOLD, stable),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blending_takes_the_short_way_round_the_colour_wheel() {
        assert_eq!(blend_hue(0, 4), 2);
        assert_eq!(blend_hue(15, 1), 0, "über die Null hinweg");
        assert_eq!(blend_hue(5, 5), 5);
    }

    #[test]
    fn well_known_plants_keep_their_colour() {
        assert_eq!(natural_hue("tomato"), 0);
        assert_eq!(natural_hue("wheat"), 12);
        assert_eq!(natural_hue("lavender"), 4);
        assert!(natural_hue("unbekannt") < HUES);
    }
}
