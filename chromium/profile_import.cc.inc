namespace {

// Only the named roots created by the Rust launcher have a matching
// destination. A second Chromium profile inside that root is independent.
bool StartOmaExtensionChooser(base::FilePath profile_path) {
  const auto config_env = base::Environment::Create()->GetVar("XDG_CONFIG_HOME");
  const auto config = config_env ? base::FilePath(*config_env)
                                 : base::GetHomeDir().Append(".config");
  const auto root = profile_path.DirName();
  const auto name = root.BaseName().value();
  if (name.empty() || name.size() > 32 ||
      name.find_first_not_of(
          "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-") !=
          std::string::npos ||
      profile_path != config.Append("omaspaces-chromium").Append(name).Append("Default")) {
    return false;
  }
  base::FilePath dir;
  if (!base::PathService::Get(base::DIR_EXE, &dir)) {
    return false;
  }
  const auto helper = dir.Append("choose-profile.py");
  const auto launcher = dir.Append("omaspaces-chromium");
  if (access(helper.value().c_str(), X_OK) || access(launcher.value().c_str(), X_OK)) {
    return false;
  }
  base::CommandLine command(helper);
  command.AppendArgPath(launcher);
  command.AppendArg("--restore");
  command.AppendArg(name);
  auto process = base::LaunchProcess(command, base::LaunchOptions());
  if (!process.IsValid()) {
    return false;
  }
  base::EnsureProcessGetsReaped(std::move(process));
  return true;
}

}  // namespace

void ProfileInfoHandler::HandleOmaImportExtensions(const base::ListValue& args) {
  if (args.size() != 1 || !args[0].is_string()) {
    return;
  }
  AllowJavascript();
  if (!profile_->IsRegularProfile() ||
      !web_ui()->GetWebContents()->GetPrimaryMainFrame()->ConsumeTransientUserActivation()) {
    ResolveJavascriptCallback(args[0], base::Value(false));
    return;
  }
  base::ThreadPool::PostTaskAndReplyWithResult(
      FROM_HERE, {base::MayBlock(), base::TaskPriority::USER_VISIBLE},
      base::BindOnce(&StartOmaExtensionChooser, profile_->GetPath()),
      base::BindOnce(&ProfileInfoHandler::OnOmaChooserStarted,
                     callback_weak_ptr_factory_.GetWeakPtr(), args[0].Clone()));
}

void ProfileInfoHandler::OnOmaChooserStarted(base::Value callback_id, bool started) {
  ResolveJavascriptCallback(callback_id, base::Value(started));
}
