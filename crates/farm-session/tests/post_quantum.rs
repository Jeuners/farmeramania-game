//! Nachweis gegen das echte Netz (nur auf Wunsch): `cargo test -p farm-session --test post_quantum -- --ignored`.
//! Cloudflare meldet unter `/cdn-cgi/trace` den ausgehandelten Schlüsselaustausch (`kex=`).

fn kex(url: &str) -> String {
    let agent: ureq::Agent = ureq::Agent::config_builder().tls_config(farm_session::tls::ureq_tls()).build().into();
    let body = agent.get(url).call().expect("Verbindung").body_mut().read_to_string().expect("Antwort");
    body.lines().find_map(|l| l.strip_prefix("kex=")).unwrap_or("?").to_string()
}

#[test]
#[ignore = "braucht Netz"]
fn cloudflare_negotiates_the_post_quantum_hybrid() {
    assert_eq!(kex("https://www.cloudflare.com/cdn-cgi/trace"), "X25519MLKEM768");
}

#[test]
#[ignore = "braucht Netz und den Tunnel"]
fn the_game_server_is_reached_post_quantum() {
    assert_eq!(kex("https://play.farmeramania.de/cdn-cgi/trace"), "X25519MLKEM768");
}
