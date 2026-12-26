//! Schaufarm für Screenshots und Videos: ein gestalteter Garten (Wegekreuz, Pavillon, Regenbogen-Blumen,
//! Obstgarten, Tierweiden, leuchtende Sortenbeete), Level 100 mit Denkmal am Bahnhof.
//!
//!   cargo run --release -p farm-session --example schaufarm -- <ziel.json>
//!
//! Die Datei als `save-schaufarm.json` in den Spielordner legen, dann im Menü „Spielstand wählen“.
//! Alles wächst ab dem Erzeugen weiter: frisch erzeugt ist der Garten am schönsten.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use farm_core::{Catalog, Command, GameState, Genome, Parent, Pattern, Size, Variety};
use farm_session::{GameBackend, LocalBackend};

/// Großes quadratisches Raster (18 × 18 Kacheln ab x = 2, y = 2).
const LAYOUT: usize = 4;
const ORIGIN: u8 = 2;

/// Gestaltungsplan, 18 × 18. Großbuchstabe = 2×2-Objekt (linke obere Ecke), `+` = davon belegt, `.` = Wiese/Weg.
const PLAN: [&str; 18] = [
    "abcdefga..oooooooo",
    "bcdefgab..........",
    "cdefgabc..pppppppp",
    "defgabcd.x........",
    "efgabcde..qqqqqqqq",
    "fgabcdef.y........",
    "gabcdefg..rrrrrrrr",
    "abcdefgL..L.......",
    "......n.G+..n.....",
    "........++........",
    "LH+I+J+K+.LVVVVVVV",
    ".++.+.+.+..WWWWWWW",
    ".M+N+O+P+..VVVVVVV",
    ".++.+.+.+..WWWWWWW",
    ".Q+R+S+T+..T+uuuuu",
    ".++.+.+.+..++vvvvv",
    "U+hhhhhhh..wwwwwsz",
    "++hhhhhhh.Xwwwwwss",
];

fn item_for(c: char) -> Option<&'static str> {
    Some(match c {
        // Regenbogen-Blumen (diagonale Bänder)
        'a' => "rose",
        'b' => "tulip",
        'c' => "sunflower",
        'd' => "daisy",
        'e' => "iris",
        'f' => "lavender",
        'g' => "lily",
        // Obstgarten, Reihen je Baumart
        'o' => "cherry_2",
        'p' => "peach_2",
        'q' => "orange_2",
        'r' => "apple_2",
        // Tiere (2×2)
        'H' => "chicken_upgrade_2",
        'I' => "duck_upgrade_2",
        'J' => "goose_upgrade_2",
        'K' => "turkey_upgrade_2",
        'M' => "rabbit_upgrade_2",
        'N' => "sheep_upgrade_2",
        'O' => "goat_upgrade_2",
        'P' => "pig_upgrade_2",
        'Q' => "cow_upgrade_2",
        'R' => "horse_upgrade_2",
        'S' => "llama_upgrade_2",
        'T' => "donkey_upgrade_2",
        // Deko und Gebäude
        'G' => "gazebo",
        'U' => "windmill",
        'L' => "lantern",
        'n' => "bench",
        'x' => "fountain",
        'y' => "statue",
        'X' => "well",
        's' => "haybale",
        'z' => "scarecrow",
        // Gemüse und Felder
        'h' => "wheat",
        'u' => "pumpkin",
        'v' => "strawberry",
        'w' => "maize",
        _ => return None,
    })
}

/// Sortenbeete: Zeilen mit `V` und `W` tragen eigene, leuchtende Sorten.
fn varieties() -> Vec<Variety> {
    let g = |hue, hue2, pattern, size, glow, butterflies, gold| Genome { hue, hue2, pattern, size, scent: true, glow, butterflies, gold };
    let list: [(&str, &str, Genome, [u32; 3]); 8] = [
        ("rose", "Mitternachtsrose", g(4, 15, Pattern::TwoTone, Size::Large, true, true, false), [3, 2, 1]),
        ("sunflower", "Sonnenkönigin", g(12, 13, Pattern::Plain, Size::Giant, false, true, true), [4, 3, 5]),
        ("tulip", "Polarlicht", g(8, 5, Pattern::Striped, Size::Large, true, false, false), [2, 1, 0]),
        ("melon", "Goldmelone", g(11, 12, Pattern::Speckled, Size::Giant, false, false, true), [1, 2, 2]),
        ("lavender", "Sternenstaub", g(7, 15, Pattern::Speckled, Size::Normal, true, true, false), [2, 2, 1]),
        ("strawberry", "Rubinriese", g(0, 15, Pattern::Speckled, Size::Giant, true, false, false), [3, 1, 1]),
        ("lily", "Mondlilie", g(15, 7, Pattern::TwoTone, Size::Large, true, true, false), [1, 1, 0]),
        ("rose", "Omas Liebling", g(2, 3, Pattern::Striped, Size::Normal, false, true, false), [2, 0, 0]),
    ];
    list.into_iter()
        .enumerate()
        .map(|(i, (base, name, genome, medals))| Variety {
            id: i as u32 + 1,
            base: base.into(),
            name: Some(name.into()),
            genome,
            generation: 2 + (i % 3) as u8,
            parents: (Parent::Plant(base.into()), Parent::Plant("lavender".into())),
            bred_at: 0,
            harvested: 12 + i as u32 * 3,
            showpieces: 2,
            medals,
        })
        .collect()
}

