"""Sammelt die Lizenztexte aller Rust-Pakete, die in Knips stecken.

    python3 scripts/lizenzen.py <Ziel, etwa x86_64-pc-windows-msvc> <Ausgabedatei>
"""
import json, re, subprocess, sys
from pathlib import Path

ziel, aus = sys.argv[1:3]
m = json.loads(subprocess.run(["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", ziel], check=True, capture_output=True).stdout)
netz = {n["id"]: n for n in m["resolve"]["nodes"]}; pakete = {p["id"]: p for p in m["packages"]}
# Nur was im fertigen Programm landet; `jpegxl-src` bringt beim Bauen den Quelltext von libjxl mit.
offen, drin = [m["resolve"]["root"]], set()
while offen:
    i = offen.pop()
    if i in drin: continue
    drin.add(i); offen += [d["pkg"] for d in netz[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"]) or pakete[d["pkg"]]["name"] == "jpegxl-src"]
drin.discard(m["resolve"]["root"]); name = re.compile(r"(?i)^(licen[sc]e|copying|copyright|notice|patents|unlicense)([-._].*)?$"); liste, wer, ohne = [], {}, []
for p in sorted((pakete[i] for i in drin), key=lambda p: (p["name"], p["version"])):
    ort = Path(p["manifest_path"]).parent; texte = {f.read_text("utf-8", "replace").strip() for f in sorted(ort.rglob("*")) if f.is_file() and name.match(f.name) and "test" not in f.relative_to(ort).as_posix()}
    if not texte: ohne.append(f'{p["name"]} {p["version"]}: {p["license"]}')
    liste.append(f'{p["name"]} {p["version"]} – {p["license"] or "siehe unten"} – {p["repository"] or ""}')
    for t in texte: wer.setdefault(re.sub(r"\s+", " ", t), (t, []))[1].append(f'{p["name"]} {p["version"]}')
Path(aus).write_text("Rust-Pakete und Bibliotheken in Knips\n\n" + "\n".join(liste) + "\n" + "".join("\n" + "=" * 80 + "\n" + ", ".join(n) + "\n\n" + t + "\n" for t, n in wer.values()), "utf-8"); print(f"{len(drin)} Pakete, {len(ohne)} ohne eigenen Lizenztext: {ohne}")
print("Lizenzen:", sorted({pakete[i]["license"] or "?" for i in drin}))
