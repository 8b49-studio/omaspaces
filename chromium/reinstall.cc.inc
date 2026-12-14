namespace {

class OmaExtensionInstaller final : public extensions::WebstoreInstallWithPrompt {
 public:
  using WebstoreInstallWithPrompt::WebstoreInstallWithPrompt;

 private:
  ~OmaExtensionInstaller() override = default;

  void OnManifestParsed() override {
    if (manifest().contains(extensions::manifest_keys::kApp) ||
        manifest().contains(extensions::manifest_keys::kTheme) ||
        manifest().contains("export")) {
      CompleteInstall(extensions::webstore_install::NOT_PERMITTED,
                      "Expected a browser extension");
      return;
    }
    ProceedWithInstallPrompt();
  }
};

void PromptNext(base::WeakPtr<BrowserWindowInterface> browser,
                std::vector<std::string> ids,
                size_t index,
                bool success,
                const std::string& error,
                extensions::webstore_install::Result result) {
  if (!success) {
    LOG(WARNING) << "Extension restore paused: " << error;
    return;
  }
  if (!browser || !browser->GetWindow()) {
    return;
  }
  auto* profile = browser->GetProfile();
  auto* registry = extensions::ExtensionRegistry::Get(profile);
  if (!registry) {
    return;
  }
  while (index < ids.size() && registry->GetInstalledExtension(ids[index])) {
    ++index;
  }
  if (index == ids.size()) {
    return;
  }
  const std::string id = ids[index];
  auto* installer = new OmaExtensionInstaller(
      id, profile, browser->GetWindow()->GetNativeWindow(),
      base::BindOnce(&PromptNext, browser, std::move(ids), index + 1));
  installer->BeginInstall();
}

}  // namespace

void PromptOmaExtensions(const std::string& selection,
                         BrowserWindowInterface* browser) {
  auto ids = base::SplitString(selection, ",", base::KEEP_WHITESPACE,
                               base::SPLIT_WANT_ALL);
  for (const auto& id : ids) {
    if (!crx_file::id_util::IdIsValid(id)) {
      return;
    }
  }
  PromptNext(browser->GetWeakPtr(), std::move(ids), 0, true, "",
             extensions::webstore_install::Result{});
}
