#!/usr/bin/env bash
# Startet einen X11-Schreibtisch ohne Bildschirm (Xvfb, openbox, picom, PulseAudio) und lässt darin pruefe.py laufen.
#   pruefung/x11.sh <python> <Ergebnisordner>
set -euo pipefail
export DISPLAY=:77 XDG_RUNTIME_DIR; XDG_RUNTIME_DIR=$(mktemp -d); chmod 700 "$XDG_RUNTIME_DIR"; unset WAYLAND_DISPLAY; mkdir -p "$2"
Xvfb $DISPLAY -screen 0 1600x1000x24 +extension Composite +extension RANDR >"$2/xvfb.log" 2>&1 & XV=$!; trap 'kill $XV 2>/dev/null || true' EXIT
for _ in $(seq 50); do xdpyinfo >/dev/null 2>&1 && break; sleep 0.1; done
export KNIPS_TON=1 PY=$1 OUT=$2
exec dbus-run-session -- bash -c '
  openbox & [[ ${KNIPS_COMPOSITOR:-picom} == ohne ]] || picom --backend xrender --no-vsync >"$OUT/picom.log" 2>&1 &
  pulseaudio --start --exit-idle-time=-1 >/dev/null 2>&1; pactl load-module module-null-sink sink_name=probe >/dev/null; pactl set-default-sink probe; xsetroot -solid "#506070" || true
  sleep 1; $PY pruefung/pruefe.py target/release/knips "$OUT"; c=$?; pulseaudio --kill || true; pkill openbox || true; pkill picom || true; exit $c'
