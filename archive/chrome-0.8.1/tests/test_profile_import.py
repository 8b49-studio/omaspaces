"""Synthetic profiles only. Set OMASPACES_TEST_CHROME_RENDER=1 for rendered-page checks."""

import contextlib
import fcntl
import hashlib
import io
import json
import os
import re
import runpy
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

SCRIPT = Path(__file__).absolute().parents[1] / "profile-import.py"
MODULE = runpy.run_path(str(SCRIPT))
IMPORT = MODULE["main"]
FAILURE = MODULE["ImportFailure"]
CHROME = Path("/usr/bin/google-chrome-stable")


def bookmark(url):
    return {"type": "url", "url": url, "name": "Zakładka", "meta_info": {"skip": "discard me"}}


class ImportTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        home = Path(temp.name)
        config = home / "config"
        env = patch.dict(os.environ, HOME=str(home), XDG_CONFIG_HOME=str(config), CHROME_CONFIG_HOME="")
        env.start()
        self.addCleanup(env.stop)
        self.state = home / "state"
        self.state.mkdir(mode=0o700)
        self.profiles = self.state / "profiles"
        self.source = config / "google-chrome/Default"
        self.source.mkdir(parents=True)
        self.metadata({"Default": {"name": "Test", "other": "discard me"}})
        self.children = [bookmark("https://example.org/doc")]
        self.save_bookmarks()
        self.assertFalse(self.profiles.exists())

    def metadata(self, profiles):
        (self.source.parent / "Local State").write_text(json.dumps({"profile": {"info_cache": profiles}}))

    def save_bookmarks(self):
        (self.source / "Bookmarks").write_text(json.dumps(
            {"roots": {"bookmark_bar": {"children": self.children}}, "sync_metadata": "discard me"}))

    def run_import(self, kinds="bookmarks", source="chrome:Default", label="Próba", error=None,
                   authorize=lambda: None):
        return self.call_import(["import-profile", source, label, kinds], error, authorize)

    def run_files(self, html="", history="", label="Pliki", error=None, authorize=lambda: None):
        return self.call_import(["import-files", label, str(html), str(history)], error, authorize)

    def call_import(self, args, error, authorize):
        self.actions = []

        def consent(action=None):
            self.actions.append(action)
            return authorize()

        out, err = io.StringIO(), io.StringIO()
        with patch.dict(IMPORT.__globals__, authorize=consent), \
                contextlib.redirect_stderr(err), contextlib.redirect_stdout(out):
            rc = IMPORT([str(self.state), *args])
        if error is not None:
            self.assertEqual(rc, 1)
            self.assertEqual(err.getvalue().strip(), error)
            self.assertEqual(out.getvalue(), "")
            return
        self.assertEqual(err.getvalue(), "")
        self.assertEqual(rc, 0)
        return json.loads(out.getvalue())

    def inventory(self):
        completed = subprocess.run([sys.executable, "-I", str(SCRIPT), str(self.state), "import-sources"],
                                   check=True, capture_output=True, text=True)
        self.assertEqual(completed.stderr, "")
        self.assertNotIn("@", completed.stdout)
        return json.loads(completed.stdout)

    def test_inventory_is_read_only_skips_links_and_redacts_email_names(self):
        self.metadata({"Default": {"name": "person@example.org"}, "../unsafe": {}, "Profile 1": {}})
        (self.source.parent / "Profile 1").symlink_to(self.source)
        (self.source / "History").symlink_to(self.source / "Bookmarks")
        self.assertEqual(self.inventory(), [{
            "id": "chrome:Default", "name": "Default", "browser": "Google Chrome",
            "bookmarks": True, "history": False, "extensions": False, "emailHint": False,
            "cookies": False,
        }])
        self.assertFalse(self.profiles.exists())

    def test_linux_sources_merge_catalog_and_directories_without_duplicates(self):
        config = self.source.parent.parent
        chrome = self.state.parent / "chrome"
        chrome.mkdir()
        self.metadata({"Default": {"name": " Home "}, "Profile 9": {"name": "Missing"}})
        for folder in ("Profile 2", "Guest Profile", "Profile -1"):
            (self.source.parent / folder).mkdir()
            (self.source.parent / folder / "Bookmarks").write_text("{}")
        self.source.parent.rename(chrome / "google-chrome")
        (config / "google-chrome/Default").mkdir(parents=True)
        (config / "google-chrome/Default/Bookmarks").write_text("{}")
        (chrome / "chromium/Default").mkdir(parents=True)
        (chrome / "chromium/Local State").write_text("invalid")
        (chrome / "chromium/Default/History").touch()
        for browser in ("BraveSoftware/Brave-Browser", "microsoft-edge", "opera", "vivaldi", "net.imput.helium"):
            (config / browser / "Default").mkdir(parents=True)
            (config / browser / "Default/Bookmarks").write_text("{}")
        with patch.dict(os.environ, CHROME_CONFIG_HOME=str(chrome)):
            self.assertCountEqual([(s["id"], s["name"]) for s in self.inventory()], [
                ("chrome:Default", "Home"), ("chrome:Profile 2", "Profile 2"),
                ("chromium:Default", "Default"), ("brave:Default", "Default"),
                ("edge:Default", "Default"), ("opera:Default", "Default"),
                ("vivaldi:Default", "Default"), ("helium:Default", "Default"),
            ])

    def test_relative_config_roots_are_ignored(self):
        self.source.parent.parent.rename(self.state.parent / ".config")
        with patch.dict(os.environ, XDG_CONFIG_HOME="rel", CHROME_CONFIG_HOME="rel"):
            self.assertEqual([s["id"] for s in self.inventory()], ["chrome:Default"])

    def test_email_hint_alone_is_private_and_needs_approval(self):
        (self.source / "Bookmarks").unlink()
        email = "test+home@example.org"
        self.metadata({"Default": {"name": email, "user_name": email, "other": "ignored"}})
        row, = self.inventory()
        self.assertEqual(row["name"], "Default")
        self.assertIs(row["emailHint"], True)

        def decline():
            raise FAILURE("Authorization declined")

        self.run_import("emailHint", authorize=decline, error="Authorization declined")
        self.assertFalse(self.profiles.exists())
        self.run_import("emailHint", label=email, error="Invalid profile name")
        result = self.run_import("emailHint")
        self.assertEqual(result["emailHint"], 1)
        self.assertNotIn("@", json.dumps(result))
        directory = self.profiles / result["id"]
        self.assertNotIn("@", (directory / "meta.json").read_text())
        hint = directory / "email-hint.txt"
        self.assertTrue(hint.is_file() and not hint.is_symlink())
        self.assertEqual(hint.stat().st_mode & 0o777, 0o600)
        self.assertEqual(hint.read_bytes(), email.encode())

    def test_email_hint_is_opt_in_and_only_uses_user_name(self):
        self.metadata({"Default": {"user_name": "person@example.org"}})
        result = self.run_import()
        self.assertEqual(result["emailHint"], 0)
        self.assertFalse((self.profiles / result["id"] / "email-hint.txt").exists())
        for invalid in ("", "user", "bad@localhost", "a..b@example.org", "user@.org", "a@a@b.org", "a@b.org\n",
                        "A B@example.org", "a@b.com?x", "a@-example.org", "a" * 65 + "@example.org", 23, {}):
            with self.subTest(value=invalid):
                self.metadata({"Default": {"name": "person@example.org", "email": "person@example.org",
                                           "user_name": invalid}})
                self.assertIs(self.inventory()[0]["emailHint"], False)
                self.run_import("emailHint", label="Other", error="Choose available data")

    def test_email_hint_rechecks_source_identity_after_confirmation(self):
        self.metadata({"Default": {"user_name": "first@example.org"}})

        def changed():
            self.metadata({"Default": {"user_name": "second@example.org"}})

        self.run_import("emailHint", authorize=changed, error="Unknown source profile")

        def replaced():
            self.source.rename(self.state / "old")
            self.source.mkdir()
            self.save_bookmarks()

        self.run_import("bookmarks,emailHint", authorize=replaced, error="Unknown source profile")
        self.assertFalse(self.profiles.exists())

    def test_rebuilds_public_links_only(self):
        self.children.append({"type": "folder", "name": "Podfolder", "children": [
            bookmark("http://example.org/a"), bookmark("javascript:alert(1)"),
            bookmark("file:///private"), bookmark("https://u:p@example.org/"),
            bookmark("https://example.org/signin"), bookmark("https://example.org/?%74oken=private"),
            bookmark("https://example.org/#access_token=x"), bookmark("https://example.org:invalid"),
        ]})
        self.save_bookmarks()
        original = (self.source / "Bookmarks").read_bytes()
        extension = self.source / "Extensions" / ("a" * 32)
        extension.mkdir(parents=True)
        (extension / "script.js").write_text("discard me")
        (extension.parent / ("b" * 32)).symlink_to(extension)
        (extension.parent / ("z" * 32)).mkdir()
        (self.source / "unrelated").write_text("discard me")
        result = self.run_import("bookmarks,extensions")
        self.assertEqual(result, {"id": "pr-ba", "name": "Próba", "bookmarks": 2, "extensions": 1,
                                  "history": 0, "emailHint": 0, "cookies": 0})
        folder = self.profiles / result["id"]
        self.assertEqual(json.loads((folder / "meta.json").read_text()), {"id": "pr-ba", "name": "Próba"})
        for item in folder.rglob("*"):
            self.assertEqual(item.stat().st_mode & 0o077, 0)
        self.assertEqual({p.name for p in folder.rglob("*") if p.is_file()}, {"Bookmarks", "meta.json"})
        text = (folder / "data/Default/Bookmarks").read_text()
        self.assertNotIn("discard me", text)
        self.assertNotIn("private", text)
        links = json.loads(text)["roots"]["bookmark_bar"]["children"]
        self.assertEqual(links[0]["url"], "https://example.org/doc")
        self.assertEqual(links[1]["children"][0]["url"], "http://example.org/a")
        self.assertEqual(links[2]["children"][0]["url"], "https://chromewebstore.google.com/detail/" + extension.name)
        self.assertEqual((self.source / "Bookmarks").read_bytes(), original)
        self.assertTrue((self.state / "desktop.changed").exists())

    def test_extension_names_use_package_labels_or_id_and_store_urls_only(self):
        def package(letter, version, name, locale="en"):
            directory = self.source / "Extensions" / (letter * 32) / version
            directory.mkdir(parents=True)
            (directory / "manifest.json").write_text(json.dumps({
                "name": name, "default_locale": locale, "homepage_url": "https://example.net/discard"
            }))
            return directory

        package("a", "1.9_0", "Older")
        package("a", "1.10_0", "Reader")
        version = package("b", "2.0_0", "__MSG_title__", "en_US")
        messages = version / "_locales/en_US/messages.json"
        messages.parent.mkdir(parents=True)
        messages.write_text(json.dumps({"Title": {"message": "Notes"}}))
        package("c", "1_0", "__MSG_title__", "../../other")
        broken = package("d", "1_0", "Gone") / "manifest.json"
        broken.unlink()
        broken.symlink_to(version / "manifest.json")
        result = self.run_import("extensions")
        content = (self.profiles / result["id"] / "data/Default/Bookmarks").read_text()
        self.assertNotIn("discard", content)
        links = json.loads(content)["roots"]["bookmark_bar"]["children"][0]["children"]
        self.assertEqual({x["url"].split("/")[-1]: x["name"] for x in links},
                         {"a"*32: "Reader", "b"*32: "Notes", "c"*32: "c"*32, "d"*32: "d"*32})

    def test_requires_confirmation_before_reading_contents(self):
        (self.source / "Bookmarks").write_text("invalid and private")

        def decline():
            raise FAILURE("Authorization declined")

        self.run_import(authorize=decline, error="Authorization declined")
        self.run_import(error="Import failed")
        self.assertFalse(self.profiles.exists())
        self.assertEqual(list(self.state.iterdir()), [])

    def test_authentication_outcomes_without_prompting(self):
        with patch.object(subprocess, "run") as check:
            check.return_value.returncode = 0
            MODULE["authorize"]()
            command = check.call_args.args[0]
            self.assertEqual(command[:3], ["/usr/bin/pkcheck", "--action-id", "org.omaspaces.import-data"])
            self.assertIn("--allow-user-interaction", command)
            for code, error in ((1, "declined"), (3, "declined"), (2, "unavailable")):
                check.return_value.returncode = code
                with self.assertRaisesRegex(FAILURE, f"Authorization {error}"):
                    MODULE["authorize"]()
            check.side_effect = subprocess.TimeoutExpired("pkcheck", 1)
            with self.assertRaisesRegex(FAILURE, "Authorization unavailable"):
                MODULE["authorize"]()

    def test_does_not_follow_links_swapped_in_during_confirmation(self):
        def swap():
            saved = self.source / "Bookmarks"
            moved = saved.rename(self.state / "after")
            saved.symlink_to(moved)

        self.run_import(authorize=swap, error="Import failed")
        self.assertFalse(self.profiles.exists())

    def test_extensions_only_never_parse_unselected_bookmarks_or_history(self):
        (self.source / "Bookmarks").write_text("not JSON")
        (self.source / "History").write_bytes(b"not SQLite")
        (self.source / "Extensions" / ("a" * 32)).mkdir(parents=True)
        with patch.object(subprocess, "run") as browser:
            results = self.run_import("extensions")
            browser.assert_not_called()
        self.assertEqual(results["extensions"], 1)
        self.assertEqual(results["bookmarks"], 0)
        self.assertEqual(results["history"], 0)

    def test_invalid_source_category_label_and_symlinks(self):
        self.run_import(source="chrome:../Default", error="Unknown source profile")
        for kinds in ("", "history", "unrelated", "bookmarks,other"):
            self.run_import(kinds, error="Choose available data")
        for name in ("default", ".", "test\n", "_bad", "x" * 33):
            self.run_import(label=name, error="Invalid profile name")
        self.profiles.symlink_to(self.source, target_is_directory=True)
        self.run_import(error="Import failed")
        self.assertFalse((self.source / "pr-ba").exists())

    def test_collision_at_confirmation_and_renamed_profile(self):
        existing = self.profiles / "existing"

        def concurrent_creation():
            existing.mkdir(parents=True)
            (existing / "meta.json").write_text('{"id":"existing","name":"Próba"}')

        self.run_import(authorize=concurrent_creation, error="Profile already exists")
        self.run_import(label="Existing", error="Profile already exists")
        self.assertEqual(list(self.profiles.iterdir()), [existing])
        self.assertEqual(list(self.state.glob(".import-*")), [])

    def test_empty_or_changing_source_leaves_no_profile(self):
        self.children.clear()
        self.save_bookmarks()
        self.run_import(error="Nothing to import")
        (self.source / "History").touch()
        (self.source / "History-wal").write_bytes(b"busy")
        self.run_import("history", error=MODULE["HISTORY_ERROR"])
        self.assertFalse(self.profiles.exists())

    def cookie_jar(self, rows, version=24, legacy=False):
        """A Chromium cookie store holding synthetic values under synthetic keys."""
        aes, derive = MODULE["aes_128_cbc"], MODULE["derive_key"]
        keys = {"v10": (b"v10", derive(b"peanuts")), "v11": (b"v11", derive(b"v11-passphrase")),
                "empty": (b"v11", derive(b"")), "wrong": (b"v11", derive(b"another passphrase"))}

        def sealed(row):
            if row["key"] is None:
                return b""
            prefix, key = keys[row["key"]]
            plain = row["value"].encode()
            if version >= 24:
                plain = hashlib.sha256(row.get("host_hash", row["host"]).encode()).digest() + plain
            return prefix + aes(key, plain, decrypt=False)

        database = self.source / "Cookies"
        database.unlink(missing_ok=True)
        future = int((time.time() + 3600 + MODULE["CHROME_EPOCH_US"] // 1_000_000) * 1_000_000)
        with contextlib.closing(sqlite3.connect(database)) as db, db:
            db.executescript("""
              CREATE TABLE meta(key LONGVARCHAR NOT NULL UNIQUE PRIMARY KEY, value LONGVARCHAR);
              CREATE TABLE cookies(host_key TEXT NOT NULL, name TEXT NOT NULL, value TEXT NOT NULL,
                encrypted_value BLOB NOT NULL, path TEXT NOT NULL, expires_utc INTEGER NOT NULL,
                is_secure INTEGER NOT NULL, is_httponly INTEGER NOT NULL, samesite INTEGER NOT NULL
                %s);
            """ % ("" if legacy else ", top_frame_site_key TEXT NOT NULL, is_persistent INTEGER NOT NULL"))
            db.execute("INSERT INTO meta VALUES('version', ?)", (str(version),))
            for row in rows:
                values = (row["host"], row["name"], "" if row["key"] else row["value"], sealed(row),
                          row.get("path", "/"), row.get("expires", future), int(row.get("secure", True)),
                          int(row.get("httponly", False)), row.get("samesite", 1))
                if not legacy:
                    values += (row.get("partition", ""), int(row.get("persistent", True)))
                db.execute(f"INSERT INTO cookies VALUES({','.join('?' * len(values))})", values)
        self.expires = future // 1_000_000 - MODULE["CHROME_EPOCH_US"] // 1_000_000
        return database

    def read_cookies(self, database, passphrase=b"v11-passphrase", name="chrome", identity=None):
        scratch = self.state.parent / "scratch"
        scratch.mkdir(exist_ok=True)

        def keyring(application):
            self.assertEqual(application, name)
            if isinstance(passphrase, Exception):
                raise passphrase
            return passphrase

        stat = database.stat()
        with patch.dict(IMPORT.__globals__, keyring_passphrase=keyring):
            return MODULE["read_cookies"](database, name, scratch, identity or (stat.st_dev, stat.st_ino))

    def without_session_bus(self):
        # Chrome then stores cookies under its public v10 key, as on a machine without a keyring.
        env = patch.dict(os.environ)
        env.start()
        self.addCleanup(env.stop)
        # A display would let D-Bus find the session bus on its own.
        for name in ("DBUS_SESSION_BUS_ADDRESS", "XDG_RUNTIME_DIR", "DISPLAY", "WAYLAND_DISPLAY"):
            os.environ.pop(name, None)

    def test_cookie_keys_follow_t3_and_skip_records_that_do_not_transfer(self):
        derive = MODULE["derive_key"]
        # The vector from T3 Code's ChromiumKeys.test.ts: whitespace survives intact.
        self.assertEqual(derive(b"linux-secret \t\n").hex(), "95aa769d6a5beca14d5d90ae655db112")
        self.assertEqual(derive(b"peanuts").hex(), "fd621fe5a2b402539dfa147ca9272778")
        aes = MODULE["aes_128_cbc"]
        sealed = aes(derive(b"peanuts"), b"value", decrypt=False)
        self.assertEqual((len(sealed), aes(derive(b"peanuts"), sealed)), (16, b"value"))
        self.assertIsNone(aes(derive(b"other"), sealed))
        self.assertIsNone(aes(derive(b"peanuts"), sealed[:15]))
        self.assertIsNone(MODULE["decrypt_value"](b"v11" + sealed, {b"v10": derive(b"peanuts")}, "a.example", 23))

        jar = self.cookie_jar([
            {"host": "v10.example", "name": "v10", "value": "dziesięć", "key": "v10"},
            {"host": ".v11.example", "name": "v11", "value": "jedenaście", "key": "v11", "path": "/app",
             "samesite": 2, "httponly": True},
            {"host": "empty.example", "name": "empty", "value": "puste hasło", "key": "empty"},
            {"host": "http.example", "name": "insecure", "value": "0", "key": "v11", "secure": False, "samesite": -1},
            {"host": "wrong.example", "name": "wrong", "value": "drop", "key": "v11", "host_hash": "other.example"},
            {"host": "partitioned.example", "name": "partitioned", "value": "drop", "key": "v11",
             "partition": "https://top.example"},
            {"host": "session.example", "name": "session", "value": "drop", "key": "v11", "persistent": False, "expires": 0},
            {"host": "expired.example", "name": "expired", "value": "drop", "key": "v11",
             "expires": int((time.time() - 60 + MODULE["CHROME_EPOCH_US"] // 1_000_000) * 1_000_000)},
            {"host": "wrong-key.example", "name": "wrong-key", "value": "drop", "key": "wrong"},
        ])
        before = jar.read_bytes()
        future = self.expires
        read = self.read_cookies(jar)
        self.assertEqual((read["skipped"], read["protected"]), (5, True))
        # SameSite travels under the DevTools names; an unspecified cookie carries no field.
        self.assertEqual([(c["name"], c["value"], c["url"], c.get("domain"), c.get("sameSite"), c["httpOnly"], c["expires"])
                          for c in read["cookies"]], [
            ("v10", "dziesięć", "https://v10.example/", None, "Lax", False, future),
            ("v11", "jedenaście", "https://v11.example/app", ".v11.example", "Strict", True, future),
            ("empty", "puste hasło", "https://empty.example/", None, "Lax", False, future),
            ("insecure", "0", "http://http.example/", None, None, False, future),
        ])
        self.assertEqual(jar.read_bytes(), before)
        self.assertEqual(sorted(p.name for p in (self.state.parent / "scratch").iterdir()), [])

        # A missing keyring password never blocks the public v10 key.
        without = self.read_cookies(jar, None)
        self.assertEqual(([c["name"] for c in without["cookies"]], without["skipped"], without["protected"]), (["v10"], 8, False))
        only_v11 = self.cookie_jar([{"host": "v11.example", "name": "v11", "value": "x", "key": "v11"}])
        self.assertEqual(self.read_cookies(only_v11)["cookies"][0]["value"], "x")
        # No key at all, or one that decrypts nothing: not "nothing to import".
        for unusable in (None, b"another passphrase"):
            with self.subTest(unusable), self.assertRaisesRegex(FAILURE, re.escape(MODULE["KEYRING_UNAVAILABLE"])):
                self.read_cookies(only_v11, unusable)
        with self.assertRaisesRegex(FAILURE, re.escape(MODULE["KEYRING_DENIED"])):
            self.read_cookies(only_v11, FAILURE(MODULE["KEYRING_DENIED"]))

    def test_cookie_records_chromium_would_discard_are_skipped(self):
        rows = [{"host": f"{name}.example", "name": name, "value": name, "key": "v10"}
                for name in ("fine", "both", "large", "text", "null")]
        jar = self.cookie_jar(rows)
        sealed = b"v10" + MODULE["aes_128_cbc"](MODULE["derive_key"](b"peanuts"), b"too large", decrypt=False)
        with contextlib.closing(sqlite3.connect(jar)) as db, db:
            db.execute("UPDATE cookies SET value = 'both' WHERE name = 'both'")  # Both fields filled.
            db.execute("UPDATE cookies SET encrypted_value = ? WHERE name = 'large'", (sealed + b"x" * 20_000,))
            db.execute("UPDATE cookies SET expires_utc = 'soon' WHERE name = 'text'")
            db.execute("UPDATE cookies SET is_secure = 'yes' WHERE name = 'null'")
        read = self.read_cookies(jar, None)
        self.assertEqual(([c["name"] for c in read["cookies"]], read["skipped"]), (["fine"], 4))

    def test_cookie_store_must_be_untouched_and_the_one_that_was_chosen(self):
        jar = self.cookie_jar([{"host": "v10.example", "name": "v10", "value": "x", "key": "v10"}])
        for name in ("Cookies-journal", "Cookies-wal"):
            # A write in flight could be copied half done.
            (self.source / name).write_text("x")
            with self.subTest(name), self.assertRaisesRegex(FAILURE, re.escape(MODULE["COOKIE_ERROR"])):
                self.read_cookies(jar, None)
            (self.source / name).unlink()
        other = self.state.parent / "other"
        other.write_text("not a cookie store")
        with self.assertRaisesRegex(FAILURE, "^Unknown source profile$"):
            self.read_cookies(jar, None, identity=(other.stat().st_dev, other.stat().st_ino))
        os.truncate(jar, MODULE["MAX_COOKIE_STORE"] + 1)
        with self.assertRaisesRegex(FAILURE, "^Import failed$"):
            self.read_cookies(jar, None)

        spare = self.state.parent / "spare"
        jar.rename(spare)
        jar = self.cookie_jar([{"host": "v10.example", "name": "v10", "value": "replaced", "key": "v10"}])

        def swap():
            spare.replace(jar)

        with patch.dict(IMPORT.__globals__, keyring_passphrase=Mock(return_value=None),
                        ChromePipe=Mock(side_effect=AssertionError("Chrome must not start"))):
            self.run_import("cookies", error="Unknown source profile", authorize=swap)
        self.assertFalse(self.profiles.exists())

    def test_cookie_stores_without_partition_keys_and_plaintext_values(self):
        legacy = self.cookie_jar([
            {"host": "plain.example", "name": "plain", "value": "stary zapis", "key": None},
            {"host": "sealed.example", "name": "sealed", "value": "bez skrótu", "key": "v10"},
        ], version=14, legacy=True)
        read = self.read_cookies(legacy)
        self.assertEqual(([(c["name"], c["value"]) for c in read["cookies"]], read["skipped"], read["protected"]),
                         ([("plain", "stary zapis"), ("sealed", "bez skrótu")], 0, False))
        with contextlib.closing(sqlite3.connect(legacy)) as db, db:
            db.execute("DELETE FROM meta")
        # A store without the schema is a local defect; closing the browser would not help.
        with self.assertRaisesRegex(FAILURE, "^Import failed$"):
            self.read_cookies(legacy)
        with contextlib.closing(sqlite3.connect(legacy)) as db, db:
            db.execute("DROP TABLE cookies")
            db.execute("INSERT INTO meta VALUES('version', '24')")
        self.assertEqual(self.read_cookies(legacy), {"cookies": [], "skipped": 0, "protected": False})
        (self.source / "Network").mkdir()
        with contextlib.closing(sqlite3.connect(self.source / "Network/Cookies")) as db, db:
            db.execute("CREATE TABLE unrelated(x)")
        self.assertEqual(self.read_cookies(self.source / "Network/Cookies"), {"cookies": [], "skipped": 0, "protected": False})

    def test_the_newer_cookie_store_wins_over_a_copy_left_behind(self):
        jar = self.cookie_jar([{"host": "v10.example", "name": "v10", "value": "x", "key": "v10"}])
        (self.source / "Network").mkdir()
        stale = self.source / "Network/Cookies"
        with contextlib.closing(sqlite3.connect(stale)) as db, db:
            db.execute("CREATE TABLE unrelated(x)")
        os.utime(stale, ns=(0, 0))
        self.assertEqual(MODULE["cookie_database"](self.source), jar)
        with patch.dict(IMPORT.__globals__, keyring_passphrase=lambda application: None):
            self.assertEqual(self.run_import("cookies")["cookies"], 1)
        os.utime(jar, ns=(0, 0))
        self.assertEqual(MODULE["cookie_database"](self.source), stale)

    def test_keyring_helper_exit_codes_need_no_message_parsing(self):
        helper = self.state.parent / "helper"
        requested = self.state.parent / "application"

        def script(body):
            helper.write_text(f'#!/bin/sh\nprintf %s "$1" > "{requested}"\n{body}\n')
            helper.chmod(0o700)

        secret = b" key with \t whitespace\n"
        script(f"printf '{secret.decode()}'")
        with patch.dict(IMPORT.__globals__, BROWSER_SECRET=helper):
            self.assertEqual(MODULE["keyring_passphrase"]("brave"), secret)
            self.assertEqual(requested.read_text(), "brave")
            for body in ("exit 0", "exit 2"):  # No stored password, or an empty one.
                script(body)
                with self.subTest(body):
                    self.assertIsNone(MODULE["keyring_passphrase"]("chrome"))
            # A broken helper is not a missing password: protected records must not fail silently.
            for body in ("exit 1", "exit 4", "exit 64", "echo private path >&2; exit 4"):
                script(body)
                with self.subTest(body), self.assertRaisesRegex(FAILURE, re.escape(MODULE["KEYRING_UNAVAILABLE"])):
                    MODULE["keyring_passphrase"]("chrome")
            script("echo locked >&2; exit 3")
            with self.assertRaisesRegex(FAILURE, re.escape(MODULE["KEYRING_DENIED"])):
                MODULE["keyring_passphrase"]("chrome")
            with patch.object(subprocess, "run", side_effect=subprocess.TimeoutExpired("helper", 150)):
                with self.assertRaisesRegex(FAILURE, re.escape(MODULE["KEYRING_DENIED"])):
                    MODULE["keyring_passphrase"]("chrome")
            # Missing, writable by others, or reached through a link: not the installed helper.
            helper.chmod(0o777)
            with self.assertRaisesRegex(FAILURE, "^Import failed$"):
                MODULE["keyring_passphrase"]("chrome")
            helper.unlink()
            helper.symlink_to("/usr/bin/true")
            with self.assertRaisesRegex(FAILURE, "^Import failed$"):
                MODULE["keyring_passphrase"]("chrome")
            helper.unlink()
            with self.assertRaisesRegex(FAILURE, "^Import failed$"):
                MODULE["keyring_passphrase"]("chrome")

    def test_sessions_are_opt_in_and_take_the_administrator_password(self):
        self.run_import("cookies", error="Choose available data")
        self.assertEqual(self.actions, [])
        (self.source / "Cookies").symlink_to(self.source / "Bookmarks")
        self.assertIs(self.inventory()[0]["cookies"], False)
        (self.source / "Cookies").unlink()
        jar = self.cookie_jar([{"host": "v10.example", "name": "v10", "value": "x", "key": "v10"}])
        self.assertIs(self.inventory()[0]["cookies"], True)
        self.run_import("bookmarks")
        self.assertEqual(self.actions, [MODULE["IMPORT_DATA"]])
        with patch.dict(IMPORT.__globals__, keyring_passphrase=Mock(side_effect=FAILURE(MODULE["KEYRING_DENIED"])),
                        ChromePipe=Mock(side_effect=AssertionError("Chrome must not start"))):
            self.run_import("cookies", label="Sesje", error=MODULE["KEYRING_DENIED"])
        self.assertEqual(self.actions, [MODULE["IMPORT_SESSION"]])
        self.assertFalse(self.profiles.joinpath("sesje").exists())
        self.assertEqual(list(self.state.glob(".import-*")), [])
        jar.unlink()

    def pipe(self):
        pipe = object.__new__(MODULE["ChromePipe"])
        pipe.read, pipe.write = os.pipe()
        pipe.pending = b""
        pipe.ident = 0
        self.addCleanup(os.close, pipe.read)
        self.addCleanup(os.close, pipe.write)
        os.set_blocking(pipe.read, False)
        os.set_blocking(pipe.write, False)
        return pipe

    def test_pipe_writes_are_complete_and_never_block_without_a_reader(self):
        pipe = self.pipe()
        started = time.monotonic()
        # The pipe holds 64 KiB and nobody reads the rest.
        with self.assertRaisesRegex(FAILURE, "^Import failed$"):
            pipe.send(b"x" * 200_000, time.monotonic() + 0.3)
        self.assertLess(time.monotonic() - started, 5)
        drained = b""
        while len(drained) < 65536:  # Everything the pipe could hold was written.
            drained += pipe.receive(time.monotonic() + 5)
        self.assertEqual(drained, b"x" * 65536)
        with self.assertRaises(OSError):
            os.read(pipe.read, 65536)
        pipe.send(b"ping\0", time.monotonic() + 5)
        self.assertEqual(pipe.receive(time.monotonic() + 5), b"ping\0")

    @unittest.skipUnless(CHROME.is_file(), "Requires installed Google Chrome")
    def test_pipe_ends_up_on_descriptors_3_and_4_however_they_are_occupied(self):
        null = os.open("/dev/null", os.O_RDONLY)
        self.addCleanup(os.close, null)
        saved = {}
        for fd in (3, 4):
            try:
                saved[fd] = fcntl.fcntl(fd, fcntl.F_DUPFD, 10)
            except OSError:
                pass
            os.dup2(null, fd)
        restore = lambda: ([os.close(fd) for fd in (3, 4)]
                           + [os.dup2(copy, fd) or os.close(copy) for fd, copy in saved.items()])
        self.addCleanup(restore)
        with MODULE["ChromePipe"](self.state.parent / "occupied") as chrome:
            self.assertTrue(chrome.call("Browser.getVersion")["product"].count(".") == 3)
            mine = {os.readlink(f"/proc/self/fd/{fd}") for fd in (chrome.read, chrome.write)}
            held, directory = set(), f"/proc/{chrome.process.pid}/fd"
            for fd in os.listdir(directory):
                try:
                    if os.readlink(f"{directory}/{fd}") in mine:
                        held.add(int(fd))
                except OSError:
                    continue
            # Chrome holds its own two ends and neither end that belongs to this process.
            self.assertEqual(held, {3, 4})
            chrome.close()

    @unittest.skipUnless(CHROME.is_file(), "Requires installed Google Chrome")
    def test_sign_in_cookies_are_stored_by_chrome_itself(self):
        self.without_session_bus()
        self.cookie_jar([
            {"host": "v10.example", "name": "v10", "value": "dziesięć", "key": "v10"},
            {"host": ".v10.example", "name": "strict", "value": "ściśle", "key": "v10", "path": "/app",
             "samesite": 2, "httponly": True},
            {"host": "v10.example", "name": "any", "value": "wszędzie", "key": "v10", "samesite": 0},
            {"host": "v10.example", "name": "unset", "value": "bez atrybutu", "key": "v10", "samesite": -1},
            {"host": "session.example", "name": "session", "value": "drop", "key": "v10", "persistent": False, "expires": 0},
        ])

        def listing():
            # The browser's whole configuration directory: no journal and no crash-report files.
            return sorted((str(p.relative_to(self.source.parent)), p.stat().st_mode, p.stat().st_size, p.stat().st_mtime_ns)
                          for p in self.source.parent.rglob("*"))

        before = listing()
        with patch.dict(IMPORT.__globals__, keyring_passphrase=lambda application: None):
            result = self.run_import("cookies")
            self.assertEqual((result["cookies"], result["skipped"]), (4, 1))
            # Not even a journal file appears in the source profile.
            self.assertEqual(listing(), before)
            self.example_history()
            combined = self.run_import("history,cookies", label="Razem")
        self.assertEqual((combined["history"], combined["cookies"]), (2, 4))
        folder = self.profiles / result["id"]
        self.assertEqual({p.name for p in folder.rglob("*") if p.is_file()}, {"Cookies", "meta.json"})
        for item in folder.rglob("*"):
            self.assertEqual(item.stat().st_mode & 0o077, 0)
        stored = next(folder.glob("data/Default/**/Cookies"))
        with contextlib.closing(sqlite3.connect(stored.as_uri() + "?mode=ro&immutable=1", uri=True)) as db:
            rows = db.execute("SELECT name, value, substr(encrypted_value,1,3), is_persistent, samesite, is_secure, "
                              "is_httponly FROM cookies ORDER BY name").fetchall()
        # Chrome re-encrypted every value with the key it uses on this desktop, and kept SameSite.
        self.assertEqual([(n, v, p) for n, v, _, p, *_ in rows], [("any", "", 1), ("strict", "", 1), ("unset", "", 1), ("v10", "", 1)])
        self.assertEqual({prefix for _, _, prefix, *_ in rows}, {b"v10"})
        self.assertEqual([(n, site, secure, httponly) for n, _, _, _, site, secure, httponly in rows],
                         [("any", 0, 1, 0), ("strict", 2, 1, 1), ("unset", -1, 1, 0), ("v10", 1, 1, 0)])
        copy = self.state.parent / "copy"
        shutil.copytree(folder / "data", copy)
        with MODULE["ChromePipe"](copy) as chrome:
            read = sorted((c["name"], c["value"], c["domain"], c["path"]) for c in chrome.call("Storage.getCookies")["cookies"])
            chrome.close()
        self.assertEqual(read, [
            ("any", "wszędzie", "v10.example", "/"), ("strict", "ściśle", ".v10.example", "/app"),
            ("unset", "bez atrybutu", "v10.example", "/"), ("v10", "dziesięć", "v10.example", "/")])
        self.assertEqual(list(self.state.glob(".import-*")), [])

    @unittest.skipUnless(CHROME.is_file(), "Requires installed Google Chrome")
    def test_keyring_protected_sessions_never_move_to_the_public_key(self):
        self.without_session_bus()  # This Chrome cannot reach a keyring and would store under v10.
        self.cookie_jar([{"host": "v11.example", "name": "v11", "value": "x", "key": "v11"}])
        with patch.dict(IMPORT.__globals__, keyring_passphrase=lambda application: b"v11-passphrase"):
            self.run_import("cookies", label="Degradacja", error="Import failed")
        self.assertFalse(self.profiles.exists())
        self.assertEqual(list(self.state.glob(".import-*")), [])

    @unittest.skipUnless(CHROME.is_file(), "Requires installed Google Chrome")
    def test_one_rejected_cookie_does_not_take_the_whole_import_down(self):
        self.without_session_bus()
        self.cookie_jar([
            *({"host": f"s{number}.example", "name": f"c{number:03}", "value": "v", "key": "v10"} for number in range(120)),
            # Chrome refuses a __Host- cookie that names a domain.
            {"host": ".host.example", "name": "__Host-refused", "value": "v", "key": "v10"},
        ])
        with patch.dict(IMPORT.__globals__, keyring_passphrase=lambda application: None):
            combined = self.run_import("bookmarks,cookies", label="Razem")
        self.assertEqual((combined["bookmarks"], combined["cookies"], combined["skipped"]), (1, 120, 1))

    def exports(self):
        html = self.state.parent / "Moje zakładki.html"
        html.write_text("""<!DOCTYPE NETSCAPE-Bookmark-file-1>
<!-- This is an automatically generated file. -->
<META HTTP-EQUIV="Content-Type" CONTENT="text/html; charset=UTF-8">
<TITLE>Bookmarks</TITLE><H1>Bookmarks</H1>
<DL><p>
  <DT><H3 PERSONAL_TOOLBAR_FOLDER="true" ADD_DATE="111">Pasek zakładek</H3>
  <DL><p>
    <DT><A HREF="https://example.net/" ICON="discard me">ExampleBookmark</A>
    <DT><H3>Łódź &amp; Gdańsk</H3>
    <DL><p>
      <DT><A HREF="https://example.net/doc?a=1&b=2">A &amp; B</A>
      <DT><A HREF="javascript:void(0)">discard me</A>
    </DL><p>
  </DL><p>
  <DT><A HREF="https://other.example.org/">Other</A>
  <DT><A HREF="https://example.net/oauth2">discard me</A>
</DL><p>""", encoding="utf-8-sig")
        history = self.state.parent / "BrowserHistory.json"
        now = time.time_ns() // 1000
        history.write_text(json.dumps({"Browser History": [
            {"url": "https://example.org/", "title": "discard me", "time_usec": now},
            {"url": "https://other.example.net/", "time_usec": now-3},
            {"url": "https://example.org/", "time_usec": str(now-7)},
            {"url": "https://example.org/reset", "time_usec": now},
            {"url": "file:///local", "time_usec": now},
            {"url": "https://example.net/", "time_usec": True},
            {"url": "https://example.net/", "time_usec": -1},
            {"url": ["invalid"], "time_usec": now},
            "Some history is encrypted",
        ]}), encoding="utf-8-sig")
        return html, history, now

    def test_bookmark_file_preserves_folders_entities_and_toolbar(self):
        html, _, _ = self.exports()
        before = html.read_bytes()
        with patch.object(subprocess, "run") as chrome:
            result = self.run_files(html)
            chrome.assert_not_called()
        self.assertEqual(result, {"id": "pliki", "name": "Pliki", "bookmarks": 3, "history": 0,
                                  "extensions": 0, "emailHint": 0, "cookies": 0, "skipped": 2})
        data = self.profiles / "pliki/data/Default"
        self.assertEqual(list(data.iterdir()), [data / "Bookmarks"])
        text = (data / "Bookmarks").read_text()
        self.assertNotIn("discard me", text)
        roots = json.loads(text)["roots"]
        self.assertEqual(roots["other"]["children"][0]["name"], "Other")
        direct, folder = roots["bookmark_bar"]["children"]
        self.assertEqual(direct["name"], "ExampleBookmark")
        self.assertEqual(folder["name"], "Łódź & Gdańsk")
        link, = folder["children"]
        self.assertEqual((link["name"], link["url"]), ("A & B", "https://example.net/doc?a=1&b=2"))
        self.assertEqual(html.read_bytes(), before)
        self.run_files(html, error="Profile already exists")

    @unittest.skipUnless(CHROME.is_file(), "Requires installed Google Chrome")
    def test_takeout_file_rebuilds_chrome_visits_in_microseconds(self):
        _, history, now = self.exports()
        before = history.read_bytes()
        result = self.run_files(history=history)
        self.assertEqual((result["history"], result["skipped"]), (3, 6))
        data = self.profiles / result["id"] / "data/Default"
        self.assertFalse((data / "Bookmarks").exists())
        with contextlib.closing(sqlite3.connect(data / "History")) as db:
            self.assertEqual(db.execute("PRAGMA integrity_check").fetchone()[0], "ok")
            self.assertEqual(db.execute("SELECT title,visit_count,last_visit_time FROM urls ORDER BY title").fetchall(),
                             [("example.org", 2, now + 11644473600000000),
                              ("other.example.net", 1, now - 3 + 11644473600000000)])
            self.assertEqual(db.execute("SELECT MIN(visit_time) FROM visits").fetchone()[0],
                             now - 7 + 11644473600000000)
        self.assertEqual(history.read_bytes(), before)

    def test_chrome_export_keeps_raw_query_flags_and_skips_sensitive_links(self):
        html, history, now = self.exports()
        links = ["https://example.net/?a=1&copy&b=2", "https://example.org/?a&not&b"]
        hidden = [f"https://example.net/?{key}=demo" for key in
                  ("apiKey", "accessToken", "authToken", "sessionToken", "refreshToken", "clientSecret")]
        html.write_text("<!DOCTYPE NETSCAPE-Bookmark-file-1><DL>" +
                        "".join(f'<DT><A HREF="{url}" ADD_DATE="123">A &amp; B</A>' for url in links + hidden) +
                        "</DL>")
        history.write_text(json.dumps({"Browser History": [{"url": u, "time_usec": now} for u in hidden]}))
        with patch.object(subprocess, "run") as chrome:
            result = self.run_files(html, history)
            chrome.assert_not_called()
        self.assertEqual((result["bookmarks"], result["history"], result["skipped"]), (2, 0, 12))
        data = self.profiles / result["id"] / "data/Default"
        children = json.loads((data / "Bookmarks").read_text())["roots"]["other"]["children"]
        self.assertEqual([item["url"] for item in children], links)
        self.assertEqual([item["name"] for item in children], ["A & B"] * 2)

    def test_published_profile_survives_notification_failure(self):
        html, _, _ = self.exports()
        with patch.object(os, "utime", side_effect=OSError):
            result = self.run_files(html)
        self.assertTrue((self.profiles / result["id"] / "data/Default/Bookmarks").is_file())

    def test_invalid_export_files_never_create_partial_profiles(self):
        html, history, _ = self.exports()
        self.run_files(error="Choose at least one file")
        self.run_files(html, label="default", error="Invalid profile name")
        for invalid in ("{}", '{"Browser History":{}}', '[1]', 'not JSON', 'PK\x03\x04'):
            history.write_text(invalid)
            self.run_files(html, history, error="Invalid history file")
        for invalid in ("<html>Private</html>", "<DL><A HREF='https://example.org'>page</A></DL>",
                        "<!DOCTYPE NETSCAPE-Bookmark-file-1><DL><A HREF='https://example.org'>page</A>"):
            html.write_text(invalid)
            self.run_files(html, error="Invalid bookmarks file")
        html.write_text("<!DOCTYPE NETSCAPE-Bookmark-file-1><DL><A HREF='file:///local'>bad</A></DL>")
        self.run_files(html, error="Nothing to import")
        self.assertEqual(list(self.state.iterdir()), [])

    def test_manual_file_guards_before_and_after_authorization(self):
        html, history, _ = self.exports()
        symlink = html.with_suffix(".htm")
        symlink.symlink_to(html)
        self.run_files(symlink, error="Invalid bookmarks file")
        with history.open("wb") as file:
            file.truncate(128 * 1024 * 1024 + 1)
        self.run_files(history=history, error="File too large")
        html.write_text("invalid")

        def decline():
            raise FAILURE("Authorization declined")

        self.run_files(html, authorize=decline, error="Authorization declined")
        self.run_files(html, authorize=lambda: html.write_text("replaced"), error="Import file changed")
        self.run_files(html, authorize=lambda: symlink.replace(html), error="Import file changed")
        self.assertEqual(list(self.state.iterdir()), [])

    def example_history(self):
        now = int((time.time() + 11644473600) * 1_000_000)
        source_file = self.source / "History"
        with contextlib.closing(sqlite3.connect(source_file)) as con, con:
            con.executescript("""
              CREATE TABLE urls(id INTEGER PRIMARY KEY, url TEXT, title TEXT, hidden INT);
              CREATE TABLE visits(url INT, visit_time INT, external_referrer_url TEXT);
              CREATE TABLE unrelated_data(x);
              INSERT INTO urls VALUES (1, 'https://example.org/', 'discard me', 0),
                (2, 'https://example.org/oauth2', 'secret', 0), (3, 'https://example.org/hidden', 'other', 1);
            """)
            con.executemany("INSERT INTO visits VALUES(?, ?, 'discard me')",
                            [(1, now - 1), (2, now), (3, now), (1, now)])
        return source_file, now

    @unittest.skipUnless(CHROME.is_file(), "Requires installed Google Chrome")
    def test_history_is_rebuilt_with_chromes_current_schema(self):
        source_file, now = self.example_history()
        before = source_file.read_bytes()
        result = self.run_import("history")
        self.assertEqual(result["history"], 2)
        self.assertEqual(result["bookmarks"], 0)
        data = self.profiles / result["id"] / "data/Default"
        self.assertFalse((data / "Bookmarks").exists())
        with contextlib.closing(sqlite3.connect(data / "History")) as db:
            self.assertEqual(db.execute("PRAGMA integrity_check").fetchone()[0], "ok")
            self.assertEqual(db.execute("SELECT url,title,last_visit_time,visit_count FROM urls").fetchall(),
                             [("https://example.org/", "example.org", now, 2)])
            self.assertEqual(db.execute("SELECT external_referrer_url FROM visits").fetchall(), [(None,), (None,)])
            self.assertFalse(db.execute("SELECT 1 FROM sqlite_schema WHERE name='unrelated_data'").fetchone())
        self.assertEqual(source_file.read_bytes(), before)
        self.assertEqual(list(self.state.glob(".import-*")), [])

    @unittest.skipUnless(os.environ.get("OMASPACES_TEST_CHROME_RENDER") == "1"
                         and CHROME.is_file() and Path("/usr/bin/pdftotext").is_file(),
                         "Requires OMASPACES_TEST_CHROME_RENDER=1, Google Chrome and pdftotext")
    def test_rendered_chrome_pages_show_imported_data(self):
        self.example_history()
        self.children[0]["name"] = "ExampleBookmark"
        self.save_bookmarks()
        (self.source / "Extensions" / ("a" * 32)).mkdir(parents=True)
        result = self.run_import("bookmarks,history,extensions")
        bookmarks, history = self.rendered_pages(result)
        self.assertIn("ExampleBookmark", bookmarks)
        self.assertIn("Chrome Web Store", bookmarks)
        self.assertIn("example.org", history)

    @unittest.skipUnless(os.environ.get("OMASPACES_TEST_CHROME_RENDER") == "1"
                         and CHROME.is_file() and Path("/usr/bin/pdftotext").is_file(),
                         "Requires OMASPACES_TEST_CHROME_RENDER=1, Google Chrome and pdftotext")
    def test_rendered_chrome_pages_show_manual_exports(self):
        html, history, _ = self.exports()
        result = self.run_files(html, history)
        self.assertEqual((result["bookmarks"], result["history"], result["skipped"]), (3, 3, 8))
        bookmarks, visits = self.rendered_pages(result)
        self.assertIn("ExampleBookmark", bookmarks)
        self.assertIn("example.org", visits)

    def rendered_pages(self, result):
        user_dir = self.profiles / result["id"] / "data"
        pdf = self.state / "render.pdf"

        def page_text(page):
            pdf.unlink(missing_ok=True)
            subprocess.run([
                str(CHROME), "--headless=new", "--allow-chrome-scheme-url",
                "--disable-background-networking", "--host-resolver-rules=MAP * ~NOTFOUND",
                "--disable-default-apps", "--disable-component-update", "--no-first-run",
                "--no-default-browser-check", f"--user-data-dir={user_dir}",
                "--virtual-time-budget=5000", f"--print-to-pdf={pdf}", f"chrome://{page}/",
            ], check=True, timeout=20, capture_output=True,
                env={"HOME": str(self.state), "PATH": "/usr/bin", "LANG": "C.UTF-8"})
            return subprocess.check_output(["/usr/bin/pdftotext", str(pdf), "-"], text=True, timeout=5)

        return page_text("bookmarks"), page_text("history")


if __name__ == "__main__":
    unittest.main()
