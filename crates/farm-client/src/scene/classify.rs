//! Wie sieht ein Item aus? Ordnet jedes Item einer Modell-Familie zu und leitet Farben aus dem Namen
//! ab (Stichwörter, sonst ein stabiler Hash). Reine Logik, ohne Grafik; dasselbe Item sieht immer gleich aus.

use super::theme::Rgb;

/// FNV-1a: stabiler Hash über die Bytes des Namens.
pub fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3))
}

/// Name ohne Upgrade-Zusatz und in Kleinbuchstaben: `apple_1` und `Apple_upgrade_2` → `apple`.
pub fn base_name(id: &str) -> String {
    let lower = id.to_lowercase();
    let stem = match lower.rsplit_once("_upgrade_") {
        Some((base, n)) if n.chars().all(|c| c.is_ascii_digit()) => base.to_string(),
        _ => lower,
    };
    match stem.rsplit_once('_') {
        Some((base, n)) if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => base.to_string(),
        _ => stem,
    }
}

fn has(name: &str, words: &[&str]) -> bool {
    words.iter().any(|w| name.contains(w))
}

fn pick<T: Copy>(name: &str, options: &[T]) -> T {
    options[(hash(name) % options.len() as u64) as usize]
}

const fn c(r: u8, g: u8, b: u8) -> Rgb {
    (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0)
}

// ---------- Pflanzen ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlantClass {
    Grain,
    Leafy,
    Root,
    Flower,
    Fruiting,
    Generic,
}

pub fn plant_class(id: &str) -> PlantClass {
    let n = base_name(id);
    if has(&n, &["wheat", "oat", "rye", "barley", "maize", "corn", "millet", "rice", "hay", "grass", "reed", "bamboo", "sorghum"]) {
        PlantClass::Grain
    } else if has(&n, &["carrot", "potato", "beet", "radish", "turnip", "onion", "garlic", "ginger", "yam", "parsnip", "celeriac", "leek", "root"]) {
        PlantClass::Root
    } else if has(&n, &["salad", "cabbage", "spinach", "lettuce", "cress", "celery", "herb", "basil", "mint", "parsley", "thyme", "sage", "kale", "chard", "rhubarb", "fennel", "clover", "fern", "moss"]) {
        PlantClass::Leafy
    } else if has(&n, &["flower", "rose", "tulip", "orchid", "lily", "daisy", "violet", "viola", "poppy", "lavender", "sunflower", "peony", "iris", "begonia", "daffodil", "cornflower", "chamomile", "aster", "lotus", "hibiscus", "petunia", "blossom", "bloom", "carnation", "marigold"]) {
        PlantClass::Flower
    } else if has(&n, &["strawberry", "tomato", "pepper", "pumpkin", "melon", "cucumber", "berry", "bean", "pea", "soya", "grape", "chili", "paprika", "aubergine", "eggplant", "zucchini", "squash", "hop"]) {
        PlantClass::Fruiting
    } else {
        PlantClass::Generic
    }
}

const LEAF_GREENS: [Rgb; 5] = [c(70, 140, 52), c(92, 160, 60), c(56, 120, 48), c(108, 168, 66), c(48, 112, 62)];

pub fn leaf_color(id: &str) -> Rgb {
    pick(&base_name(id), &LEAF_GREENS)
}

/// Farbe der reifen Pflanze (Ähre, Frucht, Blüte, Rübe). Aus der Palette des Kerns, damit gezüchtete Sorten
/// dieselben Farbtöne wie ihre Eltern haben.
pub fn ripe_color(id: &str) -> Rgb {
    super::variety::hue_rgb(farm_core::natural_hue(id))
}

// ---------- Bäume ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeClass {
    Broadleaf,
    Conifer,
    Palm,
}

pub fn tree_class(id: &str) -> TreeClass {
    let n = base_name(id);
    if has(&n, &["pine", "fir", "spruce", "larch", "cedar", "cypress", "conifer", "juniper", "yew"]) {
        TreeClass::Conifer
    } else if has(&n, &["palm", "coconut", "banana", "date", "papaya", "mango", "dragonfruit", "agave", "cycad"]) {
        TreeClass::Palm
    } else {
        TreeClass::Broadleaf
    }
}

pub fn crown_color(id: &str) -> Rgb {
    let n = base_name(id);
    if has(&n, &["maple", "autumn", "cherryblossom", "sakura"]) {
        return c(196, 84, 40);
    }
    pick(&n, &[c(52, 128, 50), c(70, 148, 56), c(40, 108, 52), c(88, 160, 62)])
}

