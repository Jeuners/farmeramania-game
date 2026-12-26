# Grafik: Nachbearbeitung, Licht, Leben

Alles wird weiter prozedural gezeichnet (macroquad); darüber liegt eine Nachbearbeitung per Shader.

| Baustein | Datei | Inhalt |
|---|---|---|
| Nachbearbeitung | `fx.rs` | Garten → Render-Ziel → Shader: Bloom, Sättigung/Kontrast, Vignette, Filmkorn. Keine Unschärfe (Tilt-Shift wurde auf Wunsch entfernt). HUD und Leisten kommen danach unbearbeitet darüber. |
| Tageslicht | `scene/light.rs` | Spieltag (12 min), Stimmung/Belichtung/Nachtstärke aus Stützpunkten, Schattenrichtung und -länge, Uhrzeit-Chip im HUD |
| Schatten | `scene/draw_elements.rs` (`shadow`) | gerichtet, weich in zwei Lagen, länger bei tiefer Sonne, schwach bei Nacht |
| Nacht | `draw_elements.rs`, `fx.rs` | Laternen mit Lichtkegel, Fenster leuchten, stärkerer Bloom |
| Leben | `scene/ambient.rs` | Schmetterlinge (Tag), Glühwürmchen (Nacht), Wolkenschatten |
| Staub im Licht | `scene/ambient.rs` (`mote_pos`, `draw_motes`) | feine, helle Punkte, die tagsüber langsam tief über der Platte treiben (nachts aus) |
| Sonnenstrahlen | `scene/rays.rs` | weiche Lichtbänder in Schattenrichtung quer über den Garten: morgens und abends am stärksten, mittags fast unsichtbar, nachts aus. In Gartenkoordinaten gezeichnet, also mit der Plattenperspektive; sie „atmen“ langsam. |
| Wind/Wasser/Rauch | `draw_elements.rs`, `models.rs` | schwankende Kronen und Tannen, Wellenringe und Glitzern im Teich, Schornsteinrauch |
| Kantenlicht | `yaw_box` | helle Linie auf Oberkanten gibt Körpern Plastizität |
| Partikel | `particles.rs` | Glitzern (Ernte), Erdstaub (Pflanzen, Ausmisten), Tropfen (Gießen), Körnchen (Düngen) |
| Wiese & Deko | `scene/draw.rs` (`draw_lawn_detail`), `scene/draw_elements.rs`, `scene/theme.rs` | Grasbüschel und ein paar Blümchen auf der Wiese (fest aus dem Ort abgeleitet, wehen im Wind), gestampfte Erde (Hof) unter Häusern und Ställen, dazu neue Bauteile: **Brunnen** (Steinkranz, Wasser, Dach, Eimer), **Vogelscheuche** (Pfahl, Stroh, Hut, Gesicht) und **Blumenbeet** (Erde mit Blüten in den Farben der Gartenart). Jede Gartenart hat ihre eigenen Mengen im Rezept. |

Bedienung und Entwickler-Schalter: `F2` schaltet die Nachbearbeitung um, `FARM_FX=off` startet ohne,
`FARM_HOUR=21.5` friert die Uhrzeit ein (Screenshots), `FARM_AUTOSHOT_FRAMES` verzögert den Screenshot,
`FARM_REDUCED_MOTION=1` schaltet Kameraflüge, Zoom-Easing und Rütteln ab.
| Statusmarken | `plot_marks.rs` | reif: goldener Hof am Boden + Funkeln (bei großen Objekten schwebendes Häkchen); hungrig: rote Blase mit „!“; Symbole für Mist, Dünger, Wasser |
| Gesprächskarte | `talk_ui.rs`, `chat_style.rs` | Porträt der Figur (Haare, Hut, blinzelt, Mund bewegt sich beim Sprechen), Sprechblasen (Figur links, Spieler rechts, Modell-Antworten mit Akzentrand), Antworten erscheinen Zeichen für Zeichen, hüpfende Tipp-Punkte, Karte gleitet herein |
| Denken | `people_ui.rs` | Gedankenwolke mit hüpfenden Punkten über der Figur und pulsierender Ring unter ihr, solange sie überlegt oder spricht |
| Welt drumherum | `scene/sky.rs` | Himmel nach Uhrzeit (Verlauf, Sonne mit Lichtkegel und Hof, Mond, Sterne, Wolken), ferne Hügelzüge mit Dunstband und Boden. Entsteht in Bildschirmkoordinaten **vor** der Nachbearbeitung, damit Bloom und Farbstimmung greifen. |
| Platte als Diorama | `scene/draw.rs` | Plattenkante mit Grasnarbe und drei Erdschichten (linke Seite abgedunkelt, Kantenlicht) und ein Wurfschatten, der mit der Sonne wandert und nachts schwächer wird. |
| Kamera-Gefühl | `camera.rs`, `iso.rs` | Die Kamera zieht ihrem Ziel weich nach: Mausrad zoomt auf den Mauszeiger zu (der Punkt unter dem Zeiger bleibt stehen), Tasten verschieben weich, ein Gartenwechsel und `R` fliegen herein (die allererste Ansicht steht sofort). Ziehen mit der rechten Maustaste klebt am Zeiger. Bei Level-Up, neuer Rasse und Lieferung rüttelt die Platte kurz. `FARM_REDUCED_MOTION=1` schaltet alles Weiche und das Rütteln ab. |
| Oberfläche & HUD | `ui.rs`, `hud.rs`, `shop_draw.rs`, `garden_bar.rs` | Statt Volltonflächen Verläufe (`vgradient`): Kopfzeile dunkel mit heller Oberkante, Level-Plakette auf gemaltem Hof, Münze mit Schatten und Glanzpunkt, Erfahrungsbalken zweilagig mit wanderndem Glanzlicht (`shine`) und glühender Spitze, Fußzeile mit Verlauf. Das Shop-Panel bekommt Verlauf, Lichtkante und Karten mit weichem Schatten (`soft_shadow`) plus heller Randlage; Reiter- und Fußleisten decken die durchlaufende Liste mit demselben Verlauf lückenlos ab (`vgradient_span`). |

