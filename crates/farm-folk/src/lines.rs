//! Antworten aus Vorlagen: So sprechen die Figuren ohne Sprachmodell (und als Rückfall, wenn es nicht antwortet).
//! Pro Rolle und Absicht mehrere Sätze; die Auswahl ist pro Seed deterministisch.

use crate::agent::{Deposit, Role};

/// Was der Spieler gesagt oder getan hat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Greet,
    AskWork,
    AskTrain,
    Farewell,
    /// eine Bitte wurde angenommen
    Accept,
    /// die Bitte geht gerade nicht
    CannotDo,
    /// freier Text, den die Vorlage nicht versteht (ohne Sprachmodell)
    Unknown,
    /// das Sprachmodell antwortet nicht rechtzeitig
    Delay,
    /// Gespräch beendet (zu viele Wortwechsel)
    Enough,
}

impl Kind {
    pub const ALL: [Kind; 9] = [Kind::Greet, Kind::AskWork, Kind::AskTrain, Kind::Farewell, Kind::Accept, Kind::CannotDo, Kind::Unknown, Kind::Delay, Kind::Enough];
}

/// Einsetzbare Angaben; fehlende bleiben leer und die Vorlage kommt ohne sie aus.
#[derive(Debug, Clone, Default)]
pub struct Vars<'a> {
    /// was die Figur gerade tut, z. B. „erntet“
    pub activity: &'a str,
    /// die Bitte in Worten, z. B. „das Feld ernten“
    pub request: &'a str,
    /// Satz zum Zug, z. B. „Der Zug fährt in 8 Sekunden ein.“
    pub train: &'a str,
}

fn pick<'a>(options: &[&'a str], seed: u32) -> &'a str {
    options[(seed as usize) % options.len()]
}

fn greet(role: Role) -> &'static [&'static str] {
    match role {
        Role::Farmer => &["Tag! Das Wetter hält, die Felder danken's.", "Moin! Schön, dass du vorbeischaust.", "Na, auch draußen unterwegs?"],
        Role::Keeper => &["Hallo! Die Tiere freuen sich über Besuch.", "Grüß dich! Leise, sonst wecken wir die Küken.", "Tag! Pass auf, wo du hintrittst."],
        Role::Gardener => &["Hallo! Riech mal, die Blumen duften heute besonders.", "Schön dich zu sehen! Hast du schon die Beete gesehen?", "Grüß dich! Ein Tag für die Gartenschere."],
        Role::StationMaster => &["Guten Tag! Der Fahrplan hält, wie immer.", "Willkommen am Bahnhof! Alles pünktlich, versteht sich.", "Tag! Schön, dass jemand nach dem Rechten sieht."],
        Role::Passenger => &["Hallo! Ich warte noch auf den Zug.", "Ach, hallo! Ist das hier die richtige Bahnsteigseite?", "Grüß dich, schöne Gegend hier!"],
        Role::Villager => &["Hallo, Nachbar! Was gibt's Neues?", "Tag! Man sieht dich ja gar nicht mehr.", "Na, Besuch im Dorf? Immer gern."],
        Role::Child => &["Hallo! Willst du Verstecken spielen?", "Hi! Hast du den Zug gesehen? Der ist so laut!", "Oh, hallo! Ich hab einen Käfer gefunden!"],
        Role::Collector => &["Moin! Schöner Tag für eine Runde.", "Na du! Hast du leere Flaschen?", "Grüß dich! Ich dreh hier meine Runde."],
    }
}

fn farewell(role: Role) -> &'static [&'static str] {
    match role {
        Role::Farmer => &["Mach's gut, die Arbeit ruft!", "Bis bald, und gutes Wachstum!", "Tschüss, ich muss weiter."],
        Role::Keeper => &["Tschüss! Die Tiere warten schon.", "Bis später, ich muss füttern!", "Mach's gut, und schließ das Tor."],
        Role::Gardener => &["Bis bald! Die Beete rufen.", "Tschüss, vergiss das Gießen nicht!", "Mach's gut, und komm bald wieder."],
        Role::StationMaster => &["Auf Wiedersehen! Der Zug wartet nicht.", "Bis später, ich schau auf die Uhr.", "Gute Weiterreise, äh, Weiterarbeit!"],
        Role::Passenger => &["Tschüss, mein Zug kommt bestimmt gleich!", "Bis dann, gute Fahrt!", "Mach's gut, ich schau mal zum Gleis."],
        Role::Villager => &["Bis später, Nachbar!", "Tschüss, grüß die anderen!", "Man sieht sich!"],
        Role::Child => &["Tschüss! Komm bald wieder spielen!", "Bis gleich! Ich zähl bis zehn!", "Tschüss, ich muss zum Teich!"],
        Role::Collector => &["Bis dann, die nächste Tonne wartet!", "Mach's gut!", "Man sieht sich auf der nächsten Runde."],
    }
}

