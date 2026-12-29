#!/usr/bin/env bash
# Läuft innerhalb von sway; siehe wayland.sh.
echo 1 >"$OUT/ende"; {
  dbus-update-activation-environment WAYLAND_DISPLAY DISPLAY XDG_CURRENT_DESKTOP XDG_CONFIG_HOME XDG_RUNTIME_DIR; P=(); start() { "$@" >"$OUT/$(basename "$1").log" 2>&1 & P+=($!); sleep "${W:-0.6}"; }
  start pipewire; start wireplumber; start pipewire-pulse; pactl load-module module-null-sink sink_name=probe; pactl set-default-sink probe
  start /usr/libexec/xdg-desktop-portal-wlr -l DEBUG; W=2 start /usr/libexec/xdg-desktop-portal -v
  echo "Wayland: $WAYLAND_DISPLAY, X: $DISPLAY"; "$PY" pruefung/pruefe.py target/release/knips "$OUT"; echo $? >"$OUT/ende"; kill "${P[@]}"; } >"$OUT/lauf.log" 2>&1
swaymsg exit
