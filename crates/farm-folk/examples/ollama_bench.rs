//! Misst Ollama-Modelle für die Figuren: Antwortzeit (kalt/warm), Anteil gültiger Antworten, Beispielsätze.
//! Aufruf: cargo run --release -p farm-folk --example ollama_bench -- http://127.0.0.1:11434 qwen3:8b gemma3:4b …

use std::time::Instant;

use farm_folk::agent::{Activity, Role};
use farm_folk::brain::{Choice, Intent, Observation, Tag, TrainInfo};
use farm_folk::llm::{ask_once, build_prompt, parse_reply};
use farm_folk::train::TrainState;

const WARM_RUNS: usize = 5;

fn observation(variant: usize) -> Observation {
    let choice = |id: &str, text: &str, tag| Choice { id: id.into(), intent: Intent::Wander, text: text.into(), tag };
    let train = [TrainState::Running, TrainState::Stopped { left: 6.0 }, TrainState::Arriving { eta: 8.0 }][variant % 3];
    Observation {
        time: 0.0,
        name: "Jonas".into(),
        role: Role::Farmer,
        persona: "Bauer Jonas, 34 Jahre, praktisch veranlagt und füttert heimlich die Spatzen.".into(),
        activity: Activity::Idle,
        pos: (5.0, 5.0),
        places: vec![],
        train: TrainInfo { state: train },
        nearby: vec![(2, "Mara".into(), 1.8)],
        recent: vec!["Weizenfeld geerntet".into()],
        choices: vec![
            choice("harvest@field_1", "Das reife Weizenfeld ernten", Tag::Harvest),
            choice("rest@bench_1", "Auf der Bank ausruhen", Tag::Rest),
            choice("meet@platform", "Zum Bahnsteig gehen und den Zug begrüßen", Tag::Meet),
            choice("chat@2", "Mit Mara plaudern", Tag::Socialize),
            choice("wander", "Eine Runde spazieren gehen", Tag::Explore),
        ],
    }
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return f64::NAN;
    }
    sorted[(((sorted.len() - 1) as f64) * p).round() as usize]
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((url, models)) = args.split_first() else {
        eprintln!("Aufruf: ollama_bench <url> <modell>…");
        std::process::exit(2);
    };
    let endpoint = format!("{}/api/chat", url.trim_end_matches('/'));
    println!("{:<22} {:>7} {:>7} {:>7} {:>7}  Beispiel", "Modell", "kalt s", "warm Ø", "warm p95", "gültig");
    for model in models {
        let mut times = Vec::new();
        let (mut valid, mut errors) = (0, 0);
        let mut sample = String::new();
        let mut cold = f64::NAN;
        for run in 0..=WARM_RUNS {
            let obs = observation(run);
            let started = Instant::now();
            let reply = ask_once(&endpoint, model, &build_prompt(&obs));
            let secs = started.elapsed().as_secs_f64();
            match reply {
                Ok(text) => {
                    let decision = parse_reply(&text, &obs);
                    if !decision.choice.is_empty() {
                        valid += 1;
                    }
                    if sample.is_empty() {
                        sample = format!("{} → {}", decision.choice, decision.say.unwrap_or_default());
                    }
                }
                Err(e) => {
                    errors += 1;
                    if sample.is_empty() {
                        sample = format!("FEHLER: {e}");
                    }
                }
            }
            if run == 0 { cold = secs } else { times.push(secs) }
        }
        times.sort_by(|a, b| a.total_cmp(b));
        let mean = times.iter().sum::<f64>() / times.len().max(1) as f64;
        println!("{:<22} {:>7.1} {:>7.1} {:>7.1} {:>4}/{:<2} {}{}", model, cold, mean, percentile(&times, 0.95), valid, WARM_RUNS + 1, sample.chars().take(80).collect::<String>(), if errors > 0 { format!("  [{errors} Fehler]") } else { String::new() });
    }
}
