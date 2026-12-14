use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Palette {
    pub bg: u32,
    pub top: u32,
    pub panel: u32,
    pub fg: u32,
    pub accent: u32,
    pub ink: u32,
    pub highlight: u32,
    pub sun: u32,
}

fn path() -> PathBuf {
    env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap()).join(".local/state"))
        .join("omarchy/current/theme/colors.toml")
}

impl Palette {
    fn parse(source: &str) -> Self {
        let mut values = BTreeMap::new();
        for line in source.lines() {
            if let Some((key, value)) = line.split_once('=')
                && let Some(hex) = value
                    .trim()
                    .trim_start_matches(['"', '\''])
                    .strip_prefix('#')
                && let Some(digits) = hex.get(..6)
                && let Ok(rgb) = u32::from_str_radix(digits, 16)
            {
                values.insert(key.trim(), rgb | 0xff000000);
            }
        }
        let color = |k, default| values.get(k).copied().unwrap_or(default);
        let bg = color("background", 0xff111c18);
        let fg = color("foreground", 0xffc1c497);
        let accent = color("accent", 0xff509475);
        let lightness =
            ((accent >> 16) & 255) * 299 + ((accent >> 8) & 255) * 587 + (accent & 255) * 114;
        Self {
            bg,
            top: color("darker_background", bg),
            panel: color("lighter_background", color("selection", 0xff23372b)),
            fg,
            accent,
            ink: if lightness > 122000 {
                0xff09100e
            } else {
                0xffffffff
            },
            highlight: color("bright_cyan", fg),
            sun: color("bright_foreground", fg),
        }
    }

    pub fn current() -> Self {
        Self::parse(&fs::read_to_string(path()).unwrap_or_default())
    }

    pub fn colors(self) -> String {
        json!(
            [
                self.bg,
                self.panel,
                self.fg,
                self.accent,
                self.highlight,
                self.sun
            ]
            .map(|c| format!("#{:06x}", c & 0xffffff))
        )
        .to_string()
    }
    pub fn apply(self, win: &Window) {
        for (id, c) in [
            (ColorId::COLOR_TEXTFIELD_BACKGROUND, self.bg),
            (ColorId::COLOR_TEXTFIELD_FOREGROUND, self.fg),
            (ColorId::COLOR_TEXTFIELD_FOREGROUND_PLACEHOLDER, self.fg),
            (ColorId::COLOR_TEXTFIELD_SELECTION_BACKGROUND, self.accent),
            (ColorId::COLOR_TEXTFIELD_SELECTION_FOREGROUND, self.ink),
            (ColorId::COLOR_FOCUSABLE_BORDER_FOCUSED, self.accent),
            (ColorId::COLOR_FOCUSABLE_BORDER_UNFOCUSED, self.accent),
        ] {
            win.set_theme_color(id.get_raw() as i32, c)
        }
        win.theme_changed();
        win.set_background_color(self.bg);
    }
}

pub fn watch(initial: Palette) {
    thread::spawn(move || {
        let mut previous = initial;
        loop {
            thread::sleep(Duration::from_secs(2));
            if let Ok(data) = fs::read_to_string(path())
                && data.contains("background")
                && data.contains("foreground")
            {
                let next = Palette::parse(&data);
                if previous != next {
                    previous = next;
                    later(move |app| app.retheme(next));
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_light_and_partial_palettes() {
        let p = Palette::parse(
            "background = \"#eff1f5\"\naccent = '#ffefaa' # comment\nforeground = \"#4c4f69\"",
        );
        assert_eq!((p.bg, p.ink, p.fg), (0xffeff1f5, 0xff09100e, 0xff4c4f69));
        assert_eq!(Palette::parse("accent = \"bad\""), Palette::parse(""));
    }
}
