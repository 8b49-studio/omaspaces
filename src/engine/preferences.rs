use super::*;

pub const ENGINES: [(&str, &str); 3] = [
    ("DuckDuckGo", "https://duckduckgo.com/?q="),
    ("Google", "https://www.google.com/search?q="),
    ("Bing", "https://www.bing.com/search?q="),
];

#[derive(Default, Clone)]
pub struct Preferences {
    pub vertical: bool,
    pub engine: usize,
    pub startup: Option<String>,
}
impl Preferences {
    pub fn load() -> Self {
        let value: Value = fs::read(root().join("preferences.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            vertical: value["vertical"].as_bool().unwrap_or(false),
            engine: ENGINES
                .iter()
                .position(|(name, _)| value["search"] == *name)
                .unwrap_or(0),
            startup: value["startup"]
                .as_str()
                .filter(|url| web_url(url))
                .map(str::to_owned),
        }
    }
    pub fn save(&self) -> std::io::Result<()> {
        let tmp = root().join("preferences.new");
        let value = json!({"vertical":self.vertical,"search":ENGINES[self.engine].0,"startup":self.startup});
        fs::write(&tmp, value.to_string())?;
        fs::rename(tmp, root().join("preferences.json"))
    }
}
pub fn web_url(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}
