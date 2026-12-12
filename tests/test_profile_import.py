"""Synthetic profiles only. Set OMASPACES_TEST_CHROME_RENDER=1 for rendered-page checks."""

import contextlib
import io
import json
import os
import runpy
import sqlite3
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest.mock import patch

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
        out, err = io.StringIO(), io.StringIO()
        with patch.dict(IMPORT.__globals__, authorize=authorize), \
                contextlib.redirect_stderr(err), contextlib.redirect_stdout(out):
            rc = IMPORT([str(self.state), "import-profile", source, label, kinds])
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
                                  "history": 0, "emailHint": 0})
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

        bookmarks = page_text("bookmarks")
        self.assertIn("ExampleBookmark", bookmarks)
        self.assertIn("Chrome Web Store", bookmarks)
        self.assertIn("example.org", page_text("history"))


if __name__ == "__main__":
    unittest.main()
