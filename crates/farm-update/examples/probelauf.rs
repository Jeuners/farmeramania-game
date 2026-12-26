//! Spielt ein Update ohne Oberfläche durch (Test): probelauf <programm> <ordner für die alte Fassung>. Quelle: `FARM_UPDATE_URL`.
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let current = farm_update::Version::parse(env!("CARGO_PKG_VERSION")).expect("Version");
    let done = farm_update::check(&farm_update::base_url(), current, std::env::consts::OS).and_then(|found| match found {
        None => Ok("aktuell".to_string()),
        Some(update) => farm_update::install(&update, Path::new(&args[1]), Path::new(&args[2])).map(|p| format!("installiert: {}", p.display())),
    });
    match done {
        Ok(text) => println!("{text}"),
        Err(e) => {
            println!("abgelehnt: {e}");
            std::process::exit(1);
        }
    }
}
