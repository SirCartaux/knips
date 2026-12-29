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

Unter Windows (Visual Studio Build Tools mit CMake) und Linux (`libpipewire-0.3-dev`) genügt `cargo build --release`. Das beiliegende ffmpeg baut `scripts/build_ffmpeg.sh`, unter Windows in einer MSYS2-Umgebung (UCRT64). Pakete packen `scripts/pack_windows.ps1` und `scripts/pack_linux.sh`.

## Aufbau

| Ordner | Inhalt |
|---|---|
| `src/gfx` | Zeichenliste, Textsatz, Bilder und GPU-Anbindung |
| `src/ui` | Bedienelemente, Federn, Farben im Stil von Material 3 Expressive |
| `src/views` | Hauptansicht, Auswahl, Aufnahmeleiste, Vorschaukarten, Editor, Einstellungen |
| `src/mac` | Fundament für macOS: AppKit, Metal, ScreenCaptureKit |
| `src/port` | Fundament für Windows und Linux: winit, wgpu, ffmpeg |
| `src/port/windows`, `src/port/linux` | Aufnahme, Ton, Kürzel, Infobereich und Ziehen je System |
| `src/encode.rs`, `src/video.rs` | Foto- und Videokompression |

## Prüfstand

Mit `--features probe` lässt sich die App fernsteuern, ohne den echten Datenbestand zu berühren:

```sh
KNIPS_DATA_DIR=<testordner> KNIPS_DRY=1 KNIPS_BACK=1 \
  cargo run --release --features probe -- --script "main 0; warte 800; bild haupt /tmp/a.png; ende"
```

`KNIPS_DRY` lässt Zwischenablage, Klänge, Kürzel und Papierkorb in Ruhe, `KNIPS_BACK` hält die Fenster hinten. Die Schritte stehen in `src/script.rs`. Unter macOS nie zwei Instanzen gleichzeitig aufnehmen lassen: Das System beantwortet dann nur eine.

Mit `--features port` läuft auch auf dem Mac das Fundament von Windows und Linux, mit Testbildern statt echter Aufnahmen.

## Prüfung am echten Bildschirm

`pruefung/pruefe.py` bedient das fertige Programm mit echter Maus und Tastatur und vergleicht, was dabei herauskommt. GitHub lässt es bei jedem Pull Request unter Windows, X11 und Wayland laufen und hebt die Bilder auf. Unter Linux geht das auch am eigenen Rechner, ohne den Bildschirm zu stören: `pruefung/x11.sh python3 ergebnis`.

## Stil

Kommentare und Oberfläche sind deutsch. Neue Ansichten müssen flüssig bleiben: nichts, was den Hauptthread warten lässt.