// ---------- Tiere ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plan {
    Bird,
    Quadruped,
    Rabbit,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnimalStyle {
    pub plan: Plan,
    pub body: Rgb,
    pub accent: Rgb,
    pub spots: bool,
    pub wool: bool,
    pub horns: bool,
    pub comb: bool,
    /// Körpergröße relativ zu einem Schaf
    pub size: f32,
}

/// Aussehen eines Tiers. Gezüchtete Rassen tragen die Farbe, die ihr Name verspricht, sonst sähe man den Zuchterfolg nicht.
pub fn animal_style(id: &str) -> AnimalStyle {
    let style = species_style(id);
    match base_name(id).as_str() {
        "brownchicken" => AnimalStyle { body: c(150, 88, 46), ..style },
        "whiterabbit" => AnimalStyle { body: c(250, 249, 246), ..style },
        "blacksheep" => AnimalStyle { body: c(54, 50, 52), accent: c(112, 104, 102), ..style },
        "spottedcow" => AnimalStyle { accent: c(156, 82, 40), ..style },
        "dwarfgoat" => AnimalStyle { body: c(188, 140, 92), accent: c(84, 60, 44), size: 0.6, ..style },
        "pinkpig" => AnimalStyle { body: c(255, 128, 172), accent: c(226, 84, 134), ..style },
        "mallardduck" => AnimalStyle { body: c(98, 122, 92), ..style },
        "greygoose" => AnimalStyle { body: c(146, 146, 150), ..style },
        "bronzeturkey" => AnimalStyle { body: c(190, 120, 46), ..style },
        "chestnuthorse" => AnimalStyle { body: c(136, 52, 26), accent: c(84, 30, 18), ..style },
        "woollyllama" => AnimalStyle { body: c(248, 240, 222), wool: true, ..style },
        "greydonkey" => AnimalStyle { body: c(150, 152, 158), accent: c(74, 76, 82), ..style },
        _ => style,
    }
}

fn species_style(id: &str) -> AnimalStyle {
    let n = base_name(id);
    let base = AnimalStyle { plan: Plan::Quadruped, body: c(150, 120, 90), accent: c(70, 50, 40), spots: false, wool: false, horns: false, comb: false, size: 1.0 };
    let bird = |body, accent, comb, size| AnimalStyle { plan: Plan::Bird, body, accent, comb, size, ..base };
    if has(&n, &["chicken", "hen", "rooster", "cuckoo", "pheasant"]) {
        return bird(c(246, 244, 236), c(224, 70, 52), true, 0.8);
    }
    if has(&n, &["duck", "goose", "swan", "pigeon", "dove"]) {
        return bird(c(250, 248, 240), c(240, 160, 40), false, 0.9);
    }
    if has(&n, &["turkey", "eagle", "crow", "owl", "parrot", "stork", "kiwibird", "kingfisher", "ostrich", "flamingo"]) {
        return bird(c(140, 96, 64), c(210, 60, 50), false, 1.0);
    }
    if has(&n, &["sheep", "lamb"]) {
        return AnimalStyle { body: c(246, 244, 238), accent: c(52, 44, 40), wool: true, ..base };
    }
    if has(&n, &["caprine", "goat"]) {
        return AnimalStyle { body: c(236, 228, 210), accent: c(120, 100, 80), horns: true, size: 0.95, ..base };
    }
    if has(&n, &["cow", "bull", "ox"]) {
        return AnimalStyle { body: c(248, 246, 242), accent: c(40, 36, 36), spots: true, horns: true, size: 1.35, ..base };
    }
    if has(&n, &["pork", "pig", "boar"]) {
        return AnimalStyle { body: c(244, 170, 170), accent: c(214, 120, 128), size: 1.05, ..base };
    }
    if has(&n, &["llama"]) {
        return AnimalStyle { body: c(206, 176, 132), accent: c(120, 92, 64), size: 1.3, ..base };
    }
    if has(&n, &["donkey"]) {
        return AnimalStyle { body: c(122, 102, 86), accent: c(58, 46, 40), size: 1.25, ..base };
    }
    if has(&n, &["horse", "zebra", "camel", "giraffe", "moose", "reindeer"]) {
        return AnimalStyle { body: c(150, 98, 60), accent: c(60, 38, 28), size: 1.45, ..base };
    }
    if has(&n, &["rabbit", "hare", "bunny", "hamster", "mouse", "squirrel"]) {
        return AnimalStyle { plan: Plan::Rabbit, body: c(178, 146, 112), accent: c(240, 170, 180), size: 0.7, ..base };
    }
    if has(&n, &["bear", "dog", "wolf", "fox", "feline", "cat", "lion", "tiger", "monkey", "panda"]) {
        return AnimalStyle { body: pick(&n, &[c(122, 84, 56), c(212, 140, 60), c(90, 90, 96), c(236, 226, 204)]), accent: c(48, 36, 30), size: 1.1, ..base };
    }
    // alle übrigen: stabile Fantasiefarben und ein Körperplan aus dem Namen
    let plan = pick(&n, &[Plan::Quadruped, Plan::Bird, Plan::Rabbit, Plan::Quadruped]);
    let body = pick(&n, &[c(150, 120, 90), c(214, 170, 90), c(120, 140, 160), c(190, 120, 130), c(110, 150, 110), c(220, 200, 150)]);
    AnimalStyle { plan, body, accent: c(60, 46, 40), spots: hash(&n).is_multiple_of(5), size: 0.9 + (hash(&n) % 5) as f32 * 0.1, ..base }
}

