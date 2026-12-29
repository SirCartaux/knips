"""Prüft Knips am echten System: echte Tasten, echte Maus, echte Dateien.

    python pruefung/pruefe.py <knips (gebaut mit --features probe)> <Ordner für Bilder und Bericht>

Gedacht für die Prüfung auf GitHub. Bewegt Maus und Tastatur, also nicht am eigenen Rechner starten.
"""
import io, json, math, os, queue, shutil, struct, subprocess, sys, tempfile, threading, time, traceback, wave
from pathlib import Path
import tkinter as tk
from PIL import Image, ImageGrab
from tkinterdnd2 import DND_FILES, TkinterDnD

WIN = sys.platform == "win32"
WAY = bool(os.environ.get("WAYLAND_DISPLAY"))  # unter Wayland gibt es keine künstliche Maus, dort nur die Prüfungen ohne
KNIPS, OUT = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve()
FFMPEG = Path("vendor/ffmpeg.exe" if WIN else "vendor/ffmpeg").resolve()
OUT.mkdir(parents=True, exist_ok=True)
DATA = Path(tempfile.mkdtemp(prefix="knips-pruefung-"))
FARBEN = ["#e02020", "#20c040", "#2040e0", "#f0c020"]  # vier Felder des Prüffensters

if WIN:
    import ctypes
    from ctypes import wintypes
    U = ctypes.windll.user32
    ctypes.windll.shcore.SetProcessDpiAwareness(2)

    class KI(ctypes.Structure): _fields_ = [("vk", wintypes.WORD), ("scan", wintypes.WORD), ("flags", wintypes.DWORD), ("time", wintypes.DWORD), ("extra", ctypes.c_size_t)]
    class MI(ctypes.Structure): _fields_ = [("dx", wintypes.LONG), ("dy", wintypes.LONG), ("data", wintypes.DWORD), ("flags", wintypes.DWORD), ("time", wintypes.DWORD), ("extra", ctypes.c_size_t)]
    class IU(ctypes.Union): _fields_ = [("ki", KI), ("mi", MI)]
    class IN(ctypes.Structure): _fields_ = [("type", wintypes.DWORD), ("u", IU)]
    VK = {"alt": 0x12, "shift": 0x10, "ctrl": 0x11, "esc": 0x1B, "space": 0x20, "delete": 0x2E, "return": 0x0D}

    def send(i): U.SendInput(1, ctypes.byref(i), ctypes.sizeof(IN))
    def key(n, down):
        v = VK.get(n) or ord(n.upper()); send(IN(1, IU(ki=KI(v, U.MapVirtualKeyW(v, 0), 0 if down else 2, 0, 0))))
    def move(x, y):
        w, h = U.GetSystemMetrics(0), U.GetSystemMetrics(1); send(IN(0, IU(mi=MI(math.ceil(x * 65536 / w), math.ceil(y * 65536 / h), 0, 0x8001, 0, 0))))
    def button(down): send(IN(0, IU(mi=MI(0, 0, 0, 2 if down else 4, 0, 0))))
    def clipboard():
        time.sleep(0.3); i = ImageGrab.grabclipboard(); return i if isinstance(i, Image.Image) else None
else:
    NAMES = {"alt": "alt", "shift": "shift", "ctrl": "ctrl", "esc": "Escape", "space": "space", "delete": "Delete", "return": "Return"}
    def xdo(*a): subprocess.run(["xdotool", *map(str, a)], check=True)
    def key(n, down): xdo("keydown" if down else "keyup", NAMES.get(n, n))
    def move(x, y): xdo("mousemove", int(x), int(y))
    def button(down): xdo("mousedown" if down else "mouseup", 1)
    def clipboard():
        time.sleep(0.3); r = subprocess.run(["xclip", "-selection", "clipboard", "-t", "image/png", "-o"], capture_output=True, timeout=10); return Image.open(io.BytesIO(r.stdout)) if r.stdout else None

