//! Sorten im Client: Namen („Melone „Rubinriese““), Namensvorschläge des Gärtners, Sprüche der Figuren und der Jury.
//! Alles aus festen Vorlagen und deterministisch; die Regeln stehen im Kern.

use farm_core::{Event, Genome, Pattern, Size, Theme, Variety};
use farm_folk::agent::Role;

/// Wortanfang je Farbton (gleiche Reihenfolge wie die Palette des Kerns).
const HUE_WORDS: [&str; 16] =
    ["Rubin", "Wein", "Rosé", "Fuchsia", "Amethyst", "Flieder", "Saphir", "Himmel", "Türkis", "Smaragd", "Limetten", "Sonnen", "Gold", "Bernstein", "Zimt", "Schnee"];
/// Wortende ohne besonderes Merkmal.
const PLAIN_ENDS: [&str; 6] = ["stern", "perle", "herz", "traum", "kind", "feder"];

/// Kennung, mit der eine Sorte als Auswahl im Shop-Zustand steht (`Game::selected`).
pub const SELECT_PREFIX: &str = "sorte:";

pub fn select_key(id: u32) -> String {
    format!("{SELECT_PREFIX}{id}")
}

pub fn selected_variety(selected: Option<&str>) -> Option<u32> {
    selected?.strip_prefix(SELECT_PREFIX)?.parse().ok()
}

/// Wortende nach dem auffälligsten Merkmal.
fn ending(g: &Genome, id: u32) -> &'static str {
    if g.gold {
        "glanz"
    } else if g.glow {
        "licht"
    } else if g.butterflies {
        "falter"
    } else if g.scent {
        "duft"
    } else if g.size == Size::Giant {
        "riese"
    } else if g.size == Size::Small {
        "zwerg"
    } else {
        match g.pattern {
            Pattern::Striped => "streif",
            Pattern::Speckled => "tupfen",
            Pattern::TwoTone => "zwilling",
            Pattern::Plain if g.size == Size::Large => "pracht",
            Pattern::Plain => PLAIN_ENDS[id as usize % PLAIN_ENDS.len()],
        }
    }
}

/// Automatischer Sortenname ohne Pflanze („Rubinriese“).
pub fn cultivar(g: &Genome, id: u32) -> String {
    format!("{}{}", HUE_WORDS[usize::from(g.hue) % HUE_WORDS.len()], ending(g, id))
}

/// Eigener oder automatischer Sortenname.
pub fn short_name(v: &Variety) -> String {
    v.name.clone().unwrap_or_else(|| cultivar(&v.genome, v.id))
}

/// Voller Anzeigename: Pflanze und Sortenname („Melone „Rubinriese““).
pub fn full_name(v: &Variety) -> String {
    format!("{} „{}“", crate::shop::display_name(&v.base), short_name(v))
}

/// Merkmale als kurze Zeile („Saphir, gestreift, Riese“).
pub fn traits_line(g: &Genome) -> String {
    let colour = farm_core::HUE_NAMES[usize::from(g.hue) % farm_core::HUE_NAMES.len()];
    let rest = g.describe();
    if rest.is_empty() { colour.to_string() } else { format!("{colour}, {rest}") }
}

/// Namensvorschläge des Gärtners (wechseln mit `n`).
pub fn suggestion(v: &Variety, n: usize) -> String {
    let hue = HUE_WORDS[usize::from(v.genome.hue) % HUE_WORDS.len()];
    let plant = crate::shop::display_name(&v.base);
    let options = [
        cultivar(&v.genome, v.id + 1),
        format!("{hue}{}", PLAIN_ENDS[(v.id as usize + n) % PLAIN_ENDS.len()]),
        "Schöne vom Bahnhof".to_string(),
        format!("{plant} Nr. {}", v.id),
        format!("Gärtners {hue}"),
        format!("{}-Generation {}", hue, v.generation),
    ];
    let pick = &options[n % options.len()];
    pick.chars().take(farm_core::NAME_MAX).collect()
}