/// Wie weit ein Objekt gewachsen ist (Anteil der Wachstumszeit): Blumen und Sorten reif (funkeln),
/// Gemüse und Bäume kurz davor, Tiere satt und mitten in der Arbeit (kein Abzeichen im Bild).
fn growth_share(item: &farm_core::Item, c: char, x: usize, y: usize) -> f64 {
    let jitter = ((x * 7 + y * 13) % 5) as f64 * 0.02;
    match c {
        'a'..='g' => 1.02 + jitter,
        'o'..='r' => 0.88 + jitter,
        'h' | 'u' | 'v' | 'w' => 0.86 + jitter,
        _ if item.needs_feed() => 0.45 + jitter,
        _ => 0.0,
    }
}

fn main() {
    let target = PathBuf::from(std::env::args().nth(1).expect("Aufruf: schaufarm <ziel.json>"));
    let _ = std::fs::remove_file(&target);
    let catalog = Arc::new(Catalog::load(None).catalog);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();

    let mut state = GameState::new(LAYOUT, 25_000_000_00);
    state.garden.zones = u8::MAX;
    // Level 100: höchste Stufe, Denkmal der Lieblingssorte am Bahnhof
    let mut xp = 1_000_00;
    while { let mut probe = state.clone(); probe.xp_centi = xp; probe.level(&catalog) < 100 } {
        xp *= 2;
    }
    state.xp_centi = xp;
    for item in catalog.items() {
        if item.needs_feed() {
            state.feed.insert(item.feed.clone(), 99);
        }
    }
    state.seedlab.varieties = varieties();
    state.seedlab.next_id = state.seedlab.varieties.len() as u32 + 1;
    state.seedlab.gift_used = true;
    state.seedlab.show.medals = [18, 12, 10];
    for (ware, n) in [("rose", 120), ("sunflower", 90), ("cherry", 60), ("milk", 40), ("egg", 75), ("wool", 30), ("wheat", 200)] {
        state.inventory.insert(ware.into(), n);
    }

    let mut backend = LocalBackend::open(catalog.clone(), &target, || state).expect("Spielstand anlegen");
    let mut failed = Vec::new();
    let variety_ids: Vec<u32> = backend.state().seedlab.varieties.iter().map(|v| v.id).collect();
    for (row, line) in PLAN.iter().enumerate() {
        for (col, c) in line.chars().enumerate() {
            let (x, y) = (ORIGIN + col as u8, ORIGIN + row as u8);
            if c == 'V' || c == 'W' {
                // Sorten in Farbreihen, versetzt, damit es wie ein Teppich wirkt
                let id = variety_ids[(col + if c == 'W' { 4 } else { 0 } + row / 2) % variety_ids.len()];
                let base = backend.state().seedlab.variety(id).map(|v| v.base.clone()).unwrap_or_default();
                let grow = catalog.item(&base).map_or(0.0, |i| i.growth_secs);
                if let Err(e) = backend.submit(now.saturating_sub((grow * 1.05) as u64), Command::PlantVariety { variety: id, x, y }) {
                    failed.push(format!("Sorte {id} bei {x},{y}: {e:?}"));
                }
                continue;
            }
            let Some(id) = item_for(c) else { continue };
            let Some(item) = catalog.item(id) else {
                failed.push(format!("{id}: nicht im Katalog"));
                continue;
            };
            let planted = now.saturating_sub((item.growth_secs * growth_share(item, c, col, row)) as u64);
            match backend.submit(planted, Command::Plant { item: id.into(), x, y }) {
                Ok(_) if item.needs_feed() => {
                    if let Err(e) = backend.submit(planted + 1, Command::Feed { x, y }) {
                        failed.push(format!("füttern {id} bei {x},{y}: {e:?}"));
                    }
                }
                Ok(_) => {}
                Err(e) => failed.push(format!("{id} bei {x},{y}: {e:?}")),
            }
        }
    }
    let s = backend.state();
    println!("Schaufarm: {} Objekte, Level {}, {} Sorten -> {}", s.garden.plots.len(), s.level(&catalog), s.seedlab.varieties.len(), target.display());
    for f in &failed {
        eprintln!("nicht gesetzt: {f}");
    }
}
