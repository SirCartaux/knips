#!/usr/bin/env bash
# Startet einen Wayland-Schreibtisch ohne Bildschirm (sway, XWayland, PipeWire, Portal für wlroots) und lässt darin pruefe.py laufen.
#   pruefung/wayland.sh <python> <Ergebnisordner>
set -euo pipefail
mkdir -p "$2"; export PY=$1 OUT=$2 XDG_RUNTIME_DIR XDG_CONFIG_HOME XDG_CURRENT_DESKTOP=sway XDG_SESSION_TYPE=wayland WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman KNIPS_TON=1; XDG_RUNTIME_DIR=$(mktemp -d); XDG_CONFIG_HOME=$(mktemp -d); chmod 700 "$XDG_RUNTIME_DIR"; unset DISPLAY WAYLAND_DISPLAY
mkdir -p "$XDG_CONFIG_HOME"/{xdg-desktop-portal-wlr,xdg-desktop-portal,sway}
printf '[screencast]\noutput_name=HEADLESS-1\nchooser_type=none\nmax_fps=30\n' >"$XDG_CONFIG_HOME/xdg-desktop-portal-wlr/config"; printf '[preferred]\ndefault=wlr;gtk\n' >"$XDG_CONFIG_HOME/xdg-desktop-portal/sway-portals.conf"
cat >"$XDG_CONFIG_HOME/sway/config" <<C
output HEADLESS-1 resolution 1600x1000 position 0 0 bg #506070 solid_color
for_window [title="Prüffenster"] floating enable, move absolute position 80 90
default_border none
default_floating_border none
exec bash $PWD/pruefung/wayland-innen.sh
C
dbus-run-session -- sway -c "$XDG_CONFIG_HOME/sway/config" >"$OUT/sway.log" 2>&1 || true
cat "$OUT/lauf.log"; exit "$(cat "$OUT/ende")"
