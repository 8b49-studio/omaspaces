"""Write a stable inventory for the locked Linux build, including build tools."""

import json
from pathlib import Path
import subprocess

metadata = subprocess.check_output([
    "cargo", "metadata", "--locked", "--offline", "--format-version", "1",
    "--filter-platform", "x86_64-unknown-linux-gnu",
])
print("""OmaSpaces uses the Arch cef package (158.0.7).
CEF and Chromium license texts are installed by that package in
/usr/share/licenses/cef/LICENSE-CEF and /usr/share/licenses/cef/LICENSE-CHROMIUM.
Node.js is optional and installed separately.

Rust dependencies and their declared licenses follow.
This inventory includes build dependencies and available license files.
""")
for crate in sorted(json.loads(metadata)["packages"], key=lambda p: p["id"]):
    if crate["source"] is None:
        continue
    root = Path(crate["manifest_path"]).parent
    print(crate["name"], crate["version"], crate["license"] or crate["license_file"])
    print(crate["repository"] or f'https://crates.io/crates/{crate["name"]}')
    for path in sorted(root.iterdir()):
        if path.is_file() and path.name.upper().startswith(("LICENSE", "COPYING", "NOTICE")):
            print(path.name)
            print(path.read_text(encoding="utf-8", errors="replace"))
    print()
