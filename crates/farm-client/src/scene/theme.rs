//! Gartenarten der Szenerie: Farben und „Rezept“ (was wie oft aufgestellt wird).
//! Die Zuordnung Layout → Thema ist Prototyp und leicht zu ändern.

use super::Kind;

pub type Rgb = (f32, f32, f32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Meadow,
    Village,
    Forest,
    Tropical,
    Winter,
}

pub fn theme_for(layout: usize) -> Theme {
    match layout {
        1 | 11 | 12 => Theme::Village,
        4 | 13 => Theme::Forest,
        3 | 6 | 9 => Theme::Tropical,
        8 | 10 | 14 => Theme::Winter,
        _ => Theme::Meadow,
    }
}

pub struct Palette {
    pub grass: Rgb,
    pub grass_light: Rgb,
    pub grass_dark: Rgb,
    pub foliage: [Rgb; 3],
    pub water: Rgb,
    pub shore: Rgb,
}

/// Was in einem Garten dieser Art aufgestellt wird.
pub struct Recipe {
    pub ponds: usize,
    pub houses: usize,
    pub barns: usize,
    /// Gewichtete Füllung (Bäume, Büsche, Steine …)
    pub fill: &'static [(Kind, u32)],
    /// Dichte der Füllung je freier Kachelfläche
    pub density: f32,
}

impl Theme {
    pub fn palette(self) -> Palette {
        match self {
            Theme::Meadow => Palette {
                grass: (0.36, 0.62, 0.22),
                grass_light: (0.45, 0.72, 0.28),
                grass_dark: (0.28, 0.50, 0.18),
                foliage: [(0.20, 0.50, 0.18), (0.28, 0.60, 0.20), (0.18, 0.42, 0.16)],
                water: (0.25, 0.52, 0.82),
                shore: (0.78, 0.72, 0.5),
            },
            Theme::Village => Palette {
                grass: (0.42, 0.64, 0.24),
                grass_light: (0.52, 0.74, 0.30),
                grass_dark: (0.33, 0.52, 0.19),
                foliage: [(0.24, 0.52, 0.18), (0.34, 0.62, 0.20), (0.45, 0.62, 0.18)],
                water: (0.25, 0.52, 0.82),
                shore: (0.78, 0.72, 0.5),
            },
            Theme::Forest => Palette {
                grass: (0.22, 0.42, 0.20),
                grass_light: (0.28, 0.50, 0.24),
                grass_dark: (0.16, 0.33, 0.15),
                foliage: [(0.10, 0.32, 0.16), (0.14, 0.40, 0.20), (0.08, 0.26, 0.13)],
                water: (0.20, 0.42, 0.62),
                shore: (0.5, 0.45, 0.32),
            },
            Theme::Tropical => Palette {
                grass: (0.62, 0.78, 0.36),
                grass_light: (0.72, 0.86, 0.44),
                grass_dark: (0.50, 0.68, 0.28),
                foliage: [(0.18, 0.62, 0.28), (0.26, 0.72, 0.32), (0.14, 0.52, 0.24)],
                water: (0.18, 0.68, 0.82),
                shore: (0.93, 0.85, 0.60),
            },
            Theme::Winter => Palette {
                grass: (0.83, 0.88, 0.94),
                grass_light: (0.90, 0.93, 0.97),
                grass_dark: (0.70, 0.78, 0.88),
                foliage: [(0.12, 0.36, 0.26), (0.16, 0.44, 0.30), (0.10, 0.30, 0.22)],
                water: (0.55, 0.78, 0.92),
                shore: (0.85, 0.9, 0.95),
            },
        }
    }

