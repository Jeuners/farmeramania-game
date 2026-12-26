use serde::{Deserialize, Serialize};

use crate::{ActionError, Catalog, Event, GameState, Timestamp};

/// Futterrezept der Mühle (`mill.json`, eigene Rezepte aus `tools/make_starter_pack.py`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct FeedRecipe {
    pub id: u32,
    /// Futtertyp, der im Lager landet (z. B. `chicken`).
    pub feed: String,
    pub amount: u32,
    pub ingredients: Vec<(String, u32)>,
    pub seconds: u32,
    pub min_level: u32,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RawMill {
    pub queue_size: usize,
    pub recipes: Vec<FeedRecipe>,
}

/// Warteschlange der Mühle. Aufträge laufen nacheinander; `started_at` ist der Beginn des ersten.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mill {
    pub queue: Vec<u32>,
    pub started_at: Timestamp,
}

/// Stand des laufenden Auftrags (Sekunden).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobProgress {
    pub recipe: u32,
    pub left: u64,
    pub total: u64,
}

impl JobProgress {
    /// Erledigter Anteil 0..1.
    pub fn fraction(&self) -> f32 {
        1.0 - self.left as f32 / self.total.max(1) as f32
    }
}

/// Dauer eines Rezepts; unbekannte Rezepte (alter Spielstand) verwirft `settle` sofort, sie zählen 0 s.
fn seconds_of(catalog: &Catalog, recipe: u32) -> u64 {
    catalog.feed_recipe(recipe).map_or(0, |r| u64::from(r.seconds))
}

// Die Anzeigehilfen erwarten den mit `GameState::settle` abgeschlossenen Stand.
impl Mill {
    /// Laufender Auftrag (Platz 0) mit Restzeit; überfällige Aufträge melden 0 s.
    pub fn running(&self, catalog: &Catalog, now: Timestamp) -> Option<JobProgress> {
        let &recipe = self.queue.first()?;
        let total = seconds_of(catalog, recipe);
        let left = (self.started_at + total).saturating_sub(now);
        Some(JobProgress { recipe, left, total })
    }

    /// Voraussichtliche Fertigzeit je Stapelplatz (Aufträge laufen nacheinander).
    pub fn finish_times(&self, catalog: &Catalog) -> Vec<Timestamp> {
        self.queue
            .iter()
            .scan(self.started_at, |end, &recipe| {
                *end += seconds_of(catalog, recipe);
                Some(*end)
            })
            .collect()
    }

    /// Sekunden, bis der ganze Stapel fertig ist.
    pub fn stack_left(&self, catalog: &Catalog, now: Timestamp) -> u64 {
        self.finish_times(catalog).last().map_or(0, |end| end.saturating_sub(now))
    }
}

/// Wie oft lässt sich `recipe` noch einplanen? Begrenzt durch die knappste Zutat und die freien Plätze.
pub fn max_batches(state: &GameState, catalog: &Catalog, recipe: &FeedRecipe) -> u32 {
    let free = catalog.mill_queue_size().saturating_sub(state.mill.queue.len());
    let free = u32::try_from(free).unwrap_or(u32::MAX);
    recipe
        .ingredients
        .iter()
        .map(|(ware, need)| state.inventory.get(ware).copied().unwrap_or(0) / (*need).max(1))
        .fold(free, u32::min)
}

/// Zutaten für `n` Aufträge desselben Rezepts.
pub fn batch_ingredients(recipe: &FeedRecipe, n: u32) -> Vec<(String, u32)> {
    recipe.ingredients.iter().map(|(ware, need)| (ware.clone(), need.saturating_mul(n))).collect()
}

/// Nimmt einen wartenden Auftrag (Platz ≥ 1) aus der Schlange und erstattet alle Zutaten.
pub(crate) fn cancel(state: &mut GameState, catalog: &Catalog, index: usize) -> Result<Vec<Event>, ActionError> {
    if index >= state.mill.queue.len() {
        return Err(ActionError::NoMillJob);
    }
    if index == 0 {
        return Err(ActionError::MillJobRunning);
    }
    let recipe = state.mill.queue.remove(index);
    let refund = catalog.feed_recipe(recipe).map(|r| r.ingredients.clone()).unwrap_or_default();
    for (ware, amount) in refund {
        *state.inventory.entry(ware).or_insert(0) += amount;
    }
    Ok(vec![Event::MillCancelled { recipe }])
}