/// Wer bei einem Ereignis der Saatstube etwas sagt.
pub fn folk_line(event: &Event) -> Option<(Role, String)> {
    match event {
        Event::Unlocked { level: 50, .. } => Some((Role::Gardener, "Samen vom Saatgutkontor! Lass uns was Eigenes ziehen (K).".into())),
        Event::CrossFinished { variety: Some(id), new_traits, .. } => {
            let lines = ["Eine neue Sorte! Schau gleich ins Sortenbuch.", "Die ist gelungen. Wie wollen wir sie nennen?", "So eine hatte noch keiner im Dorf."];
            let line = if new_traits.iter().any(|t| !t.starts_with("hue:")) { "Das hab ich noch nie gesehen: ein ganz neues Merkmal!" } else { lines[*id as usize % lines.len()] };
            Some((Role::Gardener, line.to_string()))
        }
        Event::ShowJudged { medal: Some(m), .. } => {
            let medal = ["Bronze", "Silber", "Gold"][usize::from(*m).min(2)];
            Some((Role::Villager, format!("{medal} bei der Sortenschau! Das spricht sich rum.")))
        }
        Event::Showpiece { .. } => Some((Role::Child, "Guck mal, ein Prachtexemplar!".into())),
        _ => None,
    }
}

/// Kommentar eines Jurymitglieds zu einer Schau (Rolle, Text). Feste Vorlagen; die Punkte stehen im Kern.
pub fn jury_line(role: Role, theme: Theme, score: u8, medal: Option<u8>) -> String {
    let good = medal.is_some();
    match (role, medal) {
        (Role::Gardener, Some(2)) => format!("„{}“ – besser kann man das Thema nicht treffen.", theme.label()),
        (Role::Gardener, _) if good => format!("Ordentlich gezüchtet. Für „{}“ fehlt noch ein Hauch.", theme.label()),
        (Role::Gardener, _) => format!("Für „{}“ such ich {}. Nächstes Mal!", theme.label(), theme.hint()),
        (Role::Villager, Some(2)) => "Das ganze Dorf redet davon!".into(),
        (Role::Villager, _) if good => format!("{score} Punkte, das lässt sich sehen."),
        (Role::Villager, _) => "Hübsch, aber die anderen Stände waren stärker.".into(),
        (Role::Child, _) if score >= 70 => "Die will ich in meinem Garten haben!".into(),
        (Role::Child, _) if good => "Die Farben sind toll!".into(),
        (Role::Child, _) => "Ich find sie trotzdem schön.".into(),
        _ => String::new(),
    }
}

/// Die drei Jurymitglieder in fester Reihenfolge.
pub const JURY: [Role; 3] = [Role::Gardener, Role::Villager, Role::Child];

#[cfg(test)]
mod tests {
    use super::*;
    use farm_core::Parent;

    fn variety(genome: Genome) -> Variety {
        Variety {
            id: 3,
            base: "melon".into(),
            name: None,
            genome,
            generation: 2,
            parents: (Parent::Plant("melon".into()), Parent::Plant("rose".into())),
            bred_at: 0,
            harvested: 0,
            showpieces: 0,
            medals: [0; 3],
        }
    }

    fn plain(hue: u8) -> Genome {
        Genome { hue, hue2: hue, pattern: Pattern::Plain, size: Size::Normal, scent: false, glow: false, butterflies: false, gold: false }
    }

    #[test]
    fn automatic_names_follow_colour_and_the_most_striking_trait() {
        assert_eq!(cultivar(&Genome { size: Size::Giant, ..plain(0) }, 1), "Rubinriese");
        assert_eq!(cultivar(&Genome { glow: true, size: Size::Giant, ..plain(6) }, 1), "Saphirlicht");
        assert_eq!(cultivar(&Genome { gold: true, ..plain(12) }, 1), "Goldglanz");
        assert_eq!(full_name(&variety(Genome { size: Size::Giant, ..plain(0) })), "Melone „Rubinriese“");
    }

    #[test]
    fn an_own_name_wins() {
        let mut v = variety(plain(0));
        v.name = Some("Omas Liebling".into());
        assert_eq!(full_name(&v), "Melone „Omas Liebling“");
    }

    #[test]
    fn suggestions_are_valid_names() {
        let v = variety(Genome { pattern: Pattern::Striped, ..plain(7) });
        for n in 0..12 {
            let s = suggestion(&v, n);
            assert!(farm_core::clean_name(&s).is_ok_and(|c| c.is_some()), "{s:?}");
        }
    }

    #[test]
    fn the_selection_key_roundtrips() {
        assert_eq!(selected_variety(Some(&select_key(12))), Some(12));
        assert_eq!(selected_variety(Some("wheat")), None);
        assert_eq!(selected_variety(None), None);
    }

    #[test]
    fn every_juror_has_something_to_say() {
        for theme in Theme::ALL {
            for (score, medal) in [(20, None), (50, Some(0)), (70, Some(1)), (90, Some(2))] {
                for role in JURY {
                    assert!(!jury_line(role, theme, score, medal).is_empty());
                }
            }
        }
    }
}
