#!/bin/zsh
# Beendet Knips höflich, tauscht /Applications/Knips.app gegen das frisch gebaute Paket und startet neu.
# Laufende Videokompressionen setzt Knips beim nächsten Start fort.
set -e
cd ${0:A:h}/..; N=target/Knips.app; Z=/Applications/Knips.app; P="^$Z/Contents/MacOS/knips"
codesign --verify --deep --strict $N
if pgrep -f $P >/dev/null; then osascript -e 'tell application id "com.cartaux.knips" to quit' >/dev/null || true; for i in {1..60}; do pgrep -f $P >/dev/null || break; sleep 0.5; done; fi
if pgrep -f $P >/dev/null; then echo "Knips läuft noch, vielleicht rechnet es gerade. Bitte selbst beenden und noch einmal versuchen."; exit 1; fi
rm -rf $Z; ditto $N $Z; codesign --verify --deep --strict $Z; open $Z; echo "Knips ist aktualisiert."
