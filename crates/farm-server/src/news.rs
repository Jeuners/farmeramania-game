//! Dorf-Anzeigen: kurze Meldungen des Servers im Dorfplatz, wenn jemand etwas Besonderes schafft.
//! Nur feste Vorlagen mit dem Spielernamen, nie Texte der Spieler (auch keine Sortennamen). Je Spieler abschaltbar
//! (`GameState::settings.village_news`).

use farm_core::{trait_label, Event};

/// Seltene Merkmale, die eine Anzeige wert sind.
const RARE: [&str; 5] = ["glow", "gold", "butterflies", "scent", "size:giant"];

fn milestone(level: u32) -> bool {
    level >= 10 && (level.is_multiple_of(10) || level == 25 || level == 75)
}

/// Anzeigen zu den Ereignissen eines Kommandos.
pub fn notices(name: &str, events: &[Event]) -> Vec<String> {
    let mut out = Vec::new();
    for event in events {
        match event {
            Event::LevelUp { level: 100 } => out.push(format!("{name} hat Level 100 erreicht und ist jetzt Saatmeister! Das Denkmal steht am Bahnhof.")),
            Event::LevelUp { level: 50 } => out.push(format!("{name} hat Level 50 erreicht – die Saatstube ist offen.")),
            Event::LevelUp { level } if milestone(*level) => out.push(format!("{name} hat Level {level} erreicht.")),
            Event::CrossFinished { new_traits, .. } => {
                let rare: Vec<String> = new_traits.iter().filter(|t| RARE.contains(&t.as_str())).map(|t| trait_label(t)).collect();
                if !rare.is_empty() {
                    out.push(format!("{name} hat in der Saatstube zum ersten Mal {} gezüchtet.", rare.join(" und ")));
                }
            }
            Event::ShowJudged { theme, medal: Some(2), .. } => out.push(format!("{name} holt Gold bei der Sortenschau „{}“.", theme.label())),
            Event::GardenBought { .. } => out.push(format!("{name} hat einen weiteren Garten gekauft.")),
            _ => {}
        }
    }
    out
}

/// Begrüßung eines neuen Spielers.
pub fn welcome(name: &str) -> String {
    format!("{name} ist neu im Dorf. Herzlich willkommen!")
}

#[cfg(test)]
mod tests {
    use super::*;
    use farm_core::Theme;

    #[test]
    fn milestones_rare_traits_and_gold_are_announced() {
        let events = vec![
            Event::LevelUp { level: 30 },
            Event::CrossFinished { variety: Some(1), new_traits: vec!["hue:3".into(), "glow".into()], duplicate: false, xp_centi: 0, refund_centi: 0 },
            Event::ShowJudged { theme: Theme::NightShow, score: 90, medal: Some(2), reward_centi: 0, xp_centi: 0, per_entry: vec![] },
        ];
        assert_eq!(
            notices("Ida", &events),
            vec![
                "Ida hat Level 30 erreicht.".to_string(),
                "Ida hat in der Saatstube zum ersten Mal Nachtglanz gezüchtet.".to_string(),
                "Ida holt Gold bei der Sortenschau „Nachtschau“.".to_string(),
            ]
        );
    }

    #[test]
    fn everyday_events_stay_quiet() {
        let events = vec![
            Event::LevelUp { level: 7 },
            Event::LevelUp { level: 33 },
            Event::CrossFinished { variety: Some(1), new_traits: vec!["hue:3".into(), "pattern:striped".into()], duplicate: false, xp_centi: 0, refund_centi: 0 },
            Event::ShowJudged { theme: Theme::Giants, score: 60, medal: Some(1), reward_centi: 0, xp_centi: 0, per_entry: vec![] },
            Event::Sold { item: "wheat".into(), quantity: 3, coins_centi: 1 },
        ];
        assert!(notices("Ida", &events).is_empty());
    }

    #[test]
    fn special_levels_have_their_own_words() {
        assert!(notices("Frieda", &[Event::LevelUp { level: 50 }])[0].contains("Saatstube"));
        assert!(notices("Frieda", &[Event::LevelUp { level: 100 }])[0].contains("Saatmeister"));
        assert_eq!(notices("Frieda", &[Event::LevelUp { level: 75 }]), vec!["Frieda hat Level 75 erreicht.".to_string()]);
    }
}
