"""Exercise the source chooser with only synthetic launcher and Zenity responses."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile


def test(root):
    source = str(root / "Profile 2")
    profiles = [
        dict(browser="omaspaces-chromium", profile="Local", path="excluded"),
        dict(browser="google-chrome", profile="Default", path="other"),
        dict(browser="chromium", profile="Profile 2", path=source),
    ]
    env = dict(PATH=str(root), HOME=str(root), XDG_CONFIG_HOME=str(root / "config"),
               XDG_STATE_HOME=str(root / "state"), GDK_BACKEND="original",
               OMASPACES_PROFILE="previous", LANG="C.UTF-8")
    (root / "python3").symlink_to(sys.executable)
    launcher = root / "custom launcher"
    zenity = root / "zenity"
    launcher.write_text(f"""#!/usr/bin/env python3
import json, os, sys
if sys.argv[1:] == ["profiles"]:
    print({json.dumps(profiles)!r})
else:
    print(json.dumps([sys.argv[1:], dict(os.environ)]))
    sys.exit(23)
""")
    zenity.write_text("""#!/usr/bin/env python3
import json, os, sys
with open("dialog", "w") as log:
    json.dump(sys.argv[1:], log)
print(os.getenv("NAME", "Work") if "--entry" in sys.argv else os.getenv("ROW", "1"))
sys.exit(int(os.getenv("CANCEL", "0")))
""")
    for binary in (launcher, zenity):
        binary.chmod(0o700)

    script = Path(__file__).absolute().parents[1] / "chromium/choose-profile.py"
    dialog = root / "dialog"

    def run(*args, **settings):
        dialog.unlink(missing_ok=True)
        return subprocess.run([script, *args], env=dict(env, **settings), cwd=root,
                              text=True, capture_output=True, timeout=5)

    for args in ([launcher], []):
        if not args:
            (root / "omaspaces-chromium").symlink_to(launcher)
        result = run(*args)
        assert result.returncode == 0 and result.stdout == source + "\n", result
        assert "preview" in dialog.read_text()
    (root / "omaspaces-chromium").unlink()

    for lang, options, mode, label in [
        ("en", [], "--store", "Destination profile"),
        ("pl", ["--prompt"], "--prompt", "Profil docelowy"),
    ]:
        destination = "Work-2" + "x" * 26
        result = run(launcher, "--restore", destination, *options, LC_MESSAGES=lang)
        assert result.returncode == 23, result
        command, child = json.loads(result.stdout)
        assert command == ["choose-extensions", source, mode], command
        assert dict(env, OMASPACES_PROFILE=destination, LC_MESSAGES=lang).items() <= child.items()
        args = json.loads(dialog.read_text())
        text = next(arg for arg in args if arg.startswith("--text="))
        assert label in text and destination in text and "Local" not in args, args

    for settings in (dict(CANCEL="1"), dict(ROW="")):
        result = run(launcher, "--restore", "Work", **settings)
        assert result.returncode == 1 and not result.stdout, result

    result = run(launcher, "--restore-dialog", NAME="Test-2")
    assert result.returncode == 23 and json.loads(result.stdout)[1]["OMASPACES_PROFILE"] == "Test-2"
    assert "Test-2" in dialog.read_text()
    for settings in (dict(CANCEL="1"), dict(NAME=""), dict(NAME="../x")):
        result = run(launcher, "--restore-dialog", **settings)
        assert result.returncode and not result.stdout and "--entry" in dialog.read_text()

    invalid = [[launcher, "--restore", name] for name in ("", "a" * 33, "../x", "a_b", "Łódź")]
    invalid.extend([["--restore", "Work"], [launcher, "--restore"], [launcher, "--prompt"],
                    [launcher, "--restore", "--prompt"], [launcher, "--restore", "Work", "--store"]])
    for args in invalid:
        result = run(*args)
        assert result.returncode and not result.stdout and not dialog.exists(), result
        assert "Usage:" in result.stderr or "Invalid destination" in result.stderr, result


with tempfile.TemporaryDirectory() as work:
    test(Path(work))
    print("Source preview, extension selection, cancellation and destination checks OK")
