#!/usr/bin/env python3
"""Build a static site and ZIP from the verified release assets."""
import hashlib
import io
import sys
import tarfile
import tomllib
import zipfile
from pathlib import Path

site = Path(__file__).absolute().parent
repo = site.parent
version = tomllib.loads((repo / "Cargo.toml").read_text())["package"]["version"]
release = Path(sys.argv[1]) if len(sys.argv) > 1 else repo / "dist/local" / version
assets = release / "assets"
archive = f"omaspaces-{version}.tar.gz"
source = (assets / archive).read_bytes()
checksum = f"{hashlib.sha256(source).hexdigest()}  ./{archive}\n"
if checksum not in (assets / "SHA256SUMS").read_text().splitlines(keepends=True):
    sys.exit("Source archive checksum mismatch")

page = (site / "index.html").read_text().replace("@VERSION@", version).replace("@ARCHIVE@", archive)
files = {
    "index.html": page.encode(),
    "SHA256SUMS": checksum.encode(),
    archive: source,
}
for name in ("style.css", "site.js", "lookout.js", "fonts/latin.woff2",
             "fonts/latin-ext.woff2", "fonts/OFL.txt"):
    files[name] = (site / name).read_bytes()

# Keep the screenshots, logo and licensing tied to the download.
with tarfile.open(fileobj=io.BytesIO(source), mode="r:gz") as package:
    manifest = tomllib.load(package.extractfile(f"omaspaces-{version}/Cargo.toml"))
    if manifest["package"]["version"] != version:
        sys.exit("Source archive version mismatch")
    for name, path in {
        "preview.png": "preview.png",
        "overview.png": "overview.png",
        "omaspaces.svg": "panel/share/omaspaces-panel.svg",
        "LICENSE.txt": "LICENSE",
    }.items():
        files[name] = package.extractfile(f"omaspaces-{version}/{path}").read()

output = repo / "dist/site"
output.mkdir(parents=True, exist_ok=True)
unexpected = [path for path in output.rglob("*")
              if path.is_symlink() or (path.is_file() and path.relative_to(output).as_posix() not in files)]
if unexpected:
    sys.exit("Unexpected files in dist/site. Check them before rebuilding:\n" +
             "\n".join(map(str, sorted(unexpected))))

bundle = output.parent / f"omaspaces-site-{version}.zip"
with zipfile.ZipFile(bundle, "w") as website:
    for name, data in files.items():
        dest = output / name
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_bytes(data)
        entry = zipfile.ZipInfo(name)
        entry.external_attr = 0o644 << 16
        website.writestr(entry, data, compress_type=zipfile.ZIP_DEFLATED)
print(output / "index.html")
print(bundle)