    pub fn recipe(self) -> Recipe {
        match self {
            Theme::Meadow => Recipe {
                ponds: 1,
                houses: 1,
                barns: 0,
                fill: &[(Kind::Oak, 4), (Kind::Birch, 4), (Kind::Bush, 5), (Kind::Rock, 1), (Kind::Haystack, 1), (Kind::Fence, 2), (Kind::Bench, 1), (Kind::Well, 1), (Kind::Scarecrow, 2), (Kind::Flowers, 3)],
                density: 0.06,
            },
            Theme::Village => Recipe {
                ponds: 1,
                houses: 5,
                barns: 1,
                fill: &[(Kind::Oak, 3), (Kind::Birch, 2), (Kind::Bush, 3), (Kind::Haystack, 2), (Kind::Fence, 3), (Kind::Rock, 1), (Kind::Well, 2), (Kind::Flowers, 4), (Kind::Bench, 1)],
                density: 0.05,
            },
            Theme::Forest => Recipe {
                ponds: 1,
                houses: 1,
                barns: 0,
                fill: &[(Kind::Pine, 10), (Kind::Oak, 2), (Kind::Bush, 3), (Kind::Rock, 3), (Kind::Flowers, 2)],
                density: 0.09,
            },
            Theme::Tropical => Recipe {
                ponds: 2,
                houses: 2,
                barns: 0,
                fill: &[(Kind::Palm, 8), (Kind::Bush, 4), (Kind::Rock, 2), (Kind::Flowers, 3), (Kind::Well, 1)],
                density: 0.06,
            },
            Theme::Winter => Recipe {
                ponds: 1,
                houses: 3,
                barns: 0,
                fill: &[(Kind::Pine, 9), (Kind::Bush, 2), (Kind::Rock, 2), (Kind::Well, 1), (Kind::Flowers, 1)],
                density: 0.07,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_layout_has_a_theme_and_the_farm_garden_is_a_village() {
        for layout in 0..15 {
            let _ = theme_for(layout).palette();
        }
        assert_eq!(theme_for(1), Theme::Village);
        assert_eq!(theme_for(4), Theme::Forest);
        assert_eq!(theme_for(3), Theme::Tropical);
    }

    #[test]
    fn themes_look_different() {
        let themes = [Theme::Meadow, Theme::Village, Theme::Forest, Theme::Tropical, Theme::Winter];
        for (i, a) in themes.iter().enumerate() {
            for b in &themes[i + 1..] {
                assert_ne!(a.palette().grass, b.palette().grass, "{a:?} und {b:?} haben dieselbe Grasfarbe");
            }
        }
    }

    #[test]
    fn recipes_match_the_character_of_the_theme() {
        let kinds = |t: Theme| t.recipe().fill.iter().map(|(k, _)| *k).collect::<Vec<_>>();
        assert!(kinds(Theme::Tropical).contains(&Kind::Palm) && !kinds(Theme::Tropical).contains(&Kind::Pine));
        assert!(kinds(Theme::Forest).contains(&Kind::Pine) && !kinds(Theme::Forest).contains(&Kind::Palm));
        assert!(!kinds(Theme::Winter).contains(&Kind::Palm));
        assert!(Theme::Village.recipe().houses > Theme::Meadow.recipe().houses);
    }

    #[test]
    fn the_new_decorations_show_up_in_the_gardens() {
        let kinds = |t: Theme| t.recipe().fill.iter().map(|(k, _)| *k).collect::<Vec<_>>();
        assert!(kinds(Theme::Village).contains(&Kind::Well), "im Dorf steht ein Brunnen");
        assert!(kinds(Theme::Village).contains(&Kind::Flowers) && kinds(Theme::Tropical).contains(&Kind::Flowers));
        assert!(kinds(Theme::Meadow).contains(&Kind::Scarecrow), "auf der Wiese steht eine Vogelscheuche");
        for theme in [Theme::Meadow, Theme::Village, Theme::Forest, Theme::Tropical, Theme::Winter] {
            assert!(!kinds(theme).is_empty(), "{theme:?}");
        }
    }

    #[test]
    fn every_kind_fits_on_the_board() {
        for kind in [Kind::Well, Kind::Scarecrow, Kind::Flowers] {
            let r = kind.radius();
            assert!(r > 0.0 && r < 1.0, "{kind:?}: {r}");
        }
    }
}
