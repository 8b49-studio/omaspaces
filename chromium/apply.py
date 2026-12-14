"""Apply the Linux browser identity to an extracted Chromium source tree."""
from pathlib import Path
import sys
from profile_settings import apply_settings
from reinstall_patch import apply_reinstall


def replace(path, before, after, count=1):
    text = path.read_text()
    if text.count(after) == count and before not in text:
        return
    if text.count(before) != count:
        raise ValueError(f"Unexpected upstream context in {path}: {before!r}")
    path.write_text(text.replace(before, after))


def apply(root):
    chrome = root / "chrome"
    apply_settings(chrome)
    apply_reinstall(chrome)
    replace(root / "base/version_info/nix/version_extra_utils.cc",
            'return "chromium-browser.desktop";', 'return "omaspaces-chromium.desktop";')
    replace(chrome / "browser/ui/startup/startup_browser_creator_impl.cc",
            "  profile_ = profile;\n\n#if BUILDFLAG(IS_WIN)", """  profile_ = profile;
  const auto oma_layout =
      command_line_->GetSwitchValueASCII("omaspaces-tabs");
  if (oma_layout == "vertical" || oma_layout == "compact" ||
      oma_layout == "horizontal") {
    profile_->GetPrefs()->SetBoolean(prefs::kVerticalTabsEnabled,
                                     oma_layout != "horizontal");
    if (oma_layout != "horizontal") {
      profile_->GetPrefs()->SetBoolean(prefs::kVerticalTabsCollapsedState,
                                       oma_layout == "compact");
    }
    if (oma_layout == "compact") {
      profile_->GetPrefs()->SetBoolean(prefs::kVerticalTabsExpandOnHoverEnabled,
                                       true);
    }
  }

#if BUILDFLAG(IS_WIN)""")
    mixer = chrome / "browser/ui/color/chrome_color_mixers.cc"
    text = mixer.read_text()
    start = "// Begin OmaSpaces palette"
    end = "// End OmaSpaces palette"
    if start not in text:
        text = text.replace('#include <memory>', """#include <array>
#include <memory>
#include <string>
#include "base/command_line.h"
#include "base/strings/string_number_conversions.h"
#include "chrome/browser/ui/color/chrome_color_id.h"
#include "ui/color/color_id.h"
#include "ui/color/color_mixer.h"
#include "ui/color/color_recipe.h"
#include "ui/color/color_provider.h" """.rstrip())
        anchor = "  AddNativeChromeColorMixer(provider, key);"
        if text.count(anchor) != 1:
            raise ValueError("Missing color mixer insertion point")
        text = text.replace(anchor, f"{anchor}\n{start}\n{end}")
    before, rest = text.split(start)
    _, after = rest.split(end)
    body = Path(__file__).with_name("palette.inc").read_text()
    updated = f"{before}{start}\n{body}{end}{after}"
    if updated != mixer.read_text():
        mixer.write_text(updated)
    branding = chrome / "app/theme/chromium/BRANDING"
    for field in ("FULLNAME", "SHORTNAME", "INSTALLER_FULLNAME", "INSTALLER_SHORTNAME"):
        replace(branding, f"PRODUCT_{field}=Chromium", f"PRODUCT_{field}=OmaSpaces")
    replace(chrome / "app/chromium_strings.grd", "\n            Chromium\n",
            "\n            OmaSpaces\n", 2)
    replace(chrome / "app/chromium_strings.grd", "</ex></ph> - Chromium\n",
            "</ex></ph> - OmaSpaces\n", 2)
    replace(chrome / "common/chrome_paths_linux.cc",
            'data_dir_basename = "chromium";', 'data_dir_basename = "omaspaces-chromium";')
    replace(chrome / "browser/shell_integration_linux.cc",
            'return "chromium-browser";', 'return "omaspaces-chromium";')


if __name__ == "__main__":
    apply(Path(sys.argv[1]))
