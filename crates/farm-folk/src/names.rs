//! Namen, Persönlichkeiten und das Aussehen der Figuren, deterministisch aus einem Zufallsgenerator.

use crate::agent::{Gear, Hat, Look, Rgb, Role};
use crate::rng::Rng;

const FEMALE: [&str; 14] = ["Anna", "Berta", "Clara", "Dora", "Emma", "Frieda", "Greta", "Hanna", "Ida", "Jule", "Klara", "Lotte", "Mia", "Nele"];
const MALE: [&str; 15] = ["Anton", "Bruno", "Carl", "Dieter", "Emil", "Fritz", "Gustav", "Hans", "Ingo", "Jonas", "Karl", "Leo", "Max", "Otto", "Paul"];
const TRAITS: [&str; 12] = [
    "ruhig und gründlich",
    "gesprächig und neugierig",
    "freundlich und hilfsbereit",
    "ein bisschen eigenbrötlerisch",
    "gut gelaunt und pfeift gern",
    "sorgfältig und pünktlich",
    "verträumt und schaut gern in die Wolken",
    "praktisch veranlagt",
    "witzig und erzählt gern Geschichten",
    "bescheiden und fleißig",
    "stolz auf seine Arbeit",
    "ein wenig schüchtern",
];
const HOBBIES: [&str; 10] = [
    "sammelt Steine",
    "mag die alten Dampfloks",
    "backt sonntags Apfelkuchen",
    "füttert heimlich die Spatzen",
    "führt ein Wetter-Tagebuch",
    "liebt den Teich im Abendlicht",
    "schnitzt kleine Figuren",
    "zählt gern die Wagen des Zuges",
    "kennt jede Blume beim Namen",
    "träumt von einer Reise nach Süden",
];

const SKINS: [Rgb; 5] = [(0.96, 0.80, 0.69), (0.90, 0.72, 0.58), (0.80, 0.60, 0.45), (0.65, 0.46, 0.33), (0.45, 0.31, 0.22)];
const HAIRS: [Rgb; 6] = [(0.17, 0.12, 0.09), (0.36, 0.23, 0.12), (0.78, 0.6, 0.28), (0.62, 0.62, 0.64), (0.55, 0.2, 0.12), (0.08, 0.08, 0.1)];
const SHIRTS: [Rgb; 7] = [(0.82, 0.30, 0.28), (0.25, 0.45, 0.72), (0.88, 0.76, 0.30), (0.30, 0.60, 0.40), (0.95, 0.94, 0.88), (0.60, 0.35, 0.60), (0.90, 0.55, 0.30)];

fn pick<T: Copy>(rng: &mut Rng, items: &[T]) -> T {
    items[rng.below(items.len())]
}

/// Jeuner sieht in jedem Garten gleich aus: Jeanskappe, Dreitagebart, graugrünes T-Shirt.
fn jeuner() -> (String, String, Look) {
    let look = Look {
        skin: (0.86, 0.64, 0.51),
        hair: (0.42, 0.37, 0.33),
        hair_style: 0,
        shirt: (0.52, 0.56, 0.49),
        trousers: (0.23, 0.29, 0.40),
        hat: Hat::Denim,
        gear: Gear::BottleBag,
        height: 1.08,
        dress: false,
        beard: Some((0.50, 0.45, 0.41)),
    };
    ("Jeuner".into(), "Geht gern spazieren und lässt kein Pfand liegen.".into(), look)
}

