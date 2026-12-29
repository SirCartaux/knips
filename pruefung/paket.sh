#!/usr/bin/env bash
# Prüft auf einem frischen System, ob ein fertiges Paket startet, sein Fenster zeigt und einen zweiten Start annimmt.
#   pruefung/paket.sh <Paketordner> <Ordner für Bilder>      (als Verwalter, etwa in einem Container)
set -euo pipefail
P=$(realpath "$1"); mkdir -p "$2"; B=$(realpath "$2"); . /etc/os-release; HOME=$(mktemp -d); export HOME
if command -v apt-get >/dev/null; then export DEBIAN_FRONTEND=noninteractive; apt-get update -qq; apt-get install -qqy xvfb xdotool imagemagick dbus file "$P"/knips_*.deb >/dev/null; S=(/usr/bin/knips)
else dnf install -qy xorg-x11-server-Xvfb xdotool libxkbcommon-x11 ImageMagick dbus-daemon procps-ng file libX11-xcb libXcursor libXi libxkbcommon mesa-dri-drivers mesa-vulkan-drivers libglvnd-egl >/dev/null; S=(); fi
Xvfb :7 -screen 0 1600x1000x24 >/dev/null 2>&1 & export DISPLAY=:7; sleep 1
W=$(mktemp -d); mkdir "$W/appimage" "$W/archiv"; cp "$P"/Knips-*-x86_64.AppImage "$W/Knips.AppImage"; chmod +x "$W/Knips.AppImage"; (cd "$W/appimage" && ../Knips.AppImage --appimage-extract >/dev/null); tar -C "$W/archiv" -xzf "$P"/Knips-*-linux-x86_64.tar.gz
S+=("$W/appimage/squashfs-root/AppRun" "$(echo "$W"/archiv/knips-*/knips)"); I=0
for K in "${S[@]}"; do
  [ $I = 1 ] && [ "$ID" = fedora ] && { rpm -e --nodeps libxkbcommon-x11 && echo "ohne libxkbcommon-x11 im System"; }
  echo "== $PRETTY_NAME: $K"; F=$(dirname "$(readlink -f "$K")")/ffmpeg; "$F" -hide_banner -version | head -1; if ldd "$(readlink -f "$K")" | grep "not found"; then exit 1; fi
  I=$((I + 1)); N=$B/$ID-$VERSION_ID-$I; XDG_RUNTIME_DIR=$(mktemp -d); export XDG_RUNTIME_DIR; KNIPS_STATS=1 RUST_BACKTRACE=1 dbus-run-session -- "$K" >"$N.log" 2>&1 & L=$!
  D=; for _ in $(seq 60); do D=$(xdotool search --onlyvisible --name '^Knips$' 2>/dev/null | head -1 || true); [ -n "$D" ] && break; kill -0 $L 2>/dev/null || break; sleep 0.25; done; sleep 2
  import -window root "$N.png"; cat "$N.log"; [ -n "$D" ] || { echo "kein Fenster"; ps -ef | tail -15; for q in $(pgrep -x 'knips|AppRun' || true); do for t in /proc/$q/task/*; do echo "$(cat $t/comm) $(cat $t/wchan) $(cat $t/syscall)"; done; done; exit 1; }
  timeout 10 "$K" --bereich; sleep 2; import -window root "$N-bereich.png"; pkill -x 'knips|AppRun'; wait $L || true; echo "   in Ordnung"
done
