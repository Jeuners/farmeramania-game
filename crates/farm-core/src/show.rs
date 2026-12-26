//! Sortenschau: alle 20 Stunden (echte Zeit) stellt man bis zu drei Sorten zu einem Thema aus. Die Punkte rechnet
//! der Kern (fest und nachprüfbar), die Figuren der Jury kommentieren nur.

use serde::{Deserialize, Serialize};

use crate::genome::{self, Genome, Pattern, Size};
use crate::seedlab::SEEDLAB_LEVEL;
use crate::{ActionError, Event, GameState, Timestamp};

/// Abstand zwischen zwei Schauen (Entscheidung 2026-10-23: 20 Stunden echte Zeit).
pub const SHOW_COOLDOWN_SECS: u64 = 20 * 3_600;
/// Startgeld je Schau.
pub const SHOW_FEE_CENTI: u64 = 300_00;
/// Höchstens so viele Sorten je Schau.
pub const MAX_ENTRIES: usize = 3;
/// Punkteschwellen für Bronze, Silber, Gold.
pub const MEDAL_SCORES: [u8; 3] = [40, 65, 85];
/// Belohnung je Schleife: (XP ganze Punkte, Münzen in Hundertsteln).
const REWARDS: [(u64, u64); 3] = [(1_500, 1_500_00), (3_000, 4_000_00), (6_000, 10_000_00)];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Show {
    /// Zählt die Schauen; bestimmt das nächste Thema.
    #[serde(default)]
    pub seq: u64,
    #[serde(default)]
    pub last_at: Option<Timestamp>,
    /// Gewonnene Schleifen insgesamt: Bronze, Silber, Gold.
    #[serde(default)]
    pub medals: [u32; 3],
    /// Ergebnis der letzten Schau (für die Anzeige).
    #[serde(default)]
    pub last: Option<ShowResult>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShowResult {
    pub theme: Theme,
    pub score: u8,
    /// 0 = Bronze, 1 = Silber, 2 = Gold; `None` = keine Schleife.
    pub medal: Option<u8>,
    /// Punkte je ausgestellter Sorte (Seltenheit + Thema).
    pub per_entry: Vec<(u32, u8)>,
    pub reward_centi: u64,
    pub xp_centi: u64,
    pub at: Timestamp,
}

/// Themen der Schau. Die Reihenfolge ist Teil des Spielstands-Formats (nur hinten anfügen).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Theme {
    RedAndRound,
    Giants,
    Striped,
    Speckled,
    TwoTone,
    Triad,
    ScentGarden,
    NightShow,
    GoldenShow,
    SkyBlue,
    SunYellow,
    OldLine,
    ButterflyMeadow,
}

