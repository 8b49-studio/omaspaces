#!/usr/bin/python3
"""Import ordinary browser data into a *new* OmaSpaces profile."""

import ctypes
import ctypes.util
import fcntl
import functools
import hashlib
import json
import os
import re
import select
import sqlite3
import stat
import subprocess
import sys
import tempfile
import time
import unicodedata
import uuid
from contextlib import closing, contextmanager
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import unquote, urlsplit


class ImportFailure(Exception):
    """Only these fixed, non-private messages may reach the picker."""


IMPORT_DATA = "org.omaspaces.import-data"
# Sign-in sessions let agents act as the user, so consenting takes an
# administrator password instead of the user's own.
IMPORT_SESSION = "org.omaspaces.import-session"


def authorize(action: str = IMPORT_DATA) -> None:
    """Let the desktop authenticate the user or an administrator. No privileges change."""
    try:
        # Field 22 follows the process name in parentheses and 19 other fields.
        start = Path("/proc/self/stat").read_text().rsplit(")", 1)[1].split()[19]
        subject = f"{os.getpid()},{start},{os.getuid()}"
        result = subprocess.run(
            ["/usr/bin/pkcheck", "--action-id", action,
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


# Linux browser catalog, root selection and profile discovery adapted from
# pingdotgg/t3code, apps/desktop/src/preview/BrowserImport/Sources.ts
# b3afee694827628648dc7e9f069d60f63a960403, MIT, see LICENSE.t3code.
# Display name, user data directory and the libsecret application holding the cookie key.
BROWSERS = {
    "chrome": ("Google Chrome", "google-chrome", "chrome"),
    "chromium": ("Chromium", "chromium", "chromium"),
    "edge": ("Microsoft Edge", "microsoft-edge", "msedge"),
    "brave": ("Brave", "BraveSoftware/Brave-Browser", "brave"),
    # Vivaldi and Helium keep the application names of the Chromium they derive from.
    "vivaldi": ("Vivaldi", "vivaldi", "chrome"),
    "opera": ("Opera", "opera", "opera"),
    "helium": ("Helium", "net.imput.helium", "chromium"),
}
CATEGORIES = {"bookmarks", "history", "extensions", "emailHint", "cookies"}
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


def cookie_database(folder: Path):
    # Windows builds keep the store under Network/, Linux beside the profile, and a
    # migration can leave the other copy behind: the newer file is the live one.
    found = [candidate for candidate in (folder / "Network/Cookies", folder / "Cookies") if ordinary(candidate)]
    return max(found, key=lambda candidate: candidate.stat().st_mtime_ns, default=None)


def config_home(variable: str, fallback: Path) -> Path:
    config = Path(os.environ.get(variable, ""))
    return config if config.is_absolute() else fallback


def profile_cache(root: Path) -> dict:
    try:
        cache = read_json(root / "Local State")["profile"]["info_cache"]
        return cache if isinstance(cache, dict) else {}
    except (ImportFailure, KeyError, TypeError, ValueError, OSError, RecursionError):
        return {}


def email_hint(value) -> str:
    if not isinstance(value, str) or len(value) > 254:
        return ""
    local, _, domain = value.partition("@")
    if not re.fullmatch(r"[a-zA-Z0-9._+%-]{1,64}", local) or local.startswith(".") or local.endswith(".") or ".." in local:
        return ""
    labels = domain.split(".")
    if len(labels) < 2 or not all(re.fullmatch(r"[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?", label)
                                  for label in labels):
        return ""
    return value


def sources():
    config = config_home("XDG_CONFIG_HOME", Path.home() / ".config")
    chrome_config = config_home("CHROME_CONFIG_HOME", config)
    for key, (browser, directory, application) in BROWSERS.items():
        root = (chrome_config if key in ("chrome", "chromium") else config) / directory
        if not ordinary(root, directory=True):
            continue
        cache = profile_cache(root)
        try:
            entries = os.listdir(root)
        except OSError:
            entries = []
        for leaf in sorted(cache.keys() | set(entries)):
            if not re.fullmatch(r"Default|Profile [0-9]+", leaf):
                continue
            folder = root / leaf
            if not ordinary(folder, directory=True):
                continue
            info = cache.get(leaf)
            if not isinstance(info, dict):
                info = {}
            name = info.get("name")
            if not isinstance(name, str) or not name.strip() or "@" in name or not name.isprintable():
                name = leaf
            email = email_hint(info.get("user_name"))
            try:
                available = {
                    "bookmarks": ordinary(folder / "Bookmarks"),
                    "history": ordinary(folder / "History"),
                    "extensions": any(extension_ids(folder / "Extensions")),
                    "emailHint": bool(email),
                    "cookies": cookie_database(folder) is not None,
                }
            except OSError:
                continue
            if leaf not in cache and not any(available.values()):
                continue
            yield {
                "id": f"{key}:{leaf}",
                "name": name.strip()[:96],
                "browser": browser,
                **available,
            }, folder, email, application


def selected_source(source_id: str):
    for info, folder, email, application in sources():
        if info["id"] == source_id:
            stat, database = folder.stat(), cookie_database(folder)
            jar = database.stat() if database else None
            # The cookie store is bound too: it is opened only after the prompts.
            return info, folder, email, application, (stat.st_dev, stat.st_ino, jar and (jar.st_dev, jar.st_ino))
    raise ImportFailure("Unknown source profile")


# Omit authentication, account recovery and sensitive deep links. In particular
# never copy URL credentials, opaque fragments, or signed query strings.
PRIVATE_LINK = re.compile(
    r"(?:^|[^a-z0-9])(?:accounts?|auth(?:orize|entication)?|oauth2?|login|logon|logout|sign[-_]?in|"
    r"password|passwd|reset|recovery|callback|saml(?:request|response)?|sso|session(?:id)?|"
    r"(?:api|access|auth|session|id|refresh|csrf|reset|bearer|private|client)?(?:token|secret|key)|"
    r"jwt|sig(?:nature)?|code|state|ticket|otp|invite|verify)(?:$|[^a-z0-9])",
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


def write_bookmarks(roots: dict, destination: Path, counts: dict, extensions: Path | None = None):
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
                if "skipped" in counts:
                    counts["skipped"] += 1
                continue
            yield {"id": str(next(ids)), "guid": str(uuid.uuid4()), "type": kind, "name": title, **attrs}

    # Rebuild the three permanent roots, discarding opaque metadata and sync IDs.
    tree = {key: {"type": "folder", "id": str(i), "name": key,
                  "children": list(children(roots.get(key, {}), 0))}
            for i, key in enumerate(("bookmark_bar", "other", "synced"), 1)}
    if extensions is not None:
        links = [{"id": str(next(ids)), "type": "url", "name": extension_name(extensions / ext),
                  "url": f"https://chromewebstore.google.com/detail/{ext}"}
                 for ext in sorted(extension_ids(extensions))]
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
    with closing(sqlite3.connect(source.as_uri() + "?mode=ro&immutable=1", uri=True)) as src, \
            closing(sqlite3.connect(destination)) as dst, dst:
        src.execute("PRAGMA trusted_schema = OFF")
        if src.execute("SELECT COUNT(*) FROM sqlite_schema WHERE name IN ('urls','visits') "
                       "AND type = 'table'").fetchone()[0] != 2:
            raise ImportFailure(HISTORY_ERROR)
        # Reconstruct page visits only. Keep neither referrers nor page titles
        # (private messages can appear in tab titles). Do not copy other tables.
        rows = src.execute("""
            SELECT u.url, v.visit_time FROM urls u JOIN visits v ON v.url = u.id
            WHERE u.hidden = 0 AND typeof(u.id) = 'integer'
              AND typeof(v.visit_time) = 'integer' AND v.visit_time > 0 ORDER BY u.id
        """)
        count = insert_visits(dst, eligible_visits(rows))
        if history_stamp(source) != stamp:
            raise ImportFailure(HISTORY_ERROR)
    return count


def eligible_visits(rows):
    """Filter grouped visits once per URL, before starting Chrome for a file import."""
    last_url = host = None
    for url, when in rows:
        if url != last_url:
            last_url = url
            host = web_host(url)
        if host:
            yield url, host, when


def insert_visits(dst, rows) -> int:
    count = 0
    last_url = None
    for url, host, when in rows:
        if url != last_url:
            last_url = url
            target_id = dst.execute(
                "INSERT INTO urls(url, title, last_visit_time) VALUES (?, ?, ?)",
                (url, host, when)).lastrowid
        dst.execute("INSERT INTO visits(url, visit_time, transition) VALUES (?, ?, ?)",
                    (target_id, when, 0x30000000))  # Standalone link, start and end of chain.
        dst.execute("UPDATE urls SET visit_count=visit_count+1, "
                    "last_visit_time=max(last_visit_time, ?) WHERE id=?", (when, target_id))
        count += 1
    return count


def new_profile(profiles: Path, label: str):
    name = label.strip()
    key = re.sub("[^a-z0-9_]", "-", name.lower()).strip("-")
    if ("@" in name or len(name.encode()) > 96 or any(unicodedata.category(c) == "Cc" for c in label)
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


@contextmanager
def profile_draft(state: Path, label: str, sessions: bool = False):
    """Authenticate first, publish a complete new profile only on success."""
    if not ordinary(state, directory=True) or state.stat().st_uid != os.getuid() or state.stat().st_mode & 0o077:
        raise ImportFailure("Import failed")
    profiles = state / "profiles"
    profile = new_profile(profiles, label)
    authorize(IMPORT_SESSION if sessions else IMPORT_DATA)
    counts = dict.fromkeys(CATEGORIES, 0)
    with tempfile.TemporaryDirectory(prefix=".import-", dir=state) as temp:
        scratch = Path(temp)
        draft = scratch / "profile"
        data = draft / "data/Default"
        data.mkdir(parents=True, mode=0o700)
        yield profile, scratch, data, counts
        if not any(counts[k] for k in CATEGORIES):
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
                try:
                    os.utime(marker.fileno())
                except OSError:
                    # The profile is already published. Retrying would collide with it.
                    pass


def import_profile(state: Path, source_id: str, label: str, selected: str):
    info, source, email, application, identity = selected_source(source_id)
    kinds = set(selected.split(","))
    if not kinds <= CATEGORIES or not all(info[k] for k in kinds):
        raise ImportFailure("Choose available data")
    with profile_draft(state, label, "cookies" in kinds) as (profile, scratch, data, counts):
        current, folder, hint, _, current_identity = selected_source(source_id)
        if folder != source or identity != current_identity or hint != email or current["name"] != info["name"]:
            raise ImportFailure("Unknown source profile")
        if not all(current[k] for k in kinds):
            raise ImportFailure("Import failed")

        if "emailHint" in kinds:
            with os.fdopen(os.open(scratch / "profile" / "email-hint.txt", os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600),
                           "w", encoding="ascii") as file:
                file.write(hint)
            counts["emailHint"] = 1
        if "history" in kinds:
            try:
                counts["history"] = write_history(source / "History", data / "History", scratch)
            except sqlite3.Error as exc:
                raise ImportFailure(HISTORY_ERROR) from exc
        if kinds & {"bookmarks", "extensions"}:
            roots = read_json(source / "Bookmarks")["roots"] if "bookmarks" in kinds else {}
            extensions = source / "Extensions" if "extensions" in kinds else None
            write_bookmarks(roots, data / "Bookmarks", counts, extensions)
        if "cookies" in kinds:
            counts["cookies"], counts["skipped"] = write_cookies(cookie_database(source), application, data, scratch,
                                                                    identity[2])
    return {**profile, **counts}


MAX_EXPORT_BYTES = 128 * 1024 * 1024
CHROME_EPOCH_US = 11_644_473_600_000_000


def file_stamp(info):
    return info.st_dev, info.st_ino, info.st_size, info.st_mtime_ns, info.st_ctime_ns


class ExportFile:
    """Bind the selected regular file before the prompt. Read only once approved."""

    def __init__(self, filename: str, kind: str):
        self.path = Path(filename).absolute()
        self.error = f"Invalid {kind} file"
        try:
            if not ordinary(self.path):
                raise ImportFailure(self.error)
            info = self.path.stat()
        except OSError as exc:
            raise ImportFailure(self.error) from exc
        if info.st_size > MAX_EXPORT_BYTES:
            raise ImportFailure("File too large")
        self.stamp = file_stamp(info)

    def verify(self):
        try:
            if ordinary(self.path) and file_stamp(self.path.stat()) == self.stamp:
                return
        except OSError:
            pass
        raise ImportFailure("Import file changed")

    def read(self):
        self.verify()
        try:
            flags = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK
            with os.fdopen(os.open(self.path, flags), "rb") as file:
                info = os.fstat(file.fileno())
                if not stat.S_ISREG(info.st_mode) or file_stamp(info) != self.stamp:
                    raise ImportFailure("Import file changed")
                raw = file.read(info.st_size + 1)
                if len(raw) != info.st_size or file_stamp(os.fstat(file.fileno())) != self.stamp:
                    raise ImportFailure("Import file changed")
            return raw.decode("utf-8-sig")
        except (OSError, UnicodeError) as exc:
            raise ImportFailure(self.error) from exc


class BookmarkHTML(HTMLParser):
    """Chrome's Netscape export is a list of links and nested folder lists."""

    def __init__(self):
        super().__init__()
        self.roots = {"bookmark_bar": {"children": []}, "other": {"children": []}}
        self.stack = []
        self.pending = self.roots["other"]["children"]
        self.tag = None
        self.netscape = False

    def handle_decl(self, decl):
        self.netscape = decl.lower() == "doctype netscape-bookmark-file-1"

    def handle_starttag(self, tag, attrs):
        if tag == "dl":
            if self.pending is None or self.tag or len(self.stack) > 64:
                raise ImportFailure("Invalid bookmarks file")
            self.stack.append(self.pending)
            self.pending = None
        elif tag in ("a", "h3"):
            if not self.stack or self.pending is not None or self.tag:
                raise ImportFailure("Invalid bookmarks file")
            self.tag, self.attrs, self.parts = tag, dict(attrs), []
            if tag == "a":
                # Chrome escapes only double quotes in HREF. HTMLParser would
                # otherwise turn literal query flags like &copy into entities.
                href = re.match(r'<a\s+href="([^"]*)"', self.get_starttag_text(), re.IGNORECASE)
                if href:
                    self.attrs["href"] = href[1].replace("&quot;", '"')

    def handle_data(self, data):
        if self.tag:
            self.parts.append(data)

    def handle_endtag(self, tag):
        if tag == "dl":
            if not self.stack or self.pending is not None or self.tag:
                raise ImportFailure("Invalid bookmarks file")
            self.stack.pop()
        elif tag in ("a", "h3"):
            if self.tag != tag:
                raise ImportFailure("Invalid bookmarks file")
            self.tag = None
            title = "".join(self.parts)
            if tag == "a":
                self.stack[-1].append({"type": "url", "url": self.attrs.get("href"), "name": title})
            elif len(self.stack) == 1 and self.attrs.get("personal_toolbar_folder") == "true":
                self.pending = self.roots["bookmark_bar"]["children"]
            else:
                self.pending = []
                self.stack[-1].append({"type": "folder", "name": title, "children": self.pending})

    def parse(self, text):
        try:
            self.feed(text)
            self.close()
        except (AssertionError, ValueError) as exc:
            raise ImportFailure("Invalid bookmarks file") from exc
        if not self.netscape or self.stack or self.pending is not None or self.tag:
            raise ImportFailure("Invalid bookmarks file")
        return self.roots


def takeout_visits(text):
    try:
        entries = json.loads(text)["Browser History"]
        if not isinstance(entries, list):
            raise ImportFailure("Invalid history file")
    except (ValueError, KeyError, TypeError, RecursionError) as exc:
        raise ImportFailure("Invalid history file") from exc
    rows = []
    for entry in entries:
        # Takeout can include a message in place of an encrypted entry.
        if not isinstance(entry, dict) or not isinstance(entry.get("url"), str):
            continue
        when = entry.get("time_usec")
        if isinstance(when, str) and re.fullmatch("[0-9]{1,18}", when):
            when = int(when)
        if type(when) is not int or not 0 < when <= 253_402_300_799_999_999:
            continue
        url = entry["url"]
        rows.append((url, when + CHROME_EPOCH_US))
    rows.sort(key=lambda row: row[0])
    return list(eligible_visits(rows)), len(entries)


def import_files(state: Path, label: str, html: str, history: str):
    if not html and not history:
        raise ImportFailure("Choose at least one file")
    bookmarks = ExportFile(html, "bookmarks") if html else None
    visits = ExportFile(history, "history") if history else None
    with profile_draft(state, label) as (profile, scratch, data, counts):
        counts["skipped"] = 0
        if bookmarks:
            roots = BookmarkHTML().parse(bookmarks.read())
            write_bookmarks(roots, data / "Bookmarks", counts)
        if visits:
            rows, total = takeout_visits(visits.read())
            if rows:
                fresh_history(scratch, data / "History")
                with closing(sqlite3.connect(data / "History")) as dst, dst:
                    counts["history"] = insert_visits(dst, rows)
            counts["skipped"] += total - counts["history"]
        for export in (bookmarks, visits):
            if export:
                export.verify()
    return {**profile, **counts}


# Sign-in sessions. Key retrieval, decryption and filtering follow
# pingdotgg/t3code, apps/desktop/src/preview/BrowserImport/{ChromiumKeys,
# ChromiumCookies,CookieDatabase}.ts 95372bc39c21ea1c35b6787b385f5e38b99dc4f6, MIT.
BROWSER_SECRET = Path(__file__).resolve().with_name("omaspaces-browser-secret")
KEYRING_DENIED = "Keyring access declined. Unlock the keyring and retry."
KEYRING_UNAVAILABLE = "Keyring unavailable. Unlock the login keyring and try again."
COOKIE_ERROR = "Sign-in data unavailable. Close the source browser and retry."
KEY_SALT, KEY_LENGTH, KEY_ITERATIONS = b"saltysalt", 16, 1
FALLBACK_PASSPHRASE = b"peanuts"  # Chromium's documented fallback without a keyring
DOMAIN_BINDING_VERSION = 24  # Chromium 127+ prefixes plaintext with the SHA-256 of the host key
SAMESITE = {0: "None", 1: "Lax", 2: "Strict"}  # DevTools spellings; an unknown value stays unspecified
MAX_COOKIE_STORE, MAX_COOKIE_RECORD = 128 * 1024 * 1024, 16 * 1024
STORE_SECONDS, CALL_SECONDS = 60, 30


def derive_key(passphrase: bytes) -> bytes:
    return hashlib.pbkdf2_hmac("sha1", passphrase, KEY_SALT, KEY_ITERATIONS, KEY_LENGTH)


def trusted_executable(path: Path) -> bool:
    """Installed by this user or by a package, and not writable by anyone else."""
    if not ordinary(path):
        return False
    for item in (path, path.parent):
        info = item.stat()
        if info.st_uid not in (0, os.getuid()) or info.st_mode & 0o022:
            return False
    return os.access(path, os.X_OK)


def keyring_passphrase(application: str) -> bytes | None:
    """The browser's OSCrypt password, or None when the keyring has none.

    The helper's exit codes need no localized messages: 2 means it stores no
    password, 3 that the keyring was locked, denied or cancelled, which
    withholds consent like a declined prompt."""
    if not trusted_executable(BROWSER_SECRET):
        raise ImportFailure("Import failed")
    try:
        result = subprocess.run([BROWSER_SECRET, application], stdin=subprocess.DEVNULL,
                                capture_output=True, timeout=150, check=False)
    except subprocess.TimeoutExpired as exc:
        # Nobody answered the keyring's own unlock prompt.
        raise ImportFailure(KEYRING_DENIED) from exc
    except OSError as exc:
        raise ImportFailure(KEYRING_UNAVAILABLE) from exc
    if result.returncode in (0, 2):
        return result.stdout or None
    raise ImportFailure(KEYRING_DENIED if result.returncode == 3 else KEYRING_UNAVAILABLE)


@functools.cache
def load_libcrypto():
    for name in filter(None, (ctypes.util.find_library("crypto"), "libcrypto.so.3", "libcrypto.so")):
        try:
            return ctypes.CDLL(name)
        except OSError:
            continue
    raise ImportFailure("Import failed")


def aes_128_cbc(key: bytes, data: bytes, *, decrypt: bool = True) -> bytes | None:
    """The OSCrypt primitive. OpenSSL keeps AES out of the Python standard library."""
    lib = load_libcrypto()
    handle = ctypes.c_void_p
    count = ctypes.POINTER(ctypes.c_int)
    init, update, final = (getattr(lib, f"EVP_{'Decrypt' if decrypt else 'Encrypt'}{stage}")
                           for stage in ("Init_ex", "Update", "Final_ex"))
    init.argtypes = [handle, handle, handle, ctypes.c_char_p, ctypes.c_char_p]
    update.argtypes = [handle, handle, count, ctypes.c_char_p, ctypes.c_int]
    final.argtypes = [handle, handle, count]
    init.restype = update.restype = final.restype = ctypes.c_int
    for constructor in (lib.EVP_CIPHER_CTX_new, lib.EVP_aes_128_cbc):
        constructor.argtypes, constructor.restype = [], handle
    lib.EVP_CIPHER_CTX_free.argtypes, lib.EVP_CIPHER_CTX_free.restype = [handle], None
    context = lib.EVP_CIPHER_CTX_new()
    if not context:
        raise ImportFailure("Import failed")
    out, size = ctypes.create_string_buffer(len(data) + 16), ctypes.c_int()
    try:
        # OSCrypt's IV is sixteen spaces, the same for every record.
        ok = init(context, lib.EVP_aes_128_cbc(), None, key, b" " * 16)
        total = 0
        if ok:
            ok = update(context, out, ctypes.byref(size), data, len(data))
            total = size.value
        if ok:
            ok = final(context, ctypes.byref(out, total), ctypes.byref(size))
        return out.raw[:total + size.value] if ok else None
    finally:
        lib.EVP_CIPHER_CTX_free(context)


def decrypt_value(encrypted: bytes, keys: dict, host: str, version: int) -> str | None:
    def plaintext(raw):
        if raw is None:
            return None
        if version >= DOMAIN_BINDING_VERSION:
            if len(raw) < 32 or raw[:32] != hashlib.sha256(host.encode()).digest():
                return None
            raw = raw[32:]
        try:
            return raw.decode("utf-8")
        except UnicodeDecodeError:
            return None

    prefix, payload = encrypted[:3], encrypted[3:]
    if prefix not in (b"v10", b"v11"):
        # Older Chromium stores the value in plain text, without a version prefix.
        return plaintext(encrypted)
    if prefix not in keys:
        return None
    value = plaintext(aes_128_cbc(keys[prefix], payload))
    # Some Linux clients encrypt with an empty passphrase (crbug.com/1195256).
    return value if value is not None else plaintext(aes_128_cbc(keys[b""], payload))


def cookie_stamp(database: Path):
    # immutable=1 prevents SQLite creating sidecar files in the source profile.
    # Refuse a live journal rather than copying a possibly inconsistent store.
    for suffix in ("-wal", "-journal"):
        side = database.with_name(database.name + suffix)
        if side.is_symlink() or (side.exists() and side.stat().st_size):
            raise ImportFailure(COOKIE_ERROR)
    stat = database.stat()
    return stat.st_ino, stat.st_mtime_ns, stat.st_size


def bounded(db, deadline: float):
    # A damaged store must not keep the CPU and disk busy for minutes.
    db.set_progress_handler(lambda: time.monotonic() > deadline, 10_000)


def read_cookies(database: Path | None, application: str, scratch: Path, identity) -> dict:
    keys = {b"v10": derive_key(FALLBACK_PASSPHRASE), b"": derive_key(b"")}
    passphrase = keyring_passphrase(application)
    if passphrase is not None:
        keys[b"v11"] = derive_key(passphrase)
    # The keyring prompt can take a while: this must still be the store the user chose.
    if database is None or not ordinary(database) or (stat := database.stat()).st_size > MAX_COOKIE_STORE:
        raise ImportFailure("Import failed")
    if (stat.st_dev, stat.st_ino) != identity:
        raise ImportFailure("Unknown source profile")
    snapshot = scratch / "cookies"
    try:
        for _ in range(3):
            stamp = cookie_stamp(database)
            with closing(sqlite3.connect(database.as_uri() + "?mode=ro&immutable=1", uri=True)) as source:
                bounded(source, time.monotonic() + STORE_SECONDS)
                source.execute("PRAGMA trusted_schema = OFF")
                # One read statement copies a consistent state, also while the browser runs.
                source.execute("VACUUM INTO ?", (str(snapshot),))
            if cookie_stamp(database) == stamp:
                break
            snapshot.unlink()
        else:
            raise ImportFailure(COOKIE_ERROR)  # The browser kept writing to the store.
        with closing(sqlite3.connect(snapshot.as_uri() + "?mode=ro&immutable=1", uri=True)) as store:
            bounded(store, time.monotonic() + STORE_SECONDS)
            store.execute("PRAGMA trusted_schema = OFF")
            return decrypted_cookies(store, keys)
    except sqlite3.Error as exc:
        raise ImportFailure("Import failed") from exc
    finally:
        snapshot.unlink(missing_ok=True)


def decrypted_cookies(store, keys: dict) -> dict:
    tables = {row[0] for row in store.execute("SELECT name FROM sqlite_schema WHERE type='table'")}
    if "cookies" not in tables:
        # Chromium razes a damaged store to a file with no tables and rebuilds it later.
        return {"cookies": [], "skipped": 0, "protected": False}
    columns = {row[1] for row in store.execute("PRAGMA table_info(cookies)")}
    names = ("host_key", "name", "value", "encrypted_value", "path", "expires_utc", "is_secure",
             "is_httponly", "samesite", "top_frame_site_key", "is_persistent")
    if "meta" not in tables or not set(names[:9]) <= columns:
        raise ImportFailure("Import failed")
    try:
        version = int(store.execute("SELECT value FROM meta WHERE key='version'").fetchone()[0])
    except (IndexError, TypeError, ValueError) as exc:
        raise ImportFailure("Import failed") from exc
    # Stores older than partitioned cookies and session tracking lack the last two columns.
    missing = {"top_frame_site_key": "''", "is_persistent": "1"}
    selected = ", ".join(name if name in columns else f"{missing[name]} AS {name}" for name in names)
    epoch = CHROME_EPOCH_US // 1_000_000
    cookies, skipped, protected, refused = [], 0, False, False
    now = time.time()
    rows = store.execute(f"SELECT {selected} FROM cookies")
    for host, name, plain, encrypted, route, expires, secure, httponly, samesite, partition, persistent in rows:
        plain = plain or ""
        numbers = (expires, secure, httponly, samesite, persistent)
        if (not all(isinstance(field, str) for field in (host, name, route, plain)) or not isinstance(encrypted, bytes)
                or not all(type(field) is int for field in numbers)
                or any(len(field) > MAX_COOKIE_RECORD for field in (host, name, plain, encrypted, route))):
            skipped += 1
        elif partition:
            skipped += 1  # Partitioned cookies have no representation in another profile.
        elif not persistent or expires // 1_000_000 - epoch <= now:
            skipped += 1  # Session cookies end with the source browser; expired ones are gone.
        elif plain and encrypted:
            skipped += 1  # Chromium discards a record that carries both.
        else:
            value = plain if not encrypted else decrypt_value(encrypted, keys, host, version)
            if value is None:
                skipped += 1
                refused |= encrypted[:3] == b"v11"
                continue
            base = host[1:] if host.startswith(".") else host
            authority = f"[{base}]" if ":" in base and not base.startswith("[") else base
            cookies.append({
                "url": f"{'https' if secure else 'http'}://{authority}{route}",
                # Supplying a domain widens a host-only cookie, so leave it out.
                **({"domain": host} if host.startswith(".") else {}),
                "name": name, "value": value, "path": route,
                "secure": bool(secure), "httpOnly": bool(httponly),
                **({"sameSite": SAMESITE[samesite]} if samesite in SAMESITE else {}),
                "expires": expires // 1_000_000 - epoch,
            })
            protected |= encrypted[:3] == b"v11"
    if refused and not cookies:
        raise ImportFailure(KEYRING_UNAVAILABLE)
    return {"cookies": cookies, "skipped": skipped, "protected": protected}


class ChromePipe:
    """DevTools over --remote-debugging-pipe: Chrome reads NUL-terminated JSON
    commands from fd 3 and writes replies to fd 4."""

    def __init__(self, user_dir: Path):
        commands, self.write = os.pipe()
        self.read, replies = os.pipe()
        self.pending = b""
        self.ident = 0

        def wire():
            os.dup2(commands, 3)
            os.dup2(replies, 4)
            # Chrome must notice when this process goes away.
            for fd in {commands, self.write, self.read, replies} - {3, 4}:
                os.close(fd)

        # Chrome keeps crash reports under CHROME_CONFIG_HOME. Leave nothing in
        # the source browser's own configuration directory.
        config = user_dir.parent / "chrome-config"
        config.mkdir(mode=0o700, exist_ok=True)
        try:
            self.process = subprocess.Popen([
                "/usr/bin/google-chrome-stable", "--headless=new", "--remote-debugging-pipe",
                "--disable-background-networking", "--disable-component-update",
                "--no-first-run", "--no-default-browser-check", f"--user-data-dir={user_dir}", "about:blank",
            ], pass_fds=(commands, self.write, self.read, replies, 3, 4), stdin=subprocess.DEVNULL,
                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, preexec_fn=wire,
                env={**os.environ, "CHROME_CONFIG_HOME": str(config)})
        except OSError as exc:
            for fd in (commands, self.write, self.read, replies):
                os.close(fd)
            raise ImportFailure("Import failed") from exc
        os.close(commands)
        os.close(replies)
        os.set_blocking(self.write, False)
        os.set_blocking(self.read, False)

    def __enter__(self):
        return self

    def __exit__(self, *_):
        os.close(self.write)
        os.close(self.read)
        if self.process.poll() is None:
            self.process.kill()
            self.process.wait()

    def waiting(self, readable: bool, deadline: float) -> bool:
        remaining = deadline - time.monotonic()
        readers, writers = ([self.read], []) if readable else ([], [self.write])
        ready = select.select(readers, writers, [], max(remaining, 0))
        return bool(ready[0] if readable else ready[1])

    def send(self, data: bytes, deadline: float):
        # A blocking write would never reach its own timeout if Chrome stopped reading.
        view = memoryview(data)
        while view:
            if not self.waiting(False, deadline):
                raise ImportFailure("Import failed")  # Chrome stalled.
            try:
                view = view[os.write(self.write, view):]
            except BlockingIOError:
                pass

    def receive(self, deadline: float) -> bytes:
        if not self.waiting(True, deadline):
            raise ImportFailure("Import failed")  # Chrome stalled.
        try:
            chunk = os.read(self.read, 65536)
        except BlockingIOError:
            return b""
        if not chunk:
            raise ImportFailure("Import failed")  # Chrome exited.
        return chunk

    def call(self, method: str, params: dict | None = None, session: str | None = None, *, optional: bool = False):
        """One DevTools request under a single deadline. With `optional` a
        rejected cookie yields None; a dead or stalled Chrome always fails."""
        self.ident += 1
        request = {"id": self.ident, "method": method}
        if params is not None:
            request["params"] = params
        if session:
            request["sessionId"] = session
        deadline = time.monotonic() + CALL_SECONDS
        self.send(json.dumps(request).encode() + b"\0", deadline)
        while True:
            while b"\0" not in self.pending:
                self.pending += self.receive(deadline)
            raw, self.pending = self.pending.split(b"\0", 1)
            reply = json.loads(raw)
            if reply.get("id") == self.ident:
                if "error" in reply:
                    if optional:
                        return None
                    raise ImportFailure("Import failed")
                return reply.get("result", {})

    def page(self) -> str:
        target = self.call("Target.createTarget", {"url": "about:blank"})["targetId"]
        return self.call("Target.attachToTarget", {"targetId": target, "flatten": True})["sessionId"]

    def close(self):
        self.call("Browser.close")
        if self.process.wait(timeout=30) != 0:
            raise ImportFailure("Import failed")


def write_cookies(database: Path | None, application: str, data: Path, scratch: Path, identity) -> tuple[int, int]:
    """Carry persistent sign-in cookies into the new profile the way T3 Code
    and Ego Lite do: decrypt with the browser's key, then let Chrome store them."""
    read = read_cookies(database, application, scratch, identity)
    cookies, skipped, protected = read["cookies"], read["skipped"], read["protected"]
    if not cookies:
        return 0, skipped
    offered = len(cookies)
    store_dir = scratch / "sessions"
    with ChromePipe(store_dir) as chrome:
        session = chrome.page()
        for start in range(0, offered, 100):
            batch = cookies[start:start + 100]
            if chrome.call("Storage.setCookies", {"cookies": batch}, session, optional=True) is None:
                # DevTools validates a whole batch at once, so one bad record
                # would take its neighbours down. Offer the batch one by one.
                for cookie in batch:
                    chrome.call("Storage.setCookies", {"cookies": [cookie]}, session, optional=True)
        chrome.close()
    cookies.clear()
    # Chrome encrypted the store with the key it uses for every OmaSpaces profile.
    # Keep the jar where this Chrome put it: under Network/ while the network service is sandboxed.
    for relative in ("Default/Network/Cookies", "Default/Cookies"):
        jar = store_dir / relative
        journal = jar.with_name(jar.name + "-journal")
        if ordinary(jar):
            if journal.is_symlink() or (journal.exists() and journal.stat().st_size):
                raise ImportFailure("Import failed")
            try:
                with closing(sqlite3.connect(jar.as_uri() + "?mode=ro&immutable=1", uri=True)) as store:
                    stored, weak, plain = store.execute(
                        "SELECT COUNT(*), SUM(substr(encrypted_value, 1, 3) = x'763130'), SUM(encrypted_value = '') "
                        "FROM cookies").fetchone()
            except sqlite3.Error as exc:
                raise ImportFailure("Import failed") from exc
            # Chrome that cannot reach the keyring falls back to its public v10 key.
            # Never publish keyring-protected sessions behind the weaker key.
            if plain or (protected and weak):
                raise ImportFailure("Import failed")
            target = data.parent / relative
            target.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
            jar.rename(target)
            return stored, skipped + offered - stored
    return 0, skipped + offered

def main(args):
    os.umask(0o077)
    try:
        if len(args) == 2 and args[1] == "import-sources":
            output = [meta for meta, *_ in sources()]
        elif len(args) == 5 and args[1] == "import-profile":
            output = import_profile(Path(args[0]), *args[2:])
        elif len(args) == 5 and args[1] == "import-files":
            output = import_files(Path(args[0]), *args[2:])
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
