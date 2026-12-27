# Farmeramania

Eine kleine Farm auf der Eisenbahnplatte: pflanzen, ernten, Tiere versorgen, und ein Zug, der seine Runden dreht.
Geschrieben in Rust, läuft offline auf Windows und macOS.

*A small farming game on a model railway board, written in Rust. Runs offline on Windows and macOS. Code comments and docs are in German.*

![Die Farm im Abendlicht](docs/farm.webp)

**Fertige Programme:** [farmeramania.de](https://farmeramania.de/#download)

## Was drinsteckt

- **Keine Bilddateien:** Häuser, Tiere, Felder, Zug, Wetter und Licht zeichnet das Spiel selbst ([docs/GRAFIK.md](docs/GRAFIK.md)).
- **Eigene Spieldaten:** 49 Pflanzen, 12 Baumarten, 12 Tierarten, Mühle, Zucht und 100 Level kommen aus Formeln in `tools/make_starter_pack.py`.
- **Figuren mit Eigenleben:** Sie laufen herum, arbeiten und reden mit festen Sätzen. Auf Wunsch antwortet ein lokales Sprachmodell über [Ollama](https://ollama.com).
- **Jeuner sammelt Pfand:** Er dreht seine Runde, leert die Mülltonnen und freut sich über jede Flasche.
- **Updates nur mit Zustimmung:** standardmäßig aus, signiert mit Ed25519, Austausch mit Rückfall auf die alte Fassung.
- **Dorfplatz (Versuch, ausgeschaltet):** Gruppenchat mit Ende-zu-Ende-Verschlüsselung über MLS, hybrid mit X25519 und ML-KEM-768. Nicht unabhängig geprüft, also bitte nichts Vertrauliches darüber schicken.

## Bauen und starten

Voraussetzung ist [Rust](https://rustup.rs).

```
cargo run --release -p farm-client      # Spiel starten
cargo test --workspace                  # Tests
deploy/mac/bundle.sh                    # Mac: App, .dmg und .zip bauen
```

Unter Windows entsteht `target/release/farm-client.exe`. Linux ist ungetestet.

## Bedienung

| Eingabe | Wirkung |
|---|---|
| Klick aufs Feld | ernten, füttern oder die gewählte Saat pflanzen |
| `H` / `V` / `S` | alles ernten / alle Äcker besäen / Lager verkaufen |
| `M` `B` `O` `I` | Mühle, Zucht, Aufträge, Statistik |
| `K` | Saatstube: Sorten kreuzen (ab Level 50) |
| `J` | Helfer an oder aus |
| `G` `F` `C` `U` | gießen, düngen, ausmisten, ausbauen (Feld unter der Maus) |
| `X` oder Rechtsklick | entfernen |
| `Q` / `E`, Mausrad, WASD | drehen, zoomen, verschieben |
| `P` / `N` | Farmaradio an oder aus, nächster Titel (braucht Internet) |
| `Esc` | Menü |

## Aufbau

| Crate | Aufgabe |
|---|---|
| `farm-core` | Spielregeln und Daten, ohne Fenster und Netz |
| `farm-session` | Spielstände, Schnittstelle zu lokalem Spiel und Server |
| `farm-client` | Anzeige und Eingabe mit [macroquad](https://macroquad.rs) |
| `farm-folk` | Figuren: Wege, Tätigkeiten, Gespräche |
| `farm-update` | signierte Updates |
| `farm-server`, `farm-chat` | Mehrspieler-Versuch, standardmäßig aus (`FARM_ONLINE=1`). `farm-server/web/` ist die kleine Seite dieses Servers, nicht die Website farmeramania.de |

Die Update-Suche vertraut dem öffentlichen Schlüssel in `crates/farm-update/src/lib.rs`. Wer eine eigene Fassung verteilt,
setzt dort den eigenen Schlüssel und die eigene Adresse ein.

## Unterstützen

Farmeramania ist kostenlos und bleibt es. Wenn dir die kleine Farm Freude macht, kannst du mir über PayPal einen Kaffee ausgeben.
Das ist freiwillig, du bekommst dafür keine Extras: **[paypal.me/jeuner](https://paypal.me/jeuner)**

## Rechtliches

[MIT-Lizenz](LICENSE), © 2026 H.G.O. Dillenberg. Die Musik des Farmaradios gehört nicht dazu.

Farmeramania ist ein unabhängiges Projekt: kostenlos, ohne Werbung und ohne Käufe. Es ist nicht mit Bigpoint oder dem Spiel „Farmerama“ verbunden und
enthält keine Grafiken, Texte oder Daten daraus.
