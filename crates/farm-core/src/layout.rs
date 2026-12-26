/// Bebaubare Fläche eines Gartens als Raster (Zeile = y, Spalte = x).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GardenLayout {
    rows: Vec<Vec<u8>>,
}

impl GardenLayout {
    pub(crate) fn new(rows: Vec<Vec<u8>>) -> Self {
        Self { rows }
    }

    /// Zonennummer der Kachel: 0 = außerhalb des Feldes, 1 = Startzone, höhere Zonen werden gekauft.
    pub fn zone(&self, x: usize, y: usize) -> u8 {
        self.rows.get(y).and_then(|row| row.get(x)).copied().unwrap_or(0)
    }

    /// Anzahl der Zonen (höchste Nummer im Layout).
    pub fn zone_count(&self) -> u8 {
        self.rows.iter().flatten().copied().max().unwrap_or(0)
    }

    pub fn rows(&self) -> &[Vec<u8>] {
        &self.rows
    }

    /// `false` auch für Koordinaten außerhalb des Rasters.
    pub fn is_buildable(&self, x: usize, y: usize) -> bool {
        self.zone(x, y) != 0
    }
}