impl Theme {
    pub const ALL: [Theme; 13] = [
        Theme::RedAndRound,
        Theme::Giants,
        Theme::Striped,
        Theme::Speckled,
        Theme::TwoTone,
        Theme::Triad,
        Theme::ScentGarden,
        Theme::NightShow,
        Theme::GoldenShow,
        Theme::SkyBlue,
        Theme::SunYellow,
        Theme::OldLine,
        Theme::ButterflyMeadow,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Theme::RedAndRound => "Rot und rund",
            Theme::Giants => "Riesen",
            Theme::Striped => "Gestreift",
            Theme::Speckled => "Gesprenkelt",
            Theme::TwoTone => "Zweifarbig",
            Theme::Triad => "Dreiklang",
            Theme::ScentGarden => "Duftgarten",
            Theme::NightShow => "Nachtschau",
            Theme::GoldenShow => "Goldene Schau",
            Theme::SkyBlue => "Blau wie der Himmel",
            Theme::SunYellow => "Sonnengelb",
            Theme::OldLine => "Alte Linie",
            Theme::ButterflyMeadow => "Schmetterlingswiese",
        }
    }

    /// Kurzer Hinweis, was die Jury sehen will.
    pub fn hint(self) -> &'static str {
        match self {
            Theme::RedAndRound => "rote und rosa Töne",
            Theme::Giants => "große Pflanzen, am besten Riesen",
            Theme::Striped => "gestreifte Sorten",
            Theme::Speckled => "gesprenkelte Sorten",
            Theme::TwoTone => "zwei Farben an einer Pflanze",
            Theme::Triad => "drei Sorten in drei Farben",
            Theme::ScentGarden => "Sorten mit Duft",
            Theme::NightShow => "Sorten mit Nachtglanz",
            Theme::GoldenShow => "Goldschimmer",
            Theme::SkyBlue => "blaue und türkise Töne",
            Theme::SunYellow => "gelbe und orange Töne",
            Theme::OldLine => "Sorten aus vielen Generationen",
            Theme::ButterflyMeadow => "Sorten, die Schmetterlinge anlocken",
        }
    }

    /// Ab welchem Level das Thema vorkommen kann (es braucht das passende Merkmal).
    pub fn min_level(self) -> u32 {
        match self {
            Theme::Striped | Theme::Speckled | Theme::TwoTone => genome::PATTERN_LEVEL,
            Theme::Giants => genome::SIZE_LEVEL,
            Theme::ScentGarden => genome::SCENT_LEVEL,
            Theme::NightShow => genome::GLOW_LEVEL,
            Theme::ButterflyMeadow => genome::BUTTERFLY_LEVEL,
            Theme::GoldenShow => genome::GOLD_LEVEL,
            _ => SEEDLAB_LEVEL,
        }
    }

    /// Wie gut passt eine Sorte (0..=1)?
    fn fit(self, g: &Genome, generation: u8) -> f32 {
        let hue_in = |set: &[u8]| set.contains(&g.hue) || set.contains(&g.hue2);
        match self {
            Theme::RedAndRound => f32::from(u8::from(hue_in(&[0, 1, 2, 3]))),
            Theme::Giants => match g.size {
                Size::Giant => 1.0,
                Size::Large => 0.6,
                _ => 0.0,
            },
            Theme::Striped => f32::from(u8::from(g.pattern == Pattern::Striped)),
            Theme::Speckled => f32::from(u8::from(g.pattern == Pattern::Speckled)),
            Theme::TwoTone => {
                if g.pattern == Pattern::TwoTone {
                    1.0
                } else if g.hue != g.hue2 && g.pattern != Pattern::Plain {
                    0.5
                } else {
                    0.0
                }
            }
            Theme::Triad => 0.0, // zählt über alle Sorten, siehe `score`
            Theme::ScentGarden => f32::from(u8::from(g.scent)),
            Theme::NightShow => f32::from(u8::from(g.glow)),
            Theme::GoldenShow => f32::from(u8::from(g.gold)),
            Theme::SkyBlue => f32::from(u8::from(hue_in(&[6, 7, 8]))),
            Theme::SunYellow => f32::from(u8::from(hue_in(&[10, 11, 12, 13]))),
            Theme::OldLine => (f32::from(generation) / 6.0).min(1.0),
            Theme::ButterflyMeadow => f32::from(u8::from(g.butterflies)),
        }
    }
}

/// Thema der nächsten Schau für dieses Level.
pub fn next_theme(show: &Show, level: u32) -> Theme {
    let open: Vec<Theme> = Theme::ALL.iter().copied().filter(|t| t.min_level() <= level).collect();
    let pick = genome::Rng::new(show.seq.wrapping_add(0x5eed)).below(open.len() as u32) as usize;
    open[pick]
}

/// „3 h 20 min“ bzw. „12 min“ für Wartezeiten.
pub fn format_wait(secs: u64) -> String {
    let minutes = secs.div_ceil(60);
    if minutes >= 60 { format!("{} h {} min", minutes / 60, minutes % 60) } else { format!("{minutes} min") }
}

/// Sekunden bis zur nächsten möglichen Schau (0 = jetzt).
pub fn wait_secs(show: &Show, now: Timestamp) -> u64 {
    show.last_at.map_or(0, |at| (at + SHOW_COOLDOWN_SECS).saturating_sub(now))
}

/// Punkteanteile: Seltenheit, Thema, Generation, Vielfalt (zusammen 100).
const RARITY_MAX: u32 = 35;
const THEME_POINTS: f32 = 45.0;
const GENERATION_MAX: f32 = 10.0;
const VARIETY_MAX: f32 = 10.0;

/// Seltenheit einer Sorte (0..=35).
fn rarity(g: &Genome) -> u32 {
    let mut points = 0;
    if g.pattern != Pattern::Plain {
        points += 6;
        if g.hue != g.hue2 {
            points += 4;
        }
    }
    points += match g.size {
        Size::Giant => 10,
        Size::Large => 5,
        Size::Small => 3,
        Size::Normal => 0,
    };
    points += [(g.scent, 6), (g.glow, 10), (g.butterflies, 8), (g.gold, 14)].iter().filter(|(on, _)| *on).map(|(_, p)| p).sum::<u32>();
    points.min(RARITY_MAX)
}

