#!/usr/bin/env bash
# Packt target/release/knips samt vendor/ffmpeg als AppImage, .deb und .tar.gz nach target/pakete.
set -euo pipefail
cd "$(dirname "$0")/.."; V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1); O=$PWD/target/pakete; W=$(mktemp -d); trap 'rm -rf "$W"' EXIT; mkdir -p "$O"; I=com.cartaux.knips
strip -o "$W/knips" target/release/knips; cp vendor/ffmpeg "$W/ffmpeg"; chmod 755 "$W/knips" "$W/ffmpeg"
# Fehlt auf manchen Schreibtischen; Knips nimmt sie nur, wenn das System keine hat.
python3 scripts/lizenzen.py x86_64-unknown-linux-gnu "$W/LIZENZEN.txt"; mkdir "$W/lib"; for l in libxkbcommon.so.0 libxkbcommon-x11.so.0 libxcb-xkb.so.1; do cp -L "$(ldconfig -p | awk -v l=$l '$1==l && /x86-64/{print $NF; exit}')" "$W/lib/$l"; done
# Archiv: irgendwohin entpacken und starten
T=$W/knips-$V; mkdir "$T"; cp -r "$W/knips" "$W/ffmpeg" "$W/lib" LICENSE THIRD_PARTY.md "$W/LIZENZEN.txt" "$T/"; cp assets/OFL.txt "$T/OFL.txt"; cp assets/linux/$I.png "$T/knips.png"; tar -C "$W" --owner=0 --group=0 -czf "$O/Knips-$V-linux-x86_64.tar.gz" "knips-$V"
# Debian, Ubuntu, Mint
D=$W/deb; mkdir -p "$D"/{DEBIAN,usr/bin,usr/lib/knips,usr/share/{applications,doc/knips,icons/hicolor/256x256/apps}}; cp "$W/knips" "$W/ffmpeg" "$D/usr/lib/knips/"; ln -s ../lib/knips/knips "$D/usr/bin/knips"; cp assets/linux/$I.desktop "$D/usr/share/applications/"; cp assets/linux/$I.png "$D/usr/share/icons/hicolor/256x256/apps/"; cp LICENSE "$D/usr/share/doc/knips/copyright"; cp "$W/LIZENZEN.txt" "$D/usr/share/doc/knips/"; cp THIRD_PARTY.md assets/OFL.txt "$D/usr/share/doc/knips/"
cat > "$D/DEBIAN/control" <<C
Package: knips
Version: $V
Architecture: amd64
Maintainer: Henri <80580227+SirCartaux@users.noreply.github.com>
Section: graphics
Priority: optional
Homepage: https://github.com/SirCartaux/knips
Installed-Size: $(du -sk "$D/usr" | cut -f1)
Depends: libc6 (>= 2.35), libstdc++6, libgcc-s1, libx11-6, libx11-xcb1, libxcursor1, libxi6, libxkbcommon0, libxkbcommon-x11-0, libvulkan1 | libegl1
Recommends: mesa-vulkan-drivers | libegl1, libpulse0, libpipewire-0.3-0 | libpipewire-0.3-0t64, xdg-desktop-portal, xdg-utils
Description: Bildschirmfotos und Bildschirmaufnahmen
 Fotografiert und filmt Bereich, Fenster oder Bildschirm und rechnet die
 Dateien im Hintergrund klein.
C
dpkg-deb --root-owner-group -Zxz --build "$D" "$O/knips_${V}_amd64.deb"
# AppImage: eine Datei für alle Distributionen
hole() { curl -fsSL --retry 4 -o "$1" "$3"; echo "$2  $1" | sha256sum -c --quiet; }
hole "$W/tool" ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0 https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage
hole "$W/runtime" 2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64
A=$W/AppDir; mkdir -p "$A/usr/lib/knips"; cp -r "$W/knips" "$W/ffmpeg" "$W/lib" "$A/usr/lib/knips/"; cp LICENSE THIRD_PARTY.md "$W/LIZENZEN.txt" assets/OFL.txt "$A/usr/lib/knips/"; cp assets/linux/$I.desktop "$A/"; cp assets/linux/$I.png "$A/"; ln -s $I.png "$A/.DirIcon"; ln -s usr/lib/knips/knips "$A/AppRun"
chmod +x "$W/tool"; ARCH=x86_64 "$W/tool" --appimage-extract-and-run --no-appstream --runtime-file "$W/runtime" "$A" "$O/Knips-$V-x86_64.AppImage"; ls -la "$O"
