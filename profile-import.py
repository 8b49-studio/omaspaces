#!/usr/bin/python3
"""Import ordinary browser data into a *new* OmaSpaces profile."""

import fcntl
import json
import os
import re
import sqlite3
import subprocess
import sys
import tempfile
import unicodedata
import uuid
from contextlib import closing
from pathlib import Path
from urllib.parse import unquote, urlsplit


class ImportFailure(Exception):
    """Only these fixed, non-private messages may reach the picker."""


def authorize() -> None:
    """Let the desktop authenticate the local user. No privileges change."""
    try:
        # Field 22 follows the process name in parentheses and 19 other fields.
        start = Path("/proc/self/stat").read_text().rsplit(")", 1)[1].split()[19]
        subject = f"{os.getpid()},{start},{os.getuid()}"
        result = subprocess.run(
            ["/usr/bin/pkcheck", "--action-id", "org.omaspaces.import-data",
             "--process", subject, "--allow-user-interaction"],
            stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL, timeout=150, check=False,
        )
    except (OSError, IndexError, subprocess.TimeoutExpired) as exc:
        raise ImportFailure("Authorization unavailable") from exc
    if result.returncode in (1, 3):
        raise ImportFailure("Authorization declined")
    if result.returncode != 0:
        raise ImportFailure("Authorization unavailable")


BROWSERS = {
    "chrome": ("Google Chrome", "google-chrome"),
    "chromium": ("Chromium", "chromium"),
    "brave": ("Brave", "BraveSoftware/Brave-Browser"),
}
CATEGORIES = {"bookmarks", "history", "extensions"}
HISTORY_ERROR = "History unavailable. Close the source browser and retry."


def ordinary(path: Path, *, directory=False) -> bool:
    if not path.is_absolute() or ".." in path.parts or any(p.is_symlink() for p in (path, *path.parents)):
        return False
    return path.is_dir() if directory else path.is_file()


def read_json(path: Path) -> dict:
    if not ordinary(path) or path.stat().st_size > 64 * 1024 * 1024:
        raise ImportFailure("Import failed")
    with path.open(encoding="utf-8") as file:
        data = json.load(file)
    if not isinstance(data, dict):
        raise ImportFailure("Import failed")
    return data


def extension_ids(folder: Path):
    if not ordinary(folder, directory=True):
        return
    # Only public store identifiers. Never open extension code or settings.
    for item in folder.iterdir():
        if re.fullmatch("[a-p]{32}", item.name) and not item.is_symlink() and item.is_dir():
            yield item.name


def extension_name(folder: Path) -> str:
    """After confirmation, read just the public package label for a store link."""
    try:
        versions = [v for v in folder.iterdir()
                    if re.fullmatch(r"[0-9]{1,5}(?:\.[0-9]{1,5}){0,3}(?:_[0-9]{1,6})?", v.name)
                    and ordinary(v, directory=True)]
        version = max(versions, key=lambda v: tuple(map(int, re.split("[._]", v.name))))
        manifest = read_json(version / "manifest.json")
        name = manifest.get("name")
        marker = re.fullmatch("__MSG_([A-Za-z0-9_]+)__", name or "")
        if marker:
            locale = manifest.get("default_locale")
            if not re.fullmatch("[a-zA-Z]{2,3}(?:_[a-zA-Z]{2,4})?", locale or ""):
                return folder.name
            messages = read_json(version / "_locales" / locale / "messages.json")
            name = next((v.get("message") for k, v in messages.items()
                         if k.lower() == marker[1].lower() and isinstance(v, dict)), None)
        if isinstance(name, str) and name.isprintable() and 0 < len(name.strip()) <= 100:
            return name.strip()
    except (ImportFailure, OSError, TypeError, ValueError, RecursionError):
        pass
    return folder.name


def sources():
    config = Path(os.environ.get("XDG_CONFIG_HOME") or Path.home() / ".config")
    for key, (browser, directory) in BROWSERS.items():
        root = config / directory
        try:
            cache = read_json(root / "Local State")["profile"]["info_cache"]
        except (ImportFailure, KeyError, TypeError, ValueError, OSError):
            continue
        if not isinstance(cache, dict):
            continue
        for leaf, info in sorted(cache.items()):
            if not re.fullmatch(r"Default|Profile [0-9]+", leaf):
                continue
            folder = root / leaf
            if not ordinary(folder, directory=True):
                continue
            name = info.get("name") if isinstance(info, dict) else None
            if not isinstance(name, str) or not name.strip() or "@" in name or not name.isprintable():
                name = leaf
            try:
                available = {
                    "bookmarks": ordinary(folder / "Bookmarks"),
                    "history": ordinary(folder / "History"),
                    "extensions": any(extension_ids(folder / "Extensions")),
                }
            except OSError:
                continue
            yield {
                "id": f"{key}:{leaf}",
                "name": name.strip()[:96],
                "browser": browser,
                **available,
            }, folder