def combo(*k):
    for n in k: key(n, True); time.sleep(0.03)
    for n in reversed(k): key(n, False); time.sleep(0.03)
def drag(a, b, steps=14, hold=0.12):
    move(*a); time.sleep(0.5); button(True); time.sleep(0.05)
    for i in range(1, steps + 1): move(a[0] + (b[0] - a[0]) * i / steps, a[1] + (b[1] - a[1]) * i / steps); time.sleep(0.016)
    time.sleep(hold); button(False)
def click(x, y): move(x, y); time.sleep(0.15); button(True); time.sleep(0.05); button(False)
def screen():
    if WAY: subprocess.run(["grim", str(DATA / "s.png")], check=True); return Image.open(DATA / "s.png").copy()
    return ImageGrab.grab()
def shot(n): i = screen(); i.save(OUT / f"{n}.png"); return i
def foto(k, x, y, w, h):
    n = k.count(); k("aktion Region"); k.wait("Auswahl", lambda: "Overlay" in k.windows(), 15); time.sleep(0.5); k(f"bereich {x} {y} {w} {h}"); k.wait("Aufnahme", lambda: k.count() > n)
def rgb(h): return tuple(int(h[i:i + 2], 16) for i in (1, 3, 5))
def near(a, b, t=12): return all(abs(x - y) <= t for x, y in zip(a[:3], b[:3]))