// ---------- Deko ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decor {
    Pine,
    Tree,
    House,
    Pond,
    Rock,
    Lamp,
    Bench,
    Barrel,
    FlowerBed,
    Haystack,
    Gift,
    Pedestal,
    Fence,
    Scarecrow,
    Well,
    Windmill,
    Birdhouse,
    Statue,
    FlowerPot,
    Greenhouse,
    Gazebo,
}

pub fn decor_kind(id: &str) -> Decor {
    let n = base_name(id);
    // Genaue Namen zuerst: „birdhouse“ ist kein Haus und „flowerpot“ kein Fass
    let exact = match n.as_str() {
        "fence" => Some(Decor::Fence),
        "scarecrow" => Some(Decor::Scarecrow),
        "well" => Some(Decor::Well),
        "windmill" => Some(Decor::Windmill),
        "birdhouse" => Some(Decor::Birdhouse),
        "statue" => Some(Decor::Statue),
        "flowerpot" => Some(Decor::FlowerPot),
        "greenhouse" => Some(Decor::Greenhouse),
        "gazebo" => Some(Decor::Gazebo),
        _ => None,
    };
    if let Some(kind) = exact {
        return kind;
    }
    if has(&n, &["pine", "fir", "spruce", "conifer"]) {
        Decor::Pine
    } else if has(&n, &["tree", "bush", "hedge", "oak", "birch"]) {
        Decor::Tree
    } else if has(&n, &["house", "lodge", "hut", "igloo", "cabin", "cottage", "shed", "tent", "barn", "tower", "castle", "windmill"]) {
        Decor::House
    } else if has(&n, &["lake", "pond", "pool", "fountain", "water"]) {
        Decor::Pond
    } else if has(&n, &["stone", "rock", "boulder", "statue"]) {
        Decor::Rock
    } else if has(&n, &["lamp", "lantern", "torch", "candle", "light"]) {
        Decor::Lamp
    } else if has(&n, &["bench", "chair", "table", "seat"]) {
        Decor::Bench
    } else if has(&n, &["barrel", "axe", "bucket", "crate", "box", "chest", "vase", "pot"]) {
        Decor::Barrel
    } else if has(&n, &["flower", "bed", "garden", "plant", "rose", "tulip"]) {
        Decor::FlowerBed
    } else if has(&n, &["hay", "straw"]) {
        Decor::Haystack
    } else if has(&n, &["gift", "present", "giver", "package", "paket"]) {
        Decor::Gift
    } else {
        Decor::Pedestal
    }
}