fn unknown(role: Role) -> &'static [&'static str] {
    match role {
        Role::Farmer => &["Hm, da muss ich passen. Frag mich lieber was über Felder.", "Das versteh ich nicht ganz, ich bin nur ein einfacher Bauer."],
        Role::Keeper => &["Wie bitte? Bei dem Muhen hab ich dich nicht verstanden.", "Hm, das weiß ich nicht. Aber ich weiß, wann die Kühe Hunger haben."],
        Role::Gardener => &["Oh, das ist mir zu hoch. Aber Blumen kenne ich gut.", "Wie meinst du das? Ich war mit den Rosen beschäftigt."],
        Role::StationMaster => &["Das steht nicht im Fahrplan, fürchte ich.", "Dazu kann ich leider nichts sagen, ohne Dienstvorschrift."],
        Role::Passenger => &["Entschuldige, ich war in Gedanken beim Fahrplan.", "Hm? Ich bin nur auf der Durchreise, da kenn ich mich nicht aus."],
        Role::Villager => &["Hm, davon hab ich noch nichts gehört.", "Das müsstest du jemand anderen fragen."],
        Role::Child => &["Häh? Das versteh ich nicht!", "Hihi, das ist komisch. Spielen wir lieber was!"],
        Role::Collector => &["Da muss ich beim Laufen drüber nachdenken.", "Hm, gute Frage. Erst mal die Tonne."],
    }
}

fn delay(role: Role) -> &'static [&'static str] {
    match role {
        Role::Child => &["Ähm … warte, ich muss kurz überlegen!"],
        Role::StationMaster => &["Moment, ich muss kurz auf die Uhr schauen."],
        _ => &["Hmm … lass mich kurz nachdenken.", "Ach, wie war das noch … ich überleg's mir."],
    }
}

/// Was Jeuner beim Fund ruft; `None`: in der Tonne war kein Pfand.
pub fn find_line(found: Option<Deposit>, seed: u32) -> &'static str {
    match found {
        Some(Deposit::Bottle) => pick(&["Eine Pfandflasche! 25 Cent!", "Ha! Pfand!", "Jawoll, eine Flasche!", "Wer wirft denn sowas weg?"], seed),
        Some(Deposit::Can) => pick(&["Eine Dose! 25 Cent!", "Jawoll, eine Dose!", "Die ist noch gut fürs Pfand!"], seed),
        None => pick(&["Nix drin. Weiter geht's.", "Nur Bananenschalen.", "Diesmal nicht."], seed),
    }
}

/// Was Jeuner sagt, wenn man ihn anklickt.
pub fn collector_line(total: u32, seed: u32) -> String {
    match total {
        0 => "Moin! Mal schauen, was die Tonnen hergeben.".into(),
        1 => "Moin! Ein Pfandstück hab ich schon.".into(),
        n => match seed % 3 {
            0 => format!("Moin! Schon {n} Mal Pfand gefunden."),
            1 => format!("{n} Stück bisher. Läuft!"),
            _ => format!("Kein Pfand bleibt liegen. Bisher {n} Stück!"),
        },
    }
}