class Knips:
    """Ein laufendes Knips, das Befehle des Prüfstands über die Standardeingabe nimmt."""
    def __init__(self):
        env = dict(os.environ, KNIPS_DATA_DIR=str(DATA), KNIPS_STATS="1", KNIPS_SICHTBAR="1", RUST_BACKTRACE="1"); self.err = open(OUT / "knips.err", "ab")
        lupe = ["gdb", "-batch", "-quiet", "-ex", "set print thread-events off", "-ex", "run", "-ex", "bt 25", "-ex", "info registers rip", "--args"] if os.environ.get("KNIPS_GDB") else []  # zeigt bei einem Absturz die Stelle
        self.p = subprocess.Popen([*lupe, str(KNIPS), "--script", "-"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=self.err, env=env); self.q = queue.Queue(); threading.Thread(target=self.read, daemon=True).start()
    def read(self):
        for l in self.p.stdout: self.q.put(l.decode("utf-8", "replace").rstrip())
        self.q.put(None)
    def __call__(self, cmd, timeout=30):
        try: self.p.stdin.write((cmd + "\n").encode()); self.p.stdin.flush(); o = []
        except OSError: time.sleep(1); print("   letzte Ausgabe:", *[l for l in self.q.queue if l is not None], sep="\n    ", flush=True); raise RuntimeError(f"Knips ist abgestürzt (Code {self.p.wait()})")
        while True:
            l = self.q.get(timeout=timeout)
            if l is None: raise RuntimeError(f"Knips ist beendet (Code {self.p.wait()})")
            if l == ".": break
            o.append(l)
        t = "\n".join(o); print(f"  > {cmd}" + ("\n    " + t.replace("\n", "\n    ") if t else ""), flush=True); return t
    def windows(self):
        import re
        return {m[0]: tuple(float(v) for v in m[1:]) for m in re.findall(r"(\w+)(?:\(\d+\))? \w+ \{ x: ([-\d.]+), y: ([-\d.]+), w: ([-\d.]+), h: ([-\d.]+)", self("fenster"))}
    def wait(self, what, ok, t=10):
        e = time.time() + t
        while time.time() < e:
            r = ok()
            if r: return r
            time.sleep(0.15)
        raise AssertionError(f"Zeit abgelaufen: {what}")
    def count(self): return len([l for l in self("liste").splitlines() if l.startswith(("Foto", "Video"))])
    def last(self): return self("liste").splitlines()[0]
    def file(self):
        import re
        m = re.search(r"(?:Done|Work|Failed) (.+?\.(?:png|webp|jxl|jpg|jpeg|mp4))", self.last()); assert m, "keine fertige Datei"; return Path(m[1])

class Fenster:
    """Prüffenster mit vier Farbfeldern, einer laufenden Kugel und einer Ablagefläche."""
    X, Y, W, H = 80, 90, 480, 360
    def __init__(self):
        self.root = TkinterDnD.Tk(); r = self.root; r.title("Prüffenster"); r.geometry(f"{self.W}x{self.H}+{self.X}+{self.Y}"); r.configure(bg="white"); c = self.c = tk.Canvas(r, width=self.W, height=self.H, highlightthickness=0); c.pack()
        for i, f in enumerate(FARBEN): x, y = i % 2 * self.W / 2, i // 2 * self.H / 2; c.create_rectangle(x, y, x + self.W / 2, y + self.H / 2, fill=f, width=0)
        self.ball = c.create_oval(0, 0, 40, 40, fill="white", width=0); self.drops = []; c.drop_target_register(DND_FILES); c.dnd_bind("<<Drop>>", self.drop); r.attributes("-topmost", True); r.lift(); self.keys = []; r.bind("<Key>", lambda e: self.keys.append(e.keysym)); self.tick()
    def drop(self, e): self.drops += [Path(p) for p in self.root.tk.splitlist(e.data)]; return e.action
    def tick(self): t = time.time(); x = self.W / 2 + math.cos(t * 3) * 180; y = self.H / 2 + math.sin(t * 3) * 12; self.c.coords(self.ball, x - 20, y - 20, x + 20, y + 20); self.root.after(16, self.tick)
    @property
    def at(self): return self.c.winfo_rootx(), self.c.winfo_rooty()

RES = []
def test(name, wo="maus"):
    """`wo`: maus = braucht echte Maus und Tasten, immer = läuft überall, wayland = nur dort."""
    def deco(f):
        if wo == "immer" or (wo == "wayland") == WAY: TESTS.append((name, f))
        return f
    return deco
TESTS = []

@test("Start, Infobereich und Kürzel")
def t_start(k, f):
    time.sleep(2); r = k("kuerzel"); shot("01-start"); assert "abgelehnt: []" in r, r; k("zu"); k.wait("Hauptfenster zu", lambda: "Main" not in k.windows())
@test("Bereich über Tastenkürzel, Maße und Farben stimmen")
def t_region(k, f):
    n = k.count(); x, y = f.at; combo("alt", "shift", "4"); k.wait("Auswahl", lambda: "Overlay" in k.windows()); time.sleep(0.6); move(x + 20, y + 20); time.sleep(0.3); button(True)
    for i in range(1, 21): move(x + 20 + i * 20, y + 20 + i * 15); time.sleep(0.016)
    time.sleep(0.3); shot("02-auswahl"); button(False); k.wait("Aufnahme", lambda: k.count() > n); time.sleep(1.0); shot("03-karte"); k("leerlauf", 60); p = k.file(); shutil.copy(p, OUT / ("02-ergebnis" + p.suffix)); assert " 400x300 " in " " + k.last(), k.last()
    if p.suffix in (".png", ".webp"):
        i = Image.open(p).convert("RGB")
        for (px, py), c in zip([(30, 30), (370, 30), (30, 270), (370, 270)], FARBEN): assert near(i.getpixel((px, py)), rgb(c)), (px, py, i.getpixel((px, py)), c)
@test("Esc bricht die Auswahl ab")
def t_esc(k, f):
    n = k.count(); combo("alt", "shift", "4"); k.wait("Auswahl", lambda: "Overlay" in k.windows()); time.sleep(0.5); combo("esc"); k.wait("Ende der Auswahl", lambda: "Overlay" not in k.windows(), 4); assert k.count() == n
@test("Aufnahmeleiste öffnen und mit Esc schließen")
def t_bar(k, f):
    combo("alt", "shift", "5"); k.wait("Leiste", lambda: "Overlay" in k.windows()); time.sleep(1.0); shot("04-leiste"); combo("esc"); k.wait("Ende der Leiste", lambda: "Overlay" not in k.windows(), 4)
@test("Fenster anklicken")
def t_window(k, f):
    n = k.count(); x, y = f.at; k("aktion Window"); k.wait("Auswahl", lambda: "Overlay" in k.windows()); time.sleep(0.6); move(x + 200, y + 100); time.sleep(0.5); shot("05-fensterwahl"); click(x + 201, y + 101); k.wait("Aufnahme", lambda: k.count() > n); k("leerlauf", 60); p = k.file(); shutil.copy(p, OUT / ("05-ergebnis" + p.suffix)); i = Image.open(p).convert("RGB") if p.suffix in (".png", ".webp") else None
    if i: c = {i.getpixel((a, b)) for a in range(0, i.width, 9) for b in range(0, i.height, 9)}; assert all(any(near(q, rgb(h)) for q in c) for h in FARBEN), "Farben des Fensters fehlen"
@test("Bildschirm in die Zwischenablage")
def t_clip(k, f):
    combo("ctrl", "alt", "shift", "3"); time.sleep(1.5); i = clipboard(); assert i, "nichts in der Zwischenablage"; w = screen(); assert i.size == w.size, (i.size, w.size); x, y = f.at; assert near(i.convert("RGB").getpixel((x + 30, y + 30)), rgb(FARBEN[0]))
@test("Karte in ein anderes Programm ziehen")
def t_drag(k, f):
    k('setze thumb.secs 60'); n = len(f.drops); foto(k, 100, 130, 300, 200); k.wait("Karte", lambda: "Thumb" in k.windows()); time.sleep(1.2); k("leerlauf", 60); x, y, w, h = k.windows()["Thumb"]; print("    Karte", (x, y, w, h)); a = (x + w / 2, y + h - 80); tx, ty = f.at; b = (tx + 240, ty + 180); move(*a); time.sleep(0.4); button(True)
    for i in range(1, 41):
        move(a[0] + (b[0] - a[0]) * i / 40, a[1] + (b[1] - a[1]) * i / 40); time.sleep(0.02)
        if i == 25: time.sleep(0.2); shot("06-ziehen")
    time.sleep(0.4); button(False); k.wait("Ablage", lambda: len(f.drops) > n, 6); p = f.drops[-1]; print("    abgelegt:", p); assert p.exists() and p.stat().st_size > 0; Image.open(p).load()
@test("Ziehen ohne Ziel: Karte bleibt")
def t_back(k, f):
    n = len(f.drops); foto(k, 100, 130, 300, 200); time.sleep(1.5); x, y, w, h = k.windows()["Thumb"]; drag((x + w / 2, y + h - 80), (x - 100, y + 200)); time.sleep(0.12); shot("07-rueckflug"); time.sleep(0.8); assert len(f.drops) == n; assert "Thumb" in k.windows()
@test("Bildschirmvideo mit Ton")
def t_video(k, f):
    n = k.count(); x, y = f.at; k("setze videos.delay 0"); k('setze videos.codec "Raw"'); k("setze videos.fps 30"); combo("alt", "shift", "6"); k.wait("Auswahl", lambda: "Overlay" in k.windows()); time.sleep(0.6); drag((x + 10, y + 10), (x + 450, y + 330)); time.sleep(1.2); s = ton(); time.sleep(3.0); shot("08-aufnahme"); combo("alt", "shift", "6"); k.wait("Video", lambda: k.last().startswith("Video"), 25); k("leerlauf", 90)
    if s: s.wait()
    film(k.file(), 0, 0, s)
def film(p, x, y, s):
    """Prüft Bild, Bewegung und Ton eines Videos; das Prüffenster liegt darin bei x, y."""
    assert p.suffix == ".mp4"; shutil.copy(p, OUT / "08-video.mp4"); r = subprocess.run([str(FFMPEG), "-hide_banner", "-ss", "1.5", "-i", str(p), "-frames:v", "1", "-c:v", "ppm", "-f", "image2pipe", "-"], capture_output=True); i = Image.open(io.BytesIO(r.stdout)).convert("RGB"); i.save(OUT / "08-bild.png"); print("   ", [l.strip() for l in r.stderr.decode("utf-8", "replace").splitlines() if "Stream" in l or "Duration" in l][:4])
    for (px, py), c in zip([(30, 30), (410, 30), (30, 290), (410, 290)], FARBEN): assert near(i.getpixel((x + px, y + py)), rgb(c), 14), (px, py, i.getpixel((x + px, y + py)), c)
    fr = subprocess.run([str(FFMPEG), "-hide_banner", "-i", str(p), "-an", "-vf", "scale=110:80,format=rgb24", "-c:v", "rawvideo", "-f", "rawvideo", "-"], capture_output=True).stdout; z = 110 * 80 * 3; v = [fr[i:i + z] for i in range(0, len(fr), z)]; same = sum(a == b for a, b in zip(v, v[1:])); print(f"    {len(v)} Bilder, {same} Wiederholungen"); assert len(v) > 60 and same < len(v) * 0.5
    if s: pegel(p)
def ton():
    """Spielt einen 440-Hz-Ton, wenn die Prüfmaschine eine Tonausgabe hat."""
    if not os.environ.get("KNIPS_TON"): print("    kein Tongerät auf dieser Maschine, Tonprüfung ausgelassen"); return None
    p = DATA / "ton.wav"
    with wave.open(str(p), "wb") as w: w.setnchannels(2); w.setsampwidth(2); w.setframerate(48000); w.writeframes(b"".join(struct.pack("<hh", *(int(9000 * math.sin(i * 440 * math.tau / 48000)),) * 2) for i in range(48000 * 2)))
    return subprocess.Popen([sys.executable, "-c", f"import winsound; winsound.PlaySound({str(p)!r}, winsound.SND_FILENAME)"] if WIN else ["paplay", str(p)])
def pegel(p):
    r = subprocess.run([str(FFMPEG), "-loglevel", "error", "-i", str(p), "-vn", "-ac", "1", "-ar", "48000", "-c:a", "pcm_f32le", "-f", "f32le", "-"], capture_output=True).stdout; v = struct.unpack(f"<{len(r) // 4}f", r); b = 4800; best = 0
    for i in range(0, len(v) - b, b):
        w = v[i:i + b]; e = math.sqrt(sum(q * q for q in w) / b); s = math.hypot(sum(q * math.cos(j * 440 * math.tau / 48000) for j, q in enumerate(w)), sum(q * math.sin(j * 440 * math.tau / 48000) for j, q in enumerate(w))) * math.sqrt(2) / b; best = max(best, s if e and s / e > 0.9 else 0)
    print(f"    440-Hz-Ton in der Aufnahme: Pegel {best:.3f}"); assert best > 0.05, "der Ton fehlt in der Aufnahme"
@test("Hauptfenster und Editor", "immer")
def t_main(k, f):
    k("main 0"); time.sleep(1.5); shot("09-haupt"); k(f"bild haupt {OUT / '09-haupt-innen.png'}"); k("editor 0"); time.sleep(2.5); shot("10-editor"); assert "Editor" in k.windows(); k("taste editor 49 -"); time.sleep(1.2); shot("11-editor-laeuft"); k("zu")
def neu(k, tu, t=40):
    """Führt `tu` aus und wartet auf die Aufnahme, die dabei entsteht; zurück kommen ihre Zeile und Datei, wenn alles klein gerechnet ist."""
    k("leerlauf", 90); alt = {l for l in k("liste").splitlines() if l}; pfade = " ".join(alt); tu()
    def da():
        l = k.last(); import re; m = re.search(r"(?:Done|Work|Failed) (.+?\.(?:png|webp|jxl|jpg|jpeg|mp4))", l); return m and m[1] not in pfade
    k.wait("neue Aufnahme", da, t); k("leerlauf", 240); return k.last(), k.file()
def strom(p): return subprocess.run([str(FFMPEG), "-hide_banner", "-i", str(p)], capture_output=True).stderr.decode("utf-8", "replace")
def einzelbild(p): return Image.open(io.BytesIO(subprocess.run([str(FFMPEG), "-loglevel", "error", "-ss", "1", "-i", str(p), "-frames:v", "1", "-c:v", "ppm", "-f", "image2pipe", "-"], capture_output=True).stdout)).convert("RGB")
@test("Videos klein rechnen: x265 und AV1, mit Mikrofon", "immer")
def t_small(k, f):
    import re
    k("zu"); time.sleep(0.5); k("setze videos.delay 0"); k("setze videos.fps 30"); k('setze videos.effort "Quick"')
    for codec, art, mic in (("Hevc", "hevc", "null"), ("Av1", "av1", '""')):
        k(f'setze videos.codec "{codec}"'); k(f"setze videos.mic {mic}")
        def film(): k("aktion RecordScreen"); time.sleep(3.0); s = ton(); time.sleep(2.0); k("stopp"); s and s.wait()
        l, p = neu(k, film); z = strom(p); print("   ", l, "|", [q.strip()[:110] for q in z.splitlines() if "Stream" in q]); assert " Done " in l, l
        vor, nach = map(int, re.search(r"s (\d+) → (\d+) ", l).groups()); assert nach < vor and abs(p.stat().st_size - nach) < 10, (vor, nach); assert f"Video: {art}" in z and "Audio: aac" in z, z
        i = einzelbild(p); x, y = f.at; assert near(i.getpixel((x + 30, y + 30)), rgb(FARBEN[0]), 20) and near(i.getpixel((x + 410, y + 290)), rgb(FARBEN[3]), 20), (i.getpixel((x + 30, y + 30)), i.getpixel((x + 410, y + 290)))
        if os.environ.get("KNIPS_TON"): pegel(p)
    k('setze videos.codec "Raw"'); k("setze videos.mic null")
@test("Editor: Pfeil ins Foto, Video kürzen, als Kopie sichern", "immer")
def t_edit(k, f):
    import re
    alt, p = neu(k, lambda: foto(k, 100, 130, 300, 200)); k("editor 0"); time.sleep(1.5); _, _, w, h = k.windows()["Editor"]; k(f"ab editor {w / 2 - 60} {h / 2 - 20}"); k(f"maus editor {w / 2 + 60} {h / 2 + 20}"); time.sleep(0.2); k(f"auf editor {w / 2 + 60} {h / 2 + 20}"); time.sleep(0.4); shot("13-pfeil")
    l, q = neu(k, lambda: k("klick editor Als Kopie")); a, b = Image.open(p).convert("RGB"), Image.open(q).convert("RGB"); print("   ", l); assert a.size == b.size and a.tobytes() != b.tobytes(), "der Pfeil fehlt"; k("zu"); time.sleep(0.5)
    v = k("liste").splitlines(); n = next(i for i, l in enumerate(v) if l.startswith("Video")); lang = float(re.search(r" ([\d.]+)s ", v[n])[1]); k(f"editor {n}"); time.sleep(2.0); _, _, w, h = k.windows()["Editor"]; y = h - 92; k(f"ab editor {w - 28} {y}"); k(f"maus editor {92 + (w - 120) / 2} {y}"); time.sleep(0.4); k(f"auf editor {92 + (w - 120) / 2} {y}"); time.sleep(0.5); shot("13-kuerzen")
    l, q = neu(k, lambda: k("klick editor Als Kopie")); kurz = float(re.search(r" ([\d.]+)s ", l)[1]); print("   ", l, f"| {lang} s → {kurz} s"); assert l.startswith("Video") and abs(kurz - lang / 2) < 0.25, (lang, kurz); m = re.search(r"Duration: 00:00:([\d.]+)", strom(q)); assert abs(float(m[1]) - kurz) < 0.2, m[0]; k("zu")
@test("Papierkorb und Rückgängig", "immer")
def t_trash(k, f):
    foto(k, 100, 130, 200, 150); time.sleep(0.5); k("leerlauf", 60); p = k.file(); n = k.count(); k("loesche 0"); time.sleep(1.5); assert k.count() == n - 1 and not p.exists(), "nicht gelöscht"; k("main 0"); time.sleep(0.8); k("klick haupt Widerrufen"); k.wait("Rückgängig", lambda: k.count() == n and p.exists(), 6); k("zu")
if WIN:
    class NI(ctypes.Structure): _fields_ = [("size", wintypes.DWORD), ("hwnd", wintypes.HWND), ("id", wintypes.UINT), ("guid", ctypes.c_byte * 16)]
    def symbol():
        """Mitte des Knips-Symbols im Infobereich. Windows versteckt neue Symbole; hier wird es wie in den Einstellungen sichtbar geschaltet."""
        import winreg
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Control Panel\NotifyIconSettings") as o:
            for i in range(winreg.QueryInfoKey(o)[0]):
                with winreg.OpenKey(o, winreg.EnumKey(o, i), 0, winreg.KEY_READ | winreg.KEY_WRITE) as q:
                    try: p = winreg.QueryValueEx(q, "ExecutablePath")[0]
                    except OSError: continue
                    if p.lower().endswith("knips.exe"): winreg.SetValueEx(q, "IsPromoted", 0, winreg.REG_DWORD, 1)
        time.sleep(2); U.FindWindowW.restype = wintypes.HWND; n = NI(); n.size = ctypes.sizeof(NI); n.hwnd = U.FindWindowW("KnipsInfo", None); n.id = 1; r = wintypes.RECT(); e = ctypes.windll.shell32.Shell_NotifyIconGetRect(ctypes.byref(n), ctypes.byref(r)); assert e == 0, f"Symbol nicht gefunden ({e & 0xFFFFFFFF:x})"; print("    Symbol", (r.left, r.top, r.right, r.bottom)); return (r.left + r.right) // 2, (r.top + r.bottom) // 2
    def rechts(x, y): move(x, y); time.sleep(0.3); send(IN(0, IU(mi=MI(0, 0, 0, 8, 0, 0)))); time.sleep(0.05); send(IN(0, IU(mi=MI(0, 0, 0, 16, 0, 0))))
    @test("Symbol im Infobereich: Klick öffnet Knips, Rechtsklick das Schnellmenü")
    def t_icon(k, f):
        k("zu"); k.wait("Hauptfenster zu", lambda: "Main" not in k.windows()); x, y = symbol(); shot("12-symbol"); click(x, y); k.wait("Hauptfenster", lambda: "Main" in k.windows(), 5); time.sleep(0.5); shot("12-klick"); k("zu"); k.wait("Hauptfenster zu", lambda: "Main" not in k.windows())
        rechts(x, y); k.wait("Schnellmenü", lambda: "Tray" in k.windows(), 5); time.sleep(0.8); shot("12-rechtsklick"); click(x, y); k.wait("Hauptfenster statt Schnellmenü", lambda: "Main" in k.windows() and "Tray" not in k.windows(), 5); k("zu")
@test("Zweiter Start gibt den Auftrag weiter")
def t_second(k, f):
    r = subprocess.run([str(KNIPS), "--bereich"], env=dict(os.environ, KNIPS_DATA_DIR=str(DATA)), timeout=20); assert r.returncode == 0; k.wait("Auswahl", lambda: "Overlay" in k.windows(), 6); combo("esc"); time.sleep(0.6)

@test("Portal: Bereich, Maße und Farben stimmen", "wayland")
def w_region(k, f):
    x, y = f.at; w, h = f.c.winfo_width(), f.c.winfo_height(); print("    Fenster", (x, y, w, h)); k("aktion Region"); k.wait("Auswahl", lambda: "Overlay" in k.windows(), 15); time.sleep(1.0); shot("02-auswahl"); n = k.count(); k(f"bereich {x} {y} {w} {h}"); k.wait("Aufnahme", lambda: k.count() > n); time.sleep(1.0); shot("03-karte"); k("leerlauf", 60); p = k.file(); shutil.copy(p, OUT / ("02-ergebnis" + p.suffix)); assert f" {w}x{h} " in " " + k.last(), k.last(); i = Image.open(p).convert("RGB")
    for (px, py), c in zip([(20, 20), (f.W - 20, 20), (20, f.H - 20), (f.W - 20, f.H - 20)], FARBEN): assert near(i.getpixel((px, py)), rgb(c)), (px, py, i.getpixel((px, py)), c)
@test("Portal: Bildschirmvideo mit Ton", "wayland")
def w_video(k, f):
    n = k.count(); x, y = f.at; k("setze videos.delay 0"); k('setze videos.codec "Raw"'); k("setze videos.fps 30"); k("aktion RecordScreen"); time.sleep(4); s = ton(); time.sleep(3); shot("08-aufnahme"); k("stopp"); k.wait("Video", lambda: k.last().startswith("Video"), 25); k("leerlauf", 90)
    if s: s.wait()
    film(k.file(), x, y, s)
@test("Portal: Leiste", "wayland")
def w_bar(k, f):
    k("aktion Toolbar"); k.wait("Leiste", lambda: "Overlay" in k.windows(), 15); time.sleep(1.2); shot("04-leiste"); k("taste auswahl 53 -"); k.wait("Ende der Leiste", lambda: "Overlay" not in k.windows(), 4)
if WAY: TESTS.sort(key=lambda t: not t[0].startswith("Portal"))  # Hauptfenster und Papierkorb brauchen schon Aufnahmen
def main(f):
    k = None; ok = False
    try:
        k = Knips(); k("setze general.welcomed true"); k('setze shots.effort "Quick"'); k('setze shots.format "Webp"')
        for name, t in TESTS:
            print(f"\n== {name}", flush=True)
            try: t(k, f); RES.append((name, True, "")); print("   in Ordnung", flush=True)
            except Exception as e:
                RES.append((name, False, f"{type(e).__name__}: {e}")); traceback.print_exc(); sys.stderr.flush()
                try: shot(f"fehler-{len(RES):02}"); k("lage"); WAY or (button(False), combo("esc"), time.sleep(0.5), combo("esc"))
                except Exception as e: print("   Knips antwortet nicht:", e); k.p.kill(); k.p.wait(); k = Knips()
        k.p.stdin.write(b"ende\n"); k.p.stdin.flush(); c = k.p.wait(15); RES.append(("Sauber beenden", c == 0, f"Code {c}")); ok = all(r[1] for r in RES)
    except Exception: traceback.print_exc()
    finally:
        b = "\n".join(f"{'✅' if o else '❌'} {n}{'' if o else ' – ' + m}" for n, o, m in RES); print("\n" + b, flush=True); (OUT / "bericht.md").write_text(b + "\n", encoding="utf-8"); s = os.environ.get("GITHUB_STEP_SUMMARY")
        if s: open(s, "a", encoding="utf-8").write(b.replace("\n", "  \n") + "\n")
        try: print((OUT / "knips.err").read_text("utf-8", "replace")[-6000:], flush=True)
        except OSError: pass
        os._exit(0 if ok else 1)

f = Fenster(); f.root.after(1200, lambda: threading.Thread(target=main, args=(f,), daemon=True).start()); f.root.mainloop()
