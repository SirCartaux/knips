# Knips

Bildschirmfotos und Bildschirmaufnahmen für macOS, geschrieben in Rust. Oberfläche, Text und Animationen zeichnet derselbe eigene Metal-Renderer wie in CPM (`src/gfx`, `src/ui`). ScreenCaptureKit liefert Bild und Ton.

- Bauen: `scripts/bundle.sh` → `target/Knips.app` (braucht `cmake` und `ninja` im Pfad, dazu `CMAKE_GENERATOR=Ninja`; beim ersten Mal baut `scripts/build_ffmpeg.sh` den Videokompressor)
- Installieren: `scripts/install.sh` (beendet Knips, tauscht das Paket, startet neu)
- Tests: `cargo test`
- Prüfstand: `KNIPS_DATA_DIR=<testordner> KNIPS_DRY=1 KNIPS_BACK=1 cargo run --release --features probe -- --script "main 0; warte 800; bild haupt /tmp/a.png; ende"`. `KNIPS_DRY` lässt Zwischenablage, Klänge und Kürzel in Ruhe, `KNIPS_BACK` hält die Fenster hinten. Schritte stehen in `src/script.rs`. Nie zwei Instanzen gleichzeitig: macOS beantwortet dann nur eine.
- Daten: `~/Library/Application Support/Knips/`, Zwischenstufen in `~/Library/Caches/com.cartaux.knips/`

## Kürzel ab Werk

⇧⌥3 ganzer Bildschirm · ⇧⌥4 sofort ein Bereich · ⇧⌥5 Leiste mit allem · ⇧⌥6 Bereich filmen/stoppen · mit ⌃ zusätzlich nur in die Zwischenablage

## Hauptansicht

Leertaste öffnet und schließt die Vorschau, Videos laufen sofort los. ⌘-Klick nimmt einzelne dazu, ⇧-Klick einen Bereich, Ziehen auf freier Fläche einen Rahmen, ⌘A alles. Pfeiltasten wandern, mit ⇧ erweitern sie. ⌘C, ⌘⌫ und Herausziehen gelten für die ganze Auswahl. Aus der Vorschaukarte geöffnet, schließt die Leertaste nicht.

## Fotos

Erst entsteht ein schnelles PNG, danach rechnet Knips im Hintergrund. „Automatisch“ vergleicht WebP und JPEG XL und behält die kleinere Datei.

| Oberfläche, 4112 × 2658 | Größe |
|---|---|
| PNG von macOS | 1.668 KB |
| PNG, gründlich (oxipng) | 665 KB |
| WebP verlustfrei | 401 KB |

„Schlau“ bleibt bitgenau, außer bei fotoähnlichen Bildern (über 2 Bit je Punkt): Dort nimmt es JPEG XL mit Distanz 0,5, wenn das mindestens 40 % spart.

## Videos

Aufgenommen wird mit dem Hardware-Kodierer (HEVC, 10 Bit, feste Bildrate). Danach kodiert x265 oder SVT-AV1 gründlich nach und ersetzt die Datei in einem Schritt: gleicher Name, gleiche Bilder, gleiches Datum, gleiche Finder-Tags. Wurde die große Fassung vorher schon irgendwo abgelegt, bleibt sie stehen (umstellbar).

Gemessen an 40 Bildern in 60 Hz gegen die Hardware-Aufnahme (VMAF 4K überall 100, XPSNR Helligkeit in dB):

| Einstellung | Film 4112 × 2658 | Scrollende Oberfläche 2560 × 1600 |
|---|---|---|
| x265 slow CRF 17 | 384 KB, 53,3 | 189 KB, 49,5 |
| x265 slow CRF 20 | 298 KB, 51,9 | 151 KB, 49,0 |
| x265 slow CRF 23 | 236 KB, 50,5 | 134 KB, 48,8 |
| SVT-AV1 P4 CRF 28 | 271 KB, 52,2 | 141 KB, 49,0 |
| SVT-AV1 P4 CRF 36 | 187 KB, 50,7 | 110 KB, 48,9 |

Daraus: „Makellos“ = x265 18 / AV1 24, „Ausgewogen“ = 22 / 32, „Sparsam“ = 27 / 40. Beide Proben sind gutmütig; Filmkorn wurde nicht gemessen.

Schriften: Google Sans (SIL OFL 1.1), Material Symbols (Apache 2.0). ffmpeg mit x265 (GPL) läuft als eigenes Programm neben Knips.
