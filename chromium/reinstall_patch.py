"""Add confirmed store installs to the Linux startup path."""
from pathlib import Path
from profile_settings import insert


def apply_reinstall(chrome):
    apps = chrome / "browser/apps/platform_apps"
    insert(apps / "install_chrome_app.h", "// Initiates the UI flow for installing a Chrome app.",
           """void PromptOmaExtensions(const std::string& selection,
                         BrowserWindowInterface* browser);""", "restore declaration")
    impl = apps / "install_chrome_app.cc"
    insert(impl, '#include "base/command_line.h"', """#include <utility>
#include <vector>

#include "base/functional/bind.h"
#include "base/logging.h"
#include "base/memory/weak_ptr.h"
#include "base/strings/string_split.h"
""", "restore includes")
    insert(impl, "}  // namespace install_chrome_app",
           Path(__file__).with_name("reinstall.cc.inc").read_text(), "restore queue")
    insert(chrome / "browser/ui/startup/startup_browser_creator_impl.cc",
           "  if (command_line_->HasSwitch(switches::kInstallChromeApp)) {",
           """  if (browser->GetProfile() == profile_ && !profile_->IsOffTheRecord() &&
      command_line_->HasSwitch("omaspaces-install-extensions")) {
    install_chrome_app::PromptOmaExtensions(
        command_line_->GetSwitchValueASCII("omaspaces-install-extensions"),
        browser);
  }""", "restore startup")
