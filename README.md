<div align="center">

<img src="docs/icon.png" width="128" alt="Knips-Symbol">

# Knips

**Bildschirmfotos und Bildschirmaufnahmen, die butterweich laufen und winzig klein werden.**

[![Prüfung](https://github.com/SirCartaux/knips/actions/workflows/ci.yml/badge.svg)](https://github.com/SirCartaux/knips/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/SirCartaux/knips?label=Download&color=0b57d0)](https://github.com/SirCartaux/knips/releases/latest)
[![Lizenz](https://img.shields.io/badge/Lizenz-MIT-green)](LICENSE)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/dunkel.webp">
  <img src="docs/hell.webp" width="820" alt="Hauptansicht mit Aufnahmen, nach Tagen geordnet">
</picture>

</div>

> **In English:** Knips is a fast, open-source screenshot and screen recording app written in Rust with its own GPU renderer. Photos are compressed losslessly in the background, videos are re-encoded with x265 or SVT-AV1 and swapped in place. The interface is in German.

## Was Knips kann

- **Sofort loslegen:** Bereich, Fenster oder ganzer Bildschirm per Tastenkürzel, dazu eine Leiste mit allen Optionen
- **Pixelgenau:** eingefrorener Bildschirm, Lupe mit Farbwert, `C` kopiert die Farbe
- **Filmen** mit Systemton, Mikrofon, Mauszeiger, Klicks, Pause und Countdown
- **Klein rechnen:** Fotos bleiben bitgenau und schrumpfen trotzdem auf einen Bruchteil, Videos ersetzt Knips im Hintergrund durch eine kleine Fassung mit gleichem Namen
- **Vorschaukarte** nach jeder Aufnahme: direkt in andere Programme ziehen, wegwischen oder bearbeiten
- **Bearbeiten:** zuschneiden, Pfeile, Formen, Stift, Text, Nummern, Verpixeln, Videos kürzen
- **Ordnung:** nach Tagen sortiert, Auswahl wie im Finder, Leertaste für die Vorschau

<div align="center">
<img src="docs/leiste.webp" width="760" alt="Aufnahmeleiste">
<br><br>
<img src="docs/editor.webp" width="820" alt="Editor mit Pfeil und Rahmen">
</div>

## Installieren

Fertige Programme liegen unter [Releases](https://github.com/SirCartaux/knips/releases/latest). GitHub baut sie aus genau diesem Quelltext.

| System | Datei |
|---|---|
| macOS 15 oder neuer, Apple-Chip | `Knips-…-macos-arm64.zip` |
| Windows 10 (1903) oder 11, 64 Bit | `Knips-…-Setup.exe` zum Installieren, `Knips-…-windows-x64.zip` zum Mitnehmen |
| Debian 12, Ubuntu 22.04, Mint 21 oder neuer | `knips_…_amd64.deb` |
| andere Linux-Distributionen, 64 Bit | `Knips-…-x86_64.AppImage` oder `.tar.gz` |

**macOS:** ZIP entpacken und Knips in den Ordner „Programme“ ziehen. Knips ist nicht bei Apple beglaubigt. Beim ersten Öffnen blockiert macOS die App deshalb; unter *Systemeinstellungen → Datenschutz & Sicherheit* lässt sie sich mit *Dennoch öffnen* freigeben. Danach fragt macOS nach dem Recht zur Bildschirmaufnahme.

**Windows:** Das Programm ist nicht signiert, deshalb warnt SmartScreen beim ersten Start. *Weitere Informationen → Trotzdem ausführen* öffnet es. Beim Filmen zieht Windows 10 einen gelben Rahmen um den Bildschirm. Das lässt sich dort nicht abschalten, im Video ist er nicht zu sehen.

**Linux:** Das AppImage vor dem Start ausführbar machen (`chmod +x Knips-*.AppImage`). Knips läuft unter X11 und Wayland. Unter Wayland entscheidet der Desktop, was Programme dürfen:

- Bildschirmfotos und Aufnahmen gehen über `xdg-desktop-portal` und PipeWire. Beim ersten Mal fragt der Desktop nach, Fenster wählst du in seinem eigenen Dialog.
- Tastenkürzel meldet Knips an, wenn der Desktop das anbietet, etwa KDE Plasma oder GNOME ab 48. Sonst trägst du dort selbst Befehle ein: `knips --bereich`, `--leiste`, `--aufnehmen`, `--bildschirm`, `--fenster`.
- GNOME zeigt das Symbol im Infobereich nur mit der Erweiterung „AppIndicator“.

## Bedienen

Knips wartet in der Menüleiste oder im Infobereich. **Klick** auf das Symbol öffnet das Hauptfenster, **Rechtsklick** das Schnellmenü; während einer Aufnahme stoppt der Klick sie. Auf dem Mac erscheint Knips nur im Dock, solange ein Fenster offen ist.

## Kürzel ab Werk

| macOS | Windows und Linux | Wirkung |
|---|---|---|
| ⇧⌥3 | Umschalt+Alt+3 | ganzer Bildschirm |
| ⇧⌥4 | Umschalt+Alt+4 | sofort ein Bereich |
| ⇧⌥5 | Umschalt+Alt+5 | Leiste mit allen Optionen |
| ⇧⌥6 | Umschalt+Alt+6 | Bereich filmen, noch einmal: stoppen |
| zusätzlich ⌃ | zusätzlich Strg | nur in die Zwischenablage |

Alle Kürzel lassen sich in den Einstellungen ändern.

**In der Hauptansicht:** Leertaste öffnet und schließt die Vorschau, Videos laufen sofort los. ⌘-Klick nimmt einzelne dazu, ⇧-Klick einen Bereich, Ziehen auf freier Fläche einen Rahmen, ⌘A alles. ⌘C, ⌘⌫ und Herausziehen gelten für die ganze Auswahl. Unter Windows und Linux steht Strg für ⌘ und Entf für ⌘⌫.

## Wie klein wird es?

Fotos entstehen erst als schnelles PNG, danach rechnet Knips im Hintergrund. „Automatisch“ vergleicht WebP und JPEG XL und behält die kleinere Datei.

| Oberfläche, 4112 × 2658 | Größe |
|---|---|
| PNG von macOS | 1.668 KB |
| PNG, gründlich (oxipng) | 665 KB |
| WebP verlustfrei | **401 KB** |

„Schlau“ bleibt bitgenau, außer bei fotoähnlichen Bildern (über 2 Bit je Punkt): Dort nimmt es JPEG XL mit Distanz 0,5, wenn das mindestens 40 % spart.

<details><summary><b>Messwerte für Videos</b></summary>

40 Bilder in 60 Hz gegen die Hardware-Aufnahme (VMAF 4K überall 100, XPSNR Helligkeit in dB):

| Einstellung | Film 4112 × 2658 | Scrollende Oberfläche 2560 × 1600 |
|---|---|---|
| x265 slow CRF 17 | 384 KB, 53,3 | 189 KB, 49,5 |
| x265 slow CRF 20 | 298 KB, 51,9 | 151 KB, 49,0 |
| x265 slow CRF 23 | 236 KB, 50,5 | 134 KB, 48,8 |
| SVT-AV1 P4 CRF 28 | 271 KB, 52,2 | 141 KB, 49,0 |
| SVT-AV1 P4 CRF 36 | 187 KB, 50,7 | 110 KB, 48,9 |

Daraus: „Makellos“ = x265 18 / AV1 24, „Ausgewogen“ = 22 / 32, „Sparsam“ = 27 / 40. Beide Proben sind gutmütig; Filmkorn wurde nicht gemessen.

</details>

## Datenschutz

Knips hat keine Netzwerkfunktion: kein Konto, keine Statistik, keine Updateprüfung. Alles bleibt auf deinem Rechner.

## Selbst bauen

Wie es geht und wie der Code aufgebaut ist, steht in [CONTRIBUTING.md](CONTRIBUTING.md).

## Lizenz

Knips steht unter der [MIT-Lizenz](LICENSE). Mitgelieferte Schriften, Bibliotheken und das getrennt laufende ffmpeg haben eigene Lizenzen, siehe [THIRD_PARTY.md](THIRD_PARTY.md).
