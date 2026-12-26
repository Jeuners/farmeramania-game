//! Erzeugt `update.json`. Der private Schlüssel (64 Hex-Zeichen) kommt über die Standardeingabe, nie als Argument.
//!   … | signieren schluessel                                              zeigt den öffentlichen Schlüssel
//!   … | signieren <version> <hinweis> windows=<datei> macos=<datei>       schreibt update.json auf die Ausgabe

use std::collections::BTreeMap;
use std::io::Read;

use farm_update::manifest::{public_key_of, unhex, Program};
use farm_update::{Manifest, Version, PUBLIC_KEY};

fn main() {
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text).expect("Schlüssel lesen");
    let seed: [u8; 32] = unhex(text.trim()).and_then(|s| s.try_into().ok()).expect("Schlüssel: 64 Hex-Zeichen erwartet");
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "schluessel") {
        println!("{}", public_key_of(&seed));
        return;
    }
    assert_eq!(public_key_of(&seed), PUBLIC_KEY, "Der Schlüssel passt nicht zu dem im Programm");
    let version = Version::parse(&args[0]).expect("Version wie 0.5.0");
    let programs: BTreeMap<String, Program> = args[2..]
        .iter()
        .map(|arg| {
            let (system, path) = arg.split_once('=').expect("system=datei");
            let name = std::path::Path::new(path).file_name().and_then(|n| n.to_str()).expect("Dateiname");
            (system.to_string(), Program::describe(name, &std::fs::read(path).expect("Programm lesen")))
        })
        .collect();
    let signed = Manifest { version, notes: args[1].clone(), programs }.sign(&seed);
    Manifest::verify(signed.as_bytes(), PUBLIC_KEY).expect("Gegenprobe");
    println!("{signed}");
}
