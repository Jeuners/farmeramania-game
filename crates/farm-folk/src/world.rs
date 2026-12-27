//! Die Welt aus Sicht der Figuren: Hindernisse, Gleise und Orte, an denen etwas zu tun ist.

use crate::Pt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlaceKind {
    Platform,
    House,
    Barn,
    Pond,
    Bench,
    /// Beet mit Gemüse oder Getreide
    Field,
    /// Beet mit Blumen
    FlowerBed,
    /// Gehege mit Tier
    Pen,
    Tree,
    /// Mülltonne
    Bin,
}

impl PlaceKind {
    pub fn label(self) -> &'static str {
        match self {
            PlaceKind::Platform => "Bahnsteig",
            PlaceKind::House => "Haus",
            PlaceKind::Barn => "Scheune",
            PlaceKind::Pond => "Teich",
            PlaceKind::Bench => "Bank",
            PlaceKind::Field => "Feld",
            PlaceKind::FlowerBed => "Blumenbeet",
            PlaceKind::Pen => "Gehege",
            PlaceKind::Tree => "Baum",
            PlaceKind::Bin => "Mülltonne",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub id: String,
    pub kind: PlaceKind,
    /// Mitte des Ortes
    pub pos: Pt,
    /// Wo man davor steht (wird auf einen freien Punkt gerückt)
    pub approach: Pt,
    /// Zustand in Worten, z. B. „reif“, „hungrig“, „wächst“
    pub note: String,
    /// Braucht gerade Aufmerksamkeit (reif, hungrig, …)
    pub attention: bool,
    /// Lesbarer Name für Sprache und Anzeige, z. B. „Schaf“ (leer: nur die Art des Ortes)
    pub name: String,
}

#[derive(Debug, Clone, Default)]
pub struct WorldSpec {
    /// Begehbarer Bereich (x0, y0, x1, y1)
    pub bounds: (f32, f32, f32, f32),
    /// Kreisförmige Hindernisse (x, y, Radius)
    pub obstacles: Vec<(f32, f32, f32)>,
    /// Geschlossene Gleisschleife
    pub rails: Vec<Pt>,
    pub places: Vec<Place>,
}

impl WorldSpec {
    pub fn place(&self, id: &str) -> Option<&Place> {
        self.places.iter().find(|p| p.id == id)
    }

    pub fn of_kind(&self, kind: PlaceKind) -> impl Iterator<Item = &Place> {
        self.places.iter().filter(move |p| p.kind == kind)
    }
}