/// Antwort für `kind` im Ton der Rolle. `trust` färbt die Begrüßung (Freunde werden wärmer begrüßt).
pub fn line(role: Role, kind: Kind, trust: i8, seed: u32, vars: &Vars) -> String {
    let text = match kind {
        Kind::Greet if trust >= 4 => pick(&["Schön, dich zu sehen, mein Freund!", "Da bist du ja wieder! Ich hab mich schon gefragt, wann du kommst."], seed).to_string(),
        Kind::Greet => pick(greet(role), seed).to_string(),
        Kind::Farewell => pick(farewell(role), seed).to_string(),
        Kind::Unknown => pick(unknown(role), seed).to_string(),
        Kind::Delay => pick(delay(role), seed).to_string(),
        Kind::AskWork => {
            if vars.activity.is_empty() {
                pick(&["Ach, ich schau, was so ansteht.", "Mal hier, mal da – es gibt immer was zu tun."], seed).to_string()
            } else {
                format!("{} Gerade {}.", pick(&["Ach, wie immer.", "Na, dies und das.", "Du siehst es ja."], seed), vars.activity)
            }
        }
        Kind::AskTrain => {
            if vars.train.is_empty() {
                "Der Zug? Der kommt, wenn er kommt.".to_string()
            } else {
                vars.train.to_string()
            }
        }
        Kind::Accept => {
            if vars.request.is_empty() {
                pick(&["Klar, mach ich!", "Gern, ich kümmer mich drum."], seed).to_string()
            } else {
                format!("{} Ich gehe gleich: {}.", pick(&["Klar!", "Gern!", "Mach ich!"], seed), vars.request)
            }
        }
        Kind::CannotDo => pick(&["Das geht gerade leider nicht.", "Tut mir leid, dafür ist gerade keine Zeit.", "Hm, im Moment nicht – frag später noch mal."], seed).to_string(),
        Kind::Enough => pick(&["So, ich muss jetzt wirklich weiter. Bis später!", "Genug geplaudert, die Arbeit wartet!"], seed).to_string(),
    };
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROLES: [Role; 8] = Role::ALL;

    #[test]
    fn every_role_has_a_line_for_every_kind_at_every_trust_level() {
        let vars = Vars { activity: "erntet", request: "das Feld ernten", train: "Der Zug fährt in 8 Sekunden ein." };
        for role in ROLES {
            for kind in Kind::ALL {
                for trust in -2..=5 {
                    for seed in 0..8 {
                        let l = line(role, kind, trust, seed, &vars);
                        assert!(!l.trim().is_empty(), "{role:?} {kind:?}");
                        assert!(l.chars().count() <= 160, "zu lang ({}): {l}", l.chars().count());
                        assert!(!l.contains('{') && !l.contains('}'), "unersetzter Platzhalter: {l}");
                    }
                }
            }
        }
    }

    #[test]
    fn lines_work_without_any_variables() {
        for role in ROLES {
            for kind in Kind::ALL {
                assert!(!line(role, kind, 0, 3, &Vars::default()).is_empty());
            }
        }
    }

    #[test]
    fn the_choice_is_deterministic_per_seed_and_varies_over_seeds() {
        let v = Vars::default();
        assert_eq!(line(Role::Farmer, Kind::Greet, 0, 5, &v), line(Role::Farmer, Kind::Greet, 0, 5, &v));
        let all: std::collections::HashSet<String> = (0..9).map(|s| line(Role::Farmer, Kind::Greet, 0, s, &v)).collect();
        assert!(all.len() >= 3);
    }

    #[test]
    fn roles_sound_different_and_friends_get_a_warmer_greeting() {
        let v = Vars::default();
        assert_ne!(line(Role::Farmer, Kind::Greet, 0, 0, &v), line(Role::Child, Kind::Greet, 0, 0, &v));
        assert_ne!(line(Role::Farmer, Kind::Greet, 0, 0, &v), line(Role::Farmer, Kind::Greet, 5, 0, &v));
    }

    #[test]
    fn the_reply_mentions_what_the_character_is_doing_or_asked_to_do() {
        let v = Vars { activity: "gießt", request: "die Blumen gießen", train: "" };
        assert!(line(Role::Gardener, Kind::AskWork, 0, 0, &v).contains("gießt"));
        assert!(line(Role::Gardener, Kind::Accept, 0, 0, &v).contains("die Blumen gießen"));
    }

    #[test]
    fn no_line_breaks_the_fourth_wall() {
        for role in ROLES {
            for kind in Kind::ALL {
                for seed in 0..9 {
                    let l = line(role, kind, 0, seed, &Vars::default()).to_lowercase();
                    for word in ["ki ", " ki", "sprachmodell", "assistent", "prompt", "json", "system"] {
                        assert!(!l.contains(word), "{l}");
                    }
                }
            }
        }
    }
}
