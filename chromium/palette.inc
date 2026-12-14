  // Apply the launcher palette before explicit browser and app themes.
  if (key.contrast_mode == ui::ColorProviderKey::ContrastMode::kNormal &&
      key.forced_colors == ui::ColorProviderKey::ForcedColors::kNone) {
    const std::string colors = base::CommandLine::ForCurrentProcess()
                                   ->GetSwitchValueASCII("omaspaces-palette");
    std::array<unsigned, 5> rgb{};
    bool valid = colors.size() == rgb.size() * 6;
    for (size_t i = 0; valid && i < rgb.size(); ++i) {
      valid = base::HexStringToUInt(std::string_view(colors).substr(i * 6, 6),
                                    &rgb[i]);
      rgb[i] |= 0xff000000u;
    }
    if (valid) {
      const auto [bg, fg, frame, panel, accent] = rgb;
      auto& oma = provider->AddMixer();
      oma[ui::kColorFrameActive] = {frame};
      oma[ui::kColorFrameInactive] = {frame};
      oma[kColorToolbar] = {bg};
      oma[kColorToolbarText] = {fg};
      oma[kColorToolbarButtonIcon] = {fg};
      oma[kColorToolbarButtonIconHovered] = {accent};
      oma[kColorLocationBarBackground] = {panel};
      oma[kColorLocationBarBackgroundHovered] = {panel};
      oma[kColorOmniboxText] = {fg};
      oma[kColorTabBackgroundActiveFrameActive] = {bg};
      oma[kColorTabBackgroundActiveFrameInactive] = {bg};
      oma[kColorTabBackgroundInactiveFrameActive] = {frame};
      oma[kColorTabBackgroundInactiveFrameInactive] = {frame};
      oma[kColorTabForegroundActiveFrameActive] = {fg};
      oma[kColorTabForegroundActiveFrameInactive] = {fg};
      oma[kColorTabForegroundInactiveFrameActive] = {fg};
      oma[kColorTabForegroundInactiveFrameInactive] = {fg};
    }
  }