# Omit authentication, account recovery and sensitive deep links. In particular
# never copy URL credentials, opaque fragments, or signed query strings.
PRIVATE_LINK = re.compile(
    r"(?:^|[^a-z0-9])(?:accounts?|auth(?:orize|entication)?|oauth2?|login|logon|logout|sign[-_]?in|"
    r"password|passwd|reset|recovery|callback|saml(?:request|response)?|sso|session(?:id)?|"
    r"token|secret|jwt|sig(?:nature)?|key|code|state|ticket|otp|invite|verify)(?:$|[^a-z0-9])",
    re.IGNORECASE,
)


def web_host(url):
    if not isinstance(url, str) or len(url) > 8192 or not url.isprintable() or "\\" in url:
        return None
    try:
        parts = urlsplit(url)
        if (parts.scheme not in ("https", "http") or not parts.hostname or parts.username is not None
                or "%" in parts.netloc or " " in parts.netloc or parts.port == 0):
            return None
        decoded = unquote(unquote(url))
        if PRIVATE_LINK.search(decoded) or re.search(r"[A-Za-z0-9_-]{48,}", decoded):
            return None
        return parts.hostname
    except ValueError:
        return None


def write_bookmarks(source: Path, destination: Path, kinds: set[str], counts: dict):
    roots = read_json(source / "Bookmarks")["roots"] if "bookmarks" in kinds else {}
    ids = iter(range(4, sys.maxsize))

    def children(parent: dict, depth: int):
        if depth > 64:
            raise ImportFailure("Import failed")
        for item in parent.get("children", []):
            kind = item.get("type")
            title = item.get("name", "")
            if not isinstance(title, str):
                continue
            if kind == "folder":
                attrs = {"children": list(children(item, depth + 1))}
            elif kind == "url" and web_host(item.get("url")):
                attrs = {"url": item["url"]}
                counts["bookmarks"] += 1
            else:
                continue
            yield {"id": str(next(ids)), "guid": str(uuid.uuid4()), "type": kind, "name": title, **attrs}

    # Rebuild the three permanent roots, discarding opaque metadata and sync IDs.
    tree = {key: {"type": "folder", "id": str(i), "name": key,
                  "children": list(children(roots.get(key, {}), 0))}
            for i, key in enumerate(("bookmark_bar", "other", "synced"), 1)}
    if "extensions" in kinds:
        links = [{"id": str(next(ids)), "type": "url", "name": extension_name(source / "Extensions" / ext),
                  "url": f"https://chromewebstore.google.com/detail/{ext}"}
                 for ext in sorted(extension_ids(source / "Extensions"))]
        if links:
            links.sort(key=lambda link: link["name"].casefold())
            tree["bookmark_bar"]["children"].append(
                {"type": "folder", "id": str(next(ids)), "name": "Chrome Web Store", "children": links})
        counts["extensions"] = len(links)
    if counts["bookmarks"] or counts["extensions"]:
        destination.write_text(json.dumps({"version": 1, "roots": tree}), encoding="utf-8")


def fresh_history(scratch: Path, destination: Path):
    # Use the installed browser's own current schema. Its empty throwaway
    # profile never sees the source browser or the selected user data.
    clean = scratch / "clean"
    subprocess.run([
        "/usr/bin/google-chrome-stable", "--headless=new", "--disable-background-networking",
        "--disable-default-apps", "--disable-component-update", "--no-first-run",
        "--no-default-browser-check", f"--user-data-dir={clean}", "--dump-dom", "about:blank",
    ], check=True, timeout=15, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
       stderr=subprocess.DEVNULL, env={"HOME": str(scratch), "PATH": "/usr/bin", "LANG": "C.UTF-8"})
    (clean / "Default/History").rename(destination)


def history_stamp(path: Path):
    # immutable=1 prevents SQLite creating sidecar files in the source profile.
    # Refuse a live journal rather than reading a possibly inconsistent DB.
    if not ordinary(path):
        raise ImportFailure(HISTORY_ERROR)
    for suffix in ("-wal", "-journal"):
        side = path.with_name(path.name + suffix)
        if side.is_symlink() or (side.exists() and side.stat().st_size):
            raise ImportFailure(HISTORY_ERROR)
    stat = path.stat()
    return stat.st_ino, stat.st_mtime_ns, stat.st_size


