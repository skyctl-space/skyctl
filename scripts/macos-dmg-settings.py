# dmgbuild settings for SkyCtl's disk image (scripts/make-macos-dmg.sh). The layout is bundle.macOS.dmg of
# desktop/shell/tauri.macos.conf.json (the keys Tauri's own bundler reads); paths in it are relative to desktop/shell/.
# Given with -D: app (the built SkyCtl.app), conf (that file), background (the two-resolution TIFF).
# `defines` comes from dmgbuild.
import json

with open(defines["conf"]) as f:  # noqa: F821
    dmg = json.load(f)["bundle"]["macOS"]["dmg"]


def point(p):
    return (p["x"], p["y"])


format = "UDZO"
filesystem = "HFS+"
files = [(defines["app"], "SkyCtl.app")]  # noqa: F821
symlinks = {"Applications": "/Applications"}
icon_locations = {"SkyCtl.app": point(dmg["appPosition"]), "Applications": point(dmg["applicationFolderPosition"])}
background = defines["background"]  # noqa: F821
window_rect = (point(dmg["windowPosition"]), (dmg["windowSize"]["width"], dmg["windowSize"]["height"]))
default_view = "icon-view"
show_toolbar = False
show_sidebar = False
show_status_bar = False
show_pathbar = False
show_tab_view = False
arrange_by = None
icon_size = 128
text_size = 12
label_pos = "bottom"
