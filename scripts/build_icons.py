"""Schneidet aus der Material-Symbols-Schrift (Apache-2.0) die genutzten Symbole heraus
und erzeugt src/gfx/icons.rs. Aufruf: python build_icons.py <MaterialSymbolsRounded.ttf> <….codepoints>"""
import sys, pathlib
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer
from fontTools import subset
NAMES = """settings close check check_circle error warning info timer timer_3 timer_10 play_arrow pause stop replay movie image photo_library
videocam photo_camera screenshot_region screenshot_monitor screenshot_frame crop_free crop select_window desktop_windows fullscreen web_asset
radio_button_checked fiber_manual_record mic mic_off volume_up volume_off speaker content_copy content_paste delete edit draw ink_pen ink_highlighter
arrow_outward north_east horizontal_rule rectangle circle title text_fields blur_on looks_one format_list_numbered undo redo download save save_as folder folder_open
open_in_new visibility star more_vert more_horiz add remove search chevron_left chevron_right expand_more expand_less arrow_back arrow_forward
palette light_mode dark_mode contrast tune keyboard keyboard_command_key mouse arrow_selector_tool touch_app ads_click zoom_in colorize compress
hard_drive memory bolt auto_awesome celebration savings schedule today history notifications lock security power battery_charging_full power_settings_new
login dock_to_bottom picture_in_picture picture_in_picture_alt drag_pan drag_indicator open_with resize straighten layers ios_share content_cut
swipe_right cancel done_all refresh high_quality hd speed graphic_eq hourglass_top rocket_launch filter_center_focus center_focus_strong
magnify_fullscreen aspect_ratio shadow opacity image_search text_snippet rotate_right label calendar_month keyboard_return space_bar
backspace restart_alt do_not_disturb_on toggle_on gesture ink_eraser category select_all sort grid_view view_agenda bubble_chart""".split()
src = sys.argv[1]
f = TTFont(src)
lig = {l.split()[0]: int(l.split()[1], 16) for l in open(sys.argv[2]) if l.strip()}
out = {}; miss = []
for n in dict.fromkeys(NAMES):
    cp = lig.get(n)
    if cp is None: miss.append(n)
    else: out[n] = cp
print("fehlend:", miss)
f = TTFont(src)
o = subset.Options(); o.layout_features = []; o.notdef_outline = True; o.name_IDs = ['*']
s = subset.Subsetter(o); s.populate(unicodes=list(out.values())); s.subset(f)
f = instancer.instantiateVariableFont(f, {"GRAD": 0, "opsz": 24, "wght": 500})
root = pathlib.Path(__file__).resolve().parent.parent
f.save(root / "assets/icons.ttf")
KW = {"mood"}
with open(root / "src/gfx/icons.rs", "w") as h:
    h.write("//! Automatisch erzeugt von scripts/build_icons.py\n#![allow(dead_code)]\n")
    for n, cp in sorted(out.items()):
        h.write(f"pub const {n.upper()}: char = '\\u{{{cp:x}}}';\n")
