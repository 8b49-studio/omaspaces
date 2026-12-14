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


def label(en, polish):
    locale = os.getenv("LC_ALL") or os.getenv("LC_MESSAGES") or os.getenv("LANG", "")
    return polish if locale.startswith("pl") else en


def dialog(args):
    state = Path(os.environ.get("XDG_STATE_HOME", Path.home() / ".local/state"))
    theme = state / "omarchy/current/theme/colors.toml"
    colors = tomllib.loads(theme.read_text()) if theme.exists() else {}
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
    return result.stdout.strip()


def choose(launcher, destination=None):
    profiles = json.loads(subprocess.check_output([launcher, "profiles"]))
    sources = {"google-chrome": "Google Chrome", "chromium": "Chromium"}
    profiles = [row for row in profiles if row["browser"] in sources]
    if not profiles:
        raise SystemExit("No Google Chrome or Chromium profiles found")
    if destination is None:
        title = label("Profile import", "Import profilu")
        text = label("Choose a profile to preview. No data will be copied.",
                     "Wybierz profil do podglądu. Ten krok nie kopiuje danych.")
    else:
        title = label("Select extensions", "Wybór rozszerzeń")
        text = label(f"Destination profile: {destination}\nChoose a source profile, then select extensions.",
                     f"Profil docelowy: {destination}\nWybierz profil źródłowy, a następnie rozszerzenia.")
    args = ["zenity", "--list", "--width=680", "--height=455",
            "--title=OmaSpaces · " + title, "--text=" + text,
            "--column=ID", "--column=" + label("Browser", "Przeglądarka"),
            "--column=" + label("Profile", "Profil"), "--column=Folder",
            "--hide-column=1", "--print-column=1",
            "--ok-label=" + label("Choose profile", "Wybierz profil"),
            "--cancel-label=" + label("Cancel", "Anuluj"), "--"]
    for index, row in enumerate(profiles):
        args.extend([str(index), sources[row["browser"]],
                     row.get("name") or row["profile"], row["profile"]])
    return profiles[int(dialog(args))]["path"]


if __name__ == "__main__":
    launcher, *options = sys.argv[1:] or ["omaspaces-chromium"]
    usage = "Usage: choose-profile.py [LAUNCHER [--restore-dialog | --restore DESTINATION [--prompt]]]"
    if not launcher or launcher.startswith("-"):
        raise SystemExit(usage)
    if options == ["--restore-dialog"]:
        destination = dialog([
            "zenity", "--entry", "--width=455",
            "--title=OmaSpaces · " + label("Import extensions", "Import rozszerzeń"),
            "--text=" + label("Destination profile name (letters A-Z, digits or hyphens, max 32)",
                              "Nazwa profilu docelowego (litery A–Z, cyfry lub łączniki, maks. 32)"),
        ])
        options = ["--restore", destination]
    if not options:
        print(choose(launcher))
    else:
        if len(options) < 2 or options[0] != "--restore" or options[2:] not in ([], ["--prompt"]):
            raise SystemExit(usage)
        destination = options[1]
        if destination in ("--restore", "--prompt"):
            raise SystemExit(usage)
        if not re.fullmatch("[A-Za-z0-9-]{1,32}", destination):
            raise SystemExit("Invalid destination profile name")
        source = choose(launcher, destination)
        mode = "--prompt" if options[2:] else "--store"
        os.execvpe(launcher, [launcher, "choose-extensions", source, mode],
                   dict(os.environ, OMASPACES_PROFILE=destination))
