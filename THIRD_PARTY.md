# Fremde Bestandteile

| Bestandteil | Lizenz | Verwendung |
|---|---|---|
| [Google Sans](https://github.com/googlefonts/googlesans) | SIL OFL 1.1 (`assets/OFL.txt`) | Schrift der Oberfläche |
| [Material Symbols](https://github.com/google/material-design-icons) | Apache 2.0 | Symbole, auf die benutzten Zeichen gekürzt |
| [libjxl](https://github.com/libjxl/libjxl) | BSD 3-Clause | JPEG XL |
| [libwebp](https://chromium.googlesource.com/webm/libwebp) | BSD 3-Clause | WebP |
| [libxkbcommon](https://github.com/xkbcommon/libxkbcommon), [libxcb](https://xcb.freedesktop.org) | MIT | Tastatur, liegt AppImage und Archiv für Linux bei |
| [oxipng](https://github.com/oxipng/oxipng) | MIT | PNG |
| [winit](https://github.com/rust-windowing/winit), [wgpu](https://github.com/gfx-rs/wgpu), [swash](https://github.com/dfrg/swash) | Apache 2.0, teils auch MIT | Fenster, Grafik und Schrift unter Windows und Linux |
| weitere Rust-Pakete | `LIZENZEN.txt` in jedem Paket, erzeugt von `scripts/lizenzen.py` | |

## ffmpeg

Die fertigen Programme enthalten ein eigenes, kleines **ffmpeg** mit **x265**. Es steht als Ganzes unter der **GPL (Version 2 oder neuer)**, läuft als getrenntes Programm neben Knips und wird nicht hineingelinkt.

`scripts/build_ffmpeg.sh` nennt alle Versionen samt Prüfsummen und die genaue Konfiguration. Die vollständigen Quelltexte liegen jedem Release als `ffmpeg-quellen` bei.

| Teil | Lizenz |
|---|---|
| [FFmpeg](https://ffmpeg.org) | GPL 2+ in dieser Zusammenstellung |
| [x265](https://github.com/Multicorewareinc/x265) | GPL 2+ |
| [x264](https://www.videolan.org/developers/x264.html) (nur Linux und Windows) | GPL 2+ |
| [SVT-AV1](https://gitlab.com/AOMediaCodec/SVT-AV1) | BSD 3-Clause Clear, AOM-Patentlizenz 1.0 |
| [dav1d](https://code.videolan.org/videolan/dav1d) (nur Linux und Windows) | BSD 2-Clause |