def write_history(source: Path, destination: Path, scratch: Path) -> int:
    history_stamp(source)
    fresh_history(scratch, destination)
    stamp = history_stamp(source)
    count = 0
    with closing(sqlite3.connect(source.as_uri() + "?mode=ro&immutable=1", uri=True)) as src, \
            closing(sqlite3.connect(destination)) as dst, dst:
        src.execute("PRAGMA trusted_schema = OFF")
        if src.execute("SELECT COUNT(*) FROM sqlite_schema WHERE name IN ('urls','visits') "
                       "AND type = 'table'").fetchone()[0] != 2:
            raise ImportFailure(HISTORY_ERROR)
        # Reconstruct page visits only. Keep neither referrers nor page titles
        # (private messages can appear in tab titles). Do not copy other tables.
        rows = src.execute("""
            SELECT u.id, u.url, v.visit_time FROM urls u JOIN visits v ON v.url = u.id
            WHERE u.hidden = 0 AND typeof(u.id) = 'integer'
              AND typeof(v.visit_time) = 'integer' AND v.visit_time > 0 ORDER BY u.id
        """)
        last_id = target_id = None
        for old_id, url, when in rows:
            if old_id != last_id:
                last_id = old_id
                host = web_host(url)
                target_id = None
                if host:
                    target_id = dst.execute(
                        "INSERT INTO urls(url, title, last_visit_time) VALUES (?, ?, ?)",
                        (url, host, when)).lastrowid
            if target_id is None:
                continue
            dst.execute("INSERT INTO visits(url, visit_time, transition) VALUES (?, ?, ?)",
                        (target_id, when, 0x30000000))  # Standalone link, start and end of chain.
            dst.execute("UPDATE urls SET visit_count=visit_count+1, "
                        "last_visit_time=max(last_visit_time, ?) WHERE id=?", (when, target_id))
            count += 1
        if history_stamp(source) != stamp:
            raise ImportFailure(HISTORY_ERROR)
    return count


def new_profile(profiles: Path, label: str):
    name = label.strip()
    key = re.sub("[^a-z0-9_]", "-", name.lower()).strip("-")
    if (len(name.encode()) > 96 or any(unicodedata.category(c) == "Cc" for c in label)
            or not re.fullmatch("[a-z0-9][a-z0-9_-]{0,31}", key) or key == "default"):
        raise ImportFailure("Invalid profile name")
    if profiles.is_symlink() or (profiles.exists() and not ordinary(profiles, directory=True)):
        raise ImportFailure("Import failed")
    if (profiles / key).exists() or (profiles / key).is_symlink():
        raise ImportFailure("Profile already exists")
    if profiles.exists():
        for item in profiles.iterdir():
            meta = item / "meta.json"
            if ordinary(meta) and read_json(meta).get("name", "").lower() == name.lower():
                raise ImportFailure("Profile already exists")
    return {"id": key, "name": name}


def import_profile(state: Path, source_id: str, label: str, selected: str):
    info, source = next(((meta, folder) for meta, folder in sources() if meta["id"] == source_id),
                        (None, None))
    if not info:
        raise ImportFailure("Unknown source profile")
    kinds = set(selected.split(","))
    if not kinds <= CATEGORIES or not all(info[k] for k in kinds):
        raise ImportFailure("Choose available data")
    if not ordinary(state, directory=True) or state.stat().st_uid != os.getuid() or state.stat().st_mode & 0o077:
        raise ImportFailure("Import failed")
    profiles = state / "profiles"
    profile = new_profile(profiles, label)
    authorize()

    counts = dict.fromkeys(CATEGORIES, 0)
    with tempfile.TemporaryDirectory(prefix=".import-", dir=state) as temp:
        scratch = Path(temp)
        draft = scratch / "profile"
        data = draft / "data/Default"
        data.mkdir(parents=True, mode=0o700)
        if "history" in kinds:
            try:
                counts["history"] = write_history(source / "History", data / "History", scratch)
            except sqlite3.Error as exc:
                raise ImportFailure(HISTORY_ERROR) from exc
        if kinds & {"bookmarks", "extensions"}:
            write_bookmarks(source, data / "Bookmarks", kinds, counts)
        if not any(counts.values()):
            raise ImportFailure("Nothing to import")
        (draft / "meta.json").write_text(json.dumps(profile), encoding="utf-8")

        # Serialize just publication with the Rust profile actions. Re-check
        # conflicts after the user prompt, then publish the whole tree at once.
        flags = os.O_WRONLY | os.O_CREAT | os.O_NOFOLLOW
        with os.fdopen(os.open(state / "display.lock", flags, 0o600), "wb") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            new_profile(profiles, label)
            profiles.mkdir(mode=0o700, exist_ok=True)
            with os.fdopen(os.open(state / "desktop.changed", flags, 0o600), "wb") as marker:
                draft.rename(profiles / profile["id"])
                os.utime(marker.fileno())
    return {**profile, **counts}


def main(args):
    os.umask(0o077)
    try:
        if len(args) == 2 and args[1] == "import-sources":
            output = [meta for meta, _ in sources()]
        elif len(args) == 5 and args[1] == "import-profile":
            output = import_profile(Path(args[0]), *args[2:])
        else:
            raise ImportFailure("Import failed")
    except ImportFailure as exc:
        print(exc, file=sys.stderr)
        return 1
    except Exception:
        # Keep file paths and browsing data out of process diagnostics.
        print("Import failed", file=sys.stderr)
        return 1
    print(json.dumps(output))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
