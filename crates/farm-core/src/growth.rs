/// Wachstum wird aus Zeitstempeln berechnet, nicht per Takt hochgezählt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrowthStage {
    Growing { percent: u8 },
    Ready,
}

impl GrowthStage {
    /// `planted_at` und `now` in Sekunden (Unix-Zeit), `growth_secs` aus dem Item.
    /// Eine Uhr, die rückwärts springt, zählt als Fortschritt 0.
    pub fn at(planted_at: u64, now: u64, growth_secs: f64) -> Self {
        if growth_secs <= 0.0 {
            return Self::Ready;
        }
        let elapsed = now.saturating_sub(planted_at) as f64;
        if elapsed >= growth_secs {
            return Self::Ready;
        }
        Self::Growing { percent: (elapsed / growth_secs * 100.0).floor() as u8 }
    }
}

/// Anzeigezustand eines Objekts im Garten (für Clients).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlotStatus {
    /// Stall ohne Fütterung
    Hungry,
    Growing { percent: u8 },
    Ready,
}

impl PlotStatus {
    /// Sekunden bis zur Ernte; `None` bei hungrigen Ställen und fertigen Objekten.
    pub fn remaining_secs(plot: &crate::Plot, item: &crate::Item, now: u64) -> Option<u64> {
        let start = if item.needs_feed() { plot.fed_at? } else { plot.planted_at };
        let total = plot.growth_secs(item);
        let elapsed = now.saturating_sub(start) as f64;
        (elapsed < total).then(|| (total - elapsed).ceil() as u64)
    }

    pub fn of(plot: &crate::Plot, item: &crate::Item, now: u64) -> Self {
        let start = if item.needs_feed() {
            match plot.fed_at {
                Some(t) => t,
                None => return Self::Hungry,
            }
        } else {
            plot.planted_at
        };
        match GrowthStage::at(start, now, plot.growth_secs(item)) {
            GrowthStage::Ready => Self::Ready,
            GrowthStage::Growing { percent } => Self::Growing { percent },
        }
    }
}
