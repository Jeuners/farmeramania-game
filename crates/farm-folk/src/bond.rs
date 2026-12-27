//! Beziehung und Gedächtnis zwischen Spieler und Figur, über Sitzungen hinweg. Reine Daten (serde, rückwärtskompatibel);
//! gespeichert wird in einer eigenen Datei neben dem Spielstand, nie im `GameState` (der geht online zum Server).
//! Wörtlicher Spielertext wird nie gespeichert.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::agent::{Deposit, Role};

pub const MAX_MEMORIES: usize = 12;
pub const MAX_TRUST: i8 = 5;
/// So viele Gespräche braucht eine Vertrauensstufe.
const TALKS_PER_TRUST: u32 = 3;

/// Was die Figur mitbekommen hat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "what")]
pub enum Seen {
    Harvest,
    LevelUp,
    FreightDelivered,
    FreightOffered { ware: String },
    TrainArrived,
    /// In der Saatstube ist eine neue Sorte entstanden.
    NewVariety,
    /// Die Sortenschau brachte eine Schleife („Gold“, „Silber“, „Bronze“).
    ShowMedal { medal: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "k")]
pub enum Memory {
    Talked { day: u32 },
    Helped { task: String, day: u32 },
    Saw { what: Seen, day: u32 },
}

impl Memory {
    fn day(&self) -> u32 {
        match self {
            Memory::Talked { day } | Memory::Helped { day, .. } | Memory::Saw { day, .. } => *day,
        }
    }