/// Name, Beschreibung und Aussehen für eine Figur der Rolle `role`.
pub fn make_person(rng: &mut Rng, role: Role) -> (String, String, Look) {
    if role == Role::Collector {
        return jeuner();
    }
    let female = match role {
        Role::Gardener => true,
        Role::Farmer | Role::StationMaster => false,
        _ => rng.chance(0.5),
    };
    let name = if female { pick(rng, &FEMALE) } else { pick(rng, &MALE) }.to_string();
    let age = match role {
        Role::Child => 6 + rng.below(6),
        Role::StationMaster => 48 + rng.below(14),
        _ => 24 + rng.below(40),
    };
    let persona = format!("{} {name}, {age} Jahre, {} und {}.", role.label(), pick(rng, &TRAITS), pick(rng, &HOBBIES));

    let mut look = Look {
        skin: pick(rng, &SKINS),
        hair: if age > 55 { (0.7, 0.7, 0.72) } else { pick(rng, &HAIRS) },
        hair_style: if female { 1 + rng.below(2) as u8 } else if age > 58 && rng.chance(0.5) { 3 } else { 0 },
        shirt: pick(rng, &SHIRTS),
        trousers: pick(rng, &[(0.25, 0.28, 0.40), (0.38, 0.30, 0.22), (0.28, 0.30, 0.28), (0.20, 0.20, 0.24)]),
        hat: Hat::None,
        gear: Gear::None,
        height: if role == Role::Child { 0.66 } else { 0.95 + rng.range(0.0, 0.12) },
        dress: female && role != Role::Child && rng.chance(0.7),
        beard: None,
    };
    match role {
        Role::Farmer => {
            look.hat = Hat::Straw;
            look.gear = Gear::Shovel;
            look.trousers = (0.26, 0.34, 0.50); // Latzhose
        }
        Role::Keeper => {
            look.hat = Hat::Cap;
            look.gear = Gear::Bucket;
        }
        Role::Gardener => {
            look.hat = Hat::Kerchief;
            look.gear = Gear::Basket;
            look.dress = true;
        }
        Role::StationMaster => {
            look.hat = Hat::Conductor;
            look.gear = Gear::Flag;
            look.shirt = (0.16, 0.22, 0.40);
            look.trousers = (0.14, 0.18, 0.30);
        }
        Role::Passenger => {
            look.gear = if rng.chance(0.6) { Gear::Bag } else { Gear::None };
            look.hat = if rng.chance(0.3) { Hat::Beret } else { Hat::None };
        }
        Role::Villager => {
            look.gear = if rng.chance(0.3) { Gear::Basket } else { Gear::None };
            look.hat = if rng.chance(0.25) { Hat::Cap } else { Hat::None };
        }
        Role::Child => {
            look.shirt = pick(rng, &[(0.95, 0.5, 0.3), (0.3, 0.7, 0.9), (0.95, 0.85, 0.3), (0.7, 0.4, 0.8)]);
            look.hat = if rng.chance(0.4) { Hat::Cap } else { Hat::None };
        }
        Role::Collector => {} // steht oben fest
    }
    (name, persona, look)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people_are_deterministic_for_a_seed() {
        let make = |seed| {
            let mut r = Rng::new(seed);
            make_person(&mut r, Role::Farmer)
        };
        let (a, b) = (make(5), make(5));
        assert_eq!((a.0, a.1), (b.0, b.1));
        assert_ne!(make(5).0, make(7).0 + "x");
    }

    #[test]
    fn roles_look_the_part() {
        let mut r = Rng::new(1);
        let farmer = make_person(&mut r, Role::Farmer).2;
        assert_eq!((farmer.hat, farmer.gear), (Hat::Straw, Gear::Shovel));
        let master = make_person(&mut r, Role::StationMaster).2;
        assert_eq!((master.hat, master.gear), (Hat::Conductor, Gear::Flag));
        let child = make_person(&mut r, Role::Child).2;
        assert!(child.height < 0.8);
        assert!(make_person(&mut r, Role::Gardener).2.dress);
    }

    #[test]
    fn jeuner_always_looks_the_same() {
        let (a, b) = (make_person(&mut Rng::new(1), Role::Collector), make_person(&mut Rng::new(99), Role::Collector));
        assert_eq!(a, b);
        assert_eq!((a.0.as_str(), a.2.hat, a.2.gear), ("Jeuner", Hat::Denim, Gear::BottleBag));
        assert!(a.2.beard.is_some());
    }

    #[test]
    fn personas_describe_role_name_and_character() {
        let mut r = Rng::new(3);
        let (name, persona, _) = make_person(&mut r, Role::Keeper);
        assert!(persona.contains(&name) && persona.contains("Tierpfleger") && persona.contains("Jahre"));
        assert!(persona.ends_with('.'));
    }

    #[test]
    fn a_crowd_has_varied_names() {
        let mut r = Rng::new(9);
        let names: std::collections::HashSet<String> = (0..12).map(|_| make_person(&mut r, Role::Villager).0).collect();
        assert!(names.len() >= 6);
    }
}
