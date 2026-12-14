#!/usr/bin/env python3
"""Use the active Omarchy palette in a process-local GTK source chooser."""
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import tomllib


def choose(launcher):
    profiles = json.loads(subprocess.check_output([launcher, "profiles"]))
    sources = {"google-chrome": "Google Chrome", "chromium": "Chromium"}
    profiles = [row for row in profiles if row["browser"] in sources]
    if not profiles:
        raise SystemExit("No Google Chrome or Chromium profiles found")
    state = Path(os.environ.get("XDG_STATE_HOME", Path.home() / ".local/state"))
    theme = state / "omarchy/current/theme/colors.toml"
    colors = tomllib.loads(theme.read_text()) if theme.exists() else {}
    pl = (os.getenv("LC_ALL") or os.getenv("LC_MESSAGES") or os.getenv("LANG", "")).startswith("pl")

    def label(en, polish):
        return polish if pl else en

    args = ["zenity", "--list", "--width=680", "--height=455",
            "--title=OmaSpaces · " + label("Profile import", "Import profilu"),
            "--text=" + label("Choose a profile to preview. No data will be copied.",
                              "Wybierz profil do podglądu. Ten krok nie kopiuje danych."),
            "--column=ID", "--column=" + label("Browser", "Przeglądarka"),
            "--column=" + label("Profile", "Profil"), "--column=Folder",
            "--hide-column=1", "--print-column=1",
            "--ok-label=" + label("Choose profile", "Wybierz profil"),
            "--cancel-label=" + label("Cancel", "Anuluj"), "--"]
    for index, row in enumerate(profiles):
        args.extend([str(index), sources[row["browser"]],
                     row.get("name") or row["profile"], row["profile"]])
    with tempfile.TemporaryDirectory() as tmp:
        keys = ("background", "foreground", "lighter_background", "selection", "accent")
        if all(re.fullmatch("#[0-9a-fA-F]{6}", colors.get(k, "")) for k in keys):
            gtk = Path(tmp) / "gtk-4.0"
            gtk.mkdir()
            (gtk / "gtk.css").write_text("""
window, headerbar, treeview, listview, columnview {{ background: {background}; color: {foreground}; }}
button, treeview header button {{ background: {lighter_background}; color: {foreground}; }}
button:hover, treeview:selected, row:selected {{ background: {selection}; color: {foreground}; }}
button.suggested-action, check:checked, radio:checked {{ background: {accent}; color: {background}; }}
""".format(**colors))
        result = subprocess.run(args, env=dict(os.environ, XDG_CONFIG_HOME=tmp, GDK_BACKEND="wayland"),
                                stdout=subprocess.PIPE, text=True)
    if result.returncode or not result.stdout.strip():
        raise SystemExit(result.returncode or 1)
    return profiles[int(result.stdout)]["path"]


if __name__ == "__main__":
    print(choose(sys.argv[1] if len(sys.argv) > 1 else "omaspaces-chromium"))
