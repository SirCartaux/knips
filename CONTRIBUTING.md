# Mitmachen

Fehlerberichte, Ideen und Pull Requests sind willkommen. Bei größeren Umbauten bitte vorher ein Issue öffnen.

## Bauen

Nötig sind ein aktuelles Rust, `cmake`, `ninja`, `nasm`, `meson` und `pkg-config`.

```sh
brew install rust cmake ninja nasm meson pkg-config
scripts/bundle.sh      # baut target/Knips.app; beim ersten Mal auch ffmpeg nach vendor/
scripts/install.sh     # beendet Knips, tauscht das Paket in „Programme“, startet neu
cargo test
```

## Aufbau

| Ordner | Inhalt |
|---|---|
| `src/gfx` | Zeichenliste, Textsatz, Bilder und GPU-Anbindung |
| `src/ui` | Bedienelemente, Federn, Farben im Stil von Material 3 Expressive |
| `src/views` | Hauptansicht, Auswahl, Aufnahmeleiste, Vorschaukarten, Editor, Einstellungen |
| `src/platform` | Fenster, Kürzel, Zwischenablage, Ziehen, Menüleiste |
| `src/capture.rs`, `src/record.rs` | Standbild und Aufnahme |
| `src/encode.rs`, `src/video.rs` | Foto- und Videokompression |

## Prüfstand

Mit `--features probe` lässt sich die App fernsteuern, ohne den echten Datenbestand zu berühren:

```sh
KNIPS_DATA_DIR=<testordner> KNIPS_DRY=1 KNIPS_BACK=1 \
  cargo run --release --features probe -- --script "main 0; warte 800; bild haupt /tmp/a.png; ende"
```

`KNIPS_DRY` lässt Zwischenablage, Klänge, Kürzel und Papierkorb in Ruhe, `KNIPS_BACK` hält die Fenster hinten. Die Schritte stehen in `src/script.rs`. Unter macOS nie zwei Instanzen gleichzeitig aufnehmen lassen: Das System beantwortet dann nur eine.

## Stil

Kommentare und Oberfläche sind deutsch. Neue Ansichten müssen flüssig bleiben: nichts, was den Hauptthread warten lässt.