/// Eine kräftige Farbe für Deko und Geschenke, aus dem Namen abgeleitet.
pub fn accent_color(id: &str) -> Rgb {
    pick(&base_name(id), &[c(214, 62, 72), c(70, 130, 220), c(238, 190, 44), c(80, 170, 110), c(168, 96, 200), c(240, 130, 50)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use farm_core::{Catalog, ItemKind};

    #[test]
    fn hashing_is_stable_and_spreads() {
        assert_eq!(hash("apple"), hash("apple"));
        assert_ne!(hash("apple"), hash("apply"));
    }

    #[test]
    fn upgrade_suffixes_do_not_change_the_look() {
        assert_eq!(base_name("Apple_upgrade_2"), "apple");
        assert_eq!(base_name("plum_1"), "plum");
        assert_eq!(base_name("chicken_upgrade_0"), "chicken");
        assert_eq!(base_name("sunflower"), "sunflower");
        assert_eq!(animal_style("chicken_upgrade_0"), animal_style("chicken"));
        assert_eq!(ripe_color("apple_2"), ripe_color("apple"));
    }

    #[test]
    fn well_known_plants_are_classified_sensibly() {
        for (id, class) in [
            ("wheat", PlantClass::Grain),
            ("maize", PlantClass::Grain),
            ("carrot", PlantClass::Root),
            ("potatoes", PlantClass::Root),
            ("salad", PlantClass::Leafy),
            ("tulip", PlantClass::Flower),
            ("sunflower", PlantClass::Flower),
            ("strawberry", PlantClass::Fruiting),
            ("tomatoes", PlantClass::Fruiting),
        ] {
            assert_eq!(plant_class(id), class, "{id}");
        }
    }

    #[test]
    fn trees_and_animals_get_their_families() {
        assert_eq!(tree_class("apple"), TreeClass::Broadleaf);
        assert_eq!(tree_class("coconut"), TreeClass::Palm);
        assert_eq!(tree_class("pine3"), TreeClass::Conifer);
        assert_eq!(animal_style("chicken").plan, Plan::Bird);
        assert!(animal_style("chicken").comb);
        assert!(animal_style("sheep").wool);
        assert!(animal_style("cow").spots && animal_style("cow").horns);
        assert_eq!(animal_style("rabbit").plan, Plan::Rabbit);
        assert!(animal_style("cow").size > animal_style("chicken").size);
    }

    #[test]
    fn every_bred_animal_looks_different_from_its_parents() {
        let catalog = Catalog::embedded().unwrap();
        let mut seen = 0;
        for item in catalog.items() {
            let Some(recipe) = catalog.breeding(&item.id) else { continue };
            let (p, k) = (animal_style(&recipe.parent), animal_style(&recipe.child));
            let diff = |a: Rgb, b: Rgb| (a.0 - b.0).abs() + (a.1 - b.1).abs() + (a.2 - b.2).abs();
            assert!(diff(p.body, k.body) + diff(p.accent, k.accent) > 0.25, "{} sieht aus wie {}", recipe.child, recipe.parent);
            seen += 1;
        }
        assert_eq!(seen, 12);
    }

    #[test]
    fn decor_names_map_to_fitting_models() {
        assert_eq!(decor_kind("firtree"), Decor::Pine);
        assert_eq!(decor_kind("igloo"), Decor::House);
        assert_eq!(decor_kind("lakebig"), Decor::Pond);
        assert_eq!(decor_kind("parkbenchblue"), Decor::Bench);
        assert_eq!(decor_kind("barrelorange"), Decor::Barrel);
        assert_eq!(decor_kind("irgendwas"), Decor::Pedestal);
    }

    #[test]
    fn no_decoration_in_the_shop_is_just_a_placeholder() {
        let catalog = Catalog::embedded().unwrap();
        for item in catalog.items().iter().filter(|i| i.kind == ItemKind::Vanity) {
            assert_ne!(decor_kind(&item.id), Decor::Pedestal, "{} hat kein eigenes Modell", item.id);
        }
    }

    #[test]
    fn colors_are_valid_for_every_item_in_the_game() {
        let catalog = Catalog::embedded().unwrap();
        let ok = |c: Rgb| [c.0, c.1, c.2].iter().all(|v| (0.0..=1.0).contains(v));
        for item in catalog.items() {
            assert!(ok(leaf_color(&item.id)) && ok(ripe_color(&item.id)) && ok(crown_color(&item.id)) && ok(accent_color(&item.id)));
            let a = animal_style(&item.id);
            assert!(ok(a.body) && ok(a.accent) && a.size > 0.4 && a.size < 2.0, "{}", item.id);
        }
    }

    #[test]
    fn most_plants_and_animals_get_a_specific_family() {
        let catalog = Catalog::embedded().unwrap();
        let plants: Vec<_> = catalog.items().iter().filter(|i| i.kind == ItemKind::Plant && i.is_buyable).collect();
        let specific = plants.iter().filter(|i| plant_class(&i.id) != PlantClass::Generic).count();
        assert!(specific * 100 / plants.len() >= 45, "nur {specific} von {} Pflanzen erkannt", plants.len());
    }

    #[test]
    fn different_items_get_different_looks() {
        let reds = ["tomato", "strawberry", "radish"].map(ripe_color);
        let blues = ["blueberry", "lavender"].map(ripe_color);
        assert_ne!(reds[0], blues[0]);
        let styles: std::collections::HashSet<String> =
            ["zebra", "frog", "otter", "llama", "dodo", "axolotl", "mole"].iter().map(|n| format!("{:?}", animal_style(n).body)).collect();
        assert!(styles.len() >= 3, "Fantasietiere sehen zu gleich aus");
    }
}