    /// Der Erinnerungssatz für den Prompt, aus Sicht von `today`.
    pub fn sentence(&self, today: u32) -> String {
        let when = match today.saturating_sub(self.day()) {
            0 => "Heute".to_string(),
            1 => "Gestern".to_string(),
            n => format!("Vor {n} Tagen"),
        };
        match self {
            Memory::Talked { .. } => format!("{when} habt ihr geredet."),
            Memory::Helped { task, .. } => format!("{when} hat der Besucher dir bei \"{task}\" geholfen."),
            Memory::Saw { what, .. } => match what {
                Seen::Harvest => format!("{when} gab es eine Ernte."),
                Seen::LevelUp => format!("{when} ging es auf der Farm einen Schritt voran."),
                Seen::FreightDelivered => format!("{when} wurde eine Fracht geliefert."),
                Seen::FreightOffered { ware } => format!("{when} brachte der Zug eine Bestellung für {ware}."),
                Seen::TrainArrived => format!("{when} kam der Zug an."),
                Seen::NewVariety => format!("{when} ist in der Saatstube eine neue Pflanzensorte entstanden."),
                Seen::ShowMedal { medal } => format!("{when} gewann die Farm bei der Sortenschau {medal}."),
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bond {
    pub role: Role,
    /// Schnappschuss, damit die Figur dieselbe bleibt, auch wenn sich Seeds oder Reihenfolgen ändern
    pub name: String,
    pub persona: String,
    #[serde(default)]
    pub trust: i8,
    #[serde(default)]
    pub talks: u32,
    #[serde(default)]
    pub memories: Vec<Memory>,
}

impl Bond {
    pub fn new(role: Role, name: String, persona: String) -> Self {
        Self { role, name, persona, trust: 0, talks: 0, memories: Vec::new() }
    }

    /// Merkt sich etwas; gleiche Ereignisse am selben Tag zählen einmal, die ältesten fallen heraus.
    pub fn remember(&mut self, memory: Memory) {
        if self.memories.last() == Some(&memory) {
            return;
        }
        self.memories.push(memory);
        if self.memories.len() > MAX_MEMORIES {
            self.memories.remove(0);
        }
    }

    /// Ein Gespräch fand statt: zählt, merkt sich den Tag und stärkt das Vertrauen langsam.
    pub fn talked(&mut self, today: u32) {
        self.talks += 1;
        self.trust = self.trust.max((self.talks / TALKS_PER_TRUST) as i8).min(MAX_TRUST);
        self.remember(Memory::Talked { day: today });
    }

    /// Die letzten Erinnerungen als Sätze (neueste zuletzt), höchstens `n`.
    pub fn sentences(&self, today: u32, n: usize) -> Vec<String> {
        let skip = self.memories.len().saturating_sub(n);
        self.memories[skip..].iter().map(|m| m.sentence(today)).collect()
    }
}

/// Jeuners Pfandfunde in diesem Spielstand, über alle Gärten zusammen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DepositCount {
    #[serde(default)]
    pub bottles: u32,
    #[serde(default)]
    pub cans: u32,
}

impl DepositCount {
    pub fn total(self) -> u32 {
        self.bottles.saturating_add(self.cans)
    }

    pub fn add(&mut self, what: Deposit) {
        let n = if what == Deposit::Can { &mut self.cans } else { &mut self.bottles };
        *n = n.saturating_add(1);
    }
}

/// Alle Beziehungen eines Spielstands: je Garten (Layout) eine pro Rolle.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolkBook {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub gardens: BTreeMap<usize, Vec<Bond>>,
    #[serde(default)]
    pub deposit: DepositCount,
}

impl FolkBook {
    pub fn bond(&self, garden: usize, role: Role) -> Option<&Bond> {
        self.gardens.get(&garden)?.iter().find(|b| b.role == role)
    }

    pub fn bond_mut(&mut self, garden: usize, role: Role) -> Option<&mut Bond> {
        self.gardens.get_mut(&garden)?.iter_mut().find(|b| b.role == role)
    }

    pub fn set_garden(&mut self, garden: usize, bonds: Vec<Bond>) {
        self.gardens.insert(garden, bonds);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bond() -> Bond {
        Bond::new(Role::Farmer, "Jonas".into(), "Bauer Jonas.".into())
    }

    #[test]
    fn talking_builds_trust_slowly_and_caps_it() {
        let mut b = bond();
        for _ in 0..2 {
            b.talked(1);
        }
        assert_eq!(b.trust, 0);
        b.talked(1);
        assert_eq!(b.trust, 1);
        for _ in 0..100 {
            b.talked(2);
        }
        assert_eq!(b.trust, MAX_TRUST);
        assert_eq!(b.talks, 103);
    }

    #[test]
    fn deposits_are_counted_saved_and_missing_in_old_files() {
        let mut book: FolkBook = serde_json::from_str(r#"{"version":1,"gardens":{}}"#).unwrap();
        assert_eq!(book.deposit.total(), 0);
        for what in [Deposit::Bottle, Deposit::Can, Deposit::Bottle] {
            book.deposit.add(what);
        }
        let again: FolkBook = serde_json::from_str(&serde_json::to_string(&book).unwrap()).unwrap();
        assert_eq!((again.deposit.bottles, again.deposit.cans, again.deposit.total()), (2, 1, 3));
    }

    #[test]
    fn memories_are_capped_and_consecutive_duplicates_collapse() {
        let mut b = bond();
        for day in 0..30 {
            b.remember(Memory::Talked { day });
        }
        assert_eq!(b.memories.len(), MAX_MEMORIES);
        assert_eq!(b.memories[0], Memory::Talked { day: 18 }, "die ältesten fallen heraus");
        let before = b.memories.len();
        b.remember(Memory::Talked { day: 29 });
        assert_eq!(b.memories.len(), before, "gleicher Eintrag direkt hintereinander zählt einmal");
    }

    #[test]
    fn sentences_read_naturally_and_relative_to_today() {
        let m = Memory::Talked { day: 10 };
        assert_eq!(m.sentence(10), "Heute habt ihr geredet.");
        assert_eq!(m.sentence(11), "Gestern habt ihr geredet.");
        assert_eq!(m.sentence(14), "Vor 4 Tagen habt ihr geredet.");
        assert!(Memory::Saw { what: Seen::FreightOffered { ware: "Weizen".into() }, day: 3 }.sentence(3).contains("Weizen"));
        assert_eq!(Memory::Talked { day: 20 }.sentence(5), "Heute habt ihr geredet.", "Zeit rückwärts crasht nicht");
    }

    #[test]
    fn only_the_latest_sentences_are_offered() {
        let mut b = bond();
        for day in 0..8 {
            b.remember(Memory::Talked { day });
        }
        let s = b.sentences(7, 3);
        assert_eq!(s.len(), 3);
        assert!(s[2].starts_with("Heute"));
    }

    #[test]
    fn the_book_round_trips_through_json_and_old_files_still_load() {
        let mut book = FolkBook::default();
        let mut b = bond();
        b.talked(4);
        b.remember(Memory::Saw { what: Seen::Harvest, day: 4 });
        book.set_garden(1, vec![b.clone()]);
        let text = serde_json::to_string(&book).unwrap();
        assert_eq!(serde_json::from_str::<FolkBook>(&text).unwrap(), book);
        let minimal: FolkBook = serde_json::from_str("{}").unwrap();
        assert!(minimal.gardens.is_empty());
        let old: FolkBook = serde_json::from_str(r#"{"gardens":{"1":[{"role":"Farmer","name":"Otto","persona":"x"}]}}"#).unwrap();
        let bond = old.bond(1, Role::Farmer).unwrap();
        assert_eq!((bond.trust, bond.talks, bond.memories.len()), (0, 0, 0));
    }

    #[test]
    fn bonds_are_found_per_garden_and_role() {
        let mut book = FolkBook::default();
        book.set_garden(2, vec![bond()]);
        assert!(book.bond(2, Role::Farmer).is_some());
        assert!(book.bond(2, Role::Child).is_none());
        assert!(book.bond(3, Role::Farmer).is_none());
        book.bond_mut(2, Role::Farmer).unwrap().trust = 3;
        assert_eq!(book.bond(2, Role::Farmer).unwrap().trust, 3);
    }
}