/// Punkte einer Ausstellung (0..=100) und je Sorte. `entries`: (Kennung, Genom, Generation, Mutterpflanze).
pub fn score(theme: Theme, entries: &[(u32, Genome, u8, String)]) -> (u8, Vec<(u32, u8)>) {
    if entries.is_empty() {
        return (0, Vec::new());
    }
    let n = entries.len() as f32;
    let per_entry: Vec<(u32, u8)> = entries.iter().map(|(id, g, gen, _)| (*id, (rarity(g) as f32 + THEME_POINTS * theme.fit(g, *gen)).round() as u8)).collect();
    let rarity_avg = entries.iter().map(|(_, g, _, _)| rarity(g) as f32).sum::<f32>() / n;
    let theme_points = if theme == Theme::Triad {
        let mut hues: Vec<u8> = entries.iter().map(|(_, g, _, _)| g.hue).collect();
        hues.sort_unstable();
        hues.dedup();
        THEME_POINTS * hues.len() as f32 / 3.0
    } else {
        THEME_POINTS * entries.iter().map(|(_, g, gen, _)| theme.fit(g, *gen)).sum::<f32>() / n
    };
    let generation = (entries.iter().map(|(_, _, gen, _)| f32::from(*gen)).sum::<f32>() / n * 2.0).min(GENERATION_MAX);
    let mut bases: Vec<&str> = entries.iter().map(|(_, _, _, base)| base.as_str()).collect();
    bases.sort_unstable();
    bases.dedup();
    let variety = (5.0 * (bases.len() as f32 - 1.0)).clamp(0.0, VARIETY_MAX);
    let total = (rarity_avg + theme_points + generation + variety).round().clamp(0.0, 100.0) as u8;
    (total, per_entry)
}

/// Schleife zu einer Punktzahl.
pub fn medal_for(score: u8) -> Option<u8> {
    MEDAL_SCORES.iter().rposition(|&min| score >= min).map(|i| i as u8)
}

/// Sorten ausstellen.
pub(crate) fn enter(state: &mut GameState, catalog: &crate::Catalog, now: Timestamp, entries: &[u32]) -> Result<Vec<Event>, ActionError> {
    let level = state.level(catalog);
    if level < SEEDLAB_LEVEL {
        return Err(ActionError::LevelTooLow { required: SEEDLAB_LEVEL, current: level });
    }
    let wait = wait_secs(&state.seedlab.show, now);
    if wait > 0 {
        return Err(ActionError::ShowCooldown { secs: wait });
    }
    let mut unique = entries.to_vec();
    unique.sort_unstable();
    unique.dedup();
    if entries.is_empty() || entries.len() > MAX_ENTRIES || unique.len() != entries.len() {
        return Err(ActionError::InvalidEntries);
    }
    let mut shown = Vec::with_capacity(entries.len());
    for id in entries {
        let v = state.seedlab.variety(*id).ok_or(ActionError::UnknownVariety)?;
        if v.showpieces == 0 {
            return Err(ActionError::NoShowpiece);
        }
        shown.push((v.id, v.genome, v.generation, v.base.clone()));
    }
    if state.coins < SHOW_FEE_CENTI {
        return Err(ActionError::NotEnoughCoins);
    }
    state.coins -= SHOW_FEE_CENTI;
    let theme = next_theme(&state.seedlab.show, level);
    let (points, per_entry) = score(theme, &shown);
    let medal = medal_for(points);
    let (xp, coins) = medal.map_or((0, 0), |m| REWARDS[m as usize]);
    let lab = &mut state.seedlab;
    for id in entries {
        if let Some(v) = lab.varieties.iter_mut().find(|v| v.id == *id) {
            v.showpieces -= 1;
            if let Some(m) = medal {
                v.medals[m as usize] += 1;
            }
        }
    }
    if let Some(m) = medal {
        lab.show.medals[m as usize] += 1;
    }
    lab.show.seq += 1;
    lab.show.last_at = Some(now);
    let result = ShowResult { theme, score: points, medal, per_entry: per_entry.clone(), reward_centi: coins, xp_centi: xp * 100, at: now };
    lab.show.last = Some(result);
    state.coins += coins;
    state.xp_centi += xp * 100;
    Ok(vec![Event::ShowJudged { theme, score: points, medal, reward_centi: coins, xp_centi: xp * 100, per_entry }])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn medal_thresholds() {
        assert_eq!(medal_for(39), None);
        assert_eq!(medal_for(40), Some(0));
        assert_eq!(medal_for(64), Some(0));
        assert_eq!(medal_for(65), Some(1));
        assert_eq!(medal_for(85), Some(2));
        assert_eq!(medal_for(100), Some(2));
    }
}
