//! User settings: a small JSON file in the platform config directory. Anything missing
//! or malformed falls back to the defaults, so a damaged file never blocks startup.

use std::path::{Path, PathBuf};

/// Which appearance to show. `System` follows the operating system and tracks changes
/// while the app runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThemeSetting {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeSetting {
    pub fn as_str(self) -> &'static str {
        match self {
            ThemeSetting::System => "system",
            ThemeSetting::Light => "light",
            ThemeSetting::Dark => "dark",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "system" => Some(ThemeSetting::System),
            "light" => Some(ThemeSetting::Light),
            "dark" => Some(ThemeSetting::Dark),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    pub theme: ThemeSetting,
}

/// The settings file for `os` (as `std::env::consts::OS` names it), with environment
/// values supplied by `lookup`. Returns `None` when the directory cannot be determined.
pub fn settings_path(os: &str, lookup: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let base = match os {
        "windows" => PathBuf::from(lookup("APPDATA")?),
        "macos" => PathBuf::from(lookup("HOME")?).join("Library/Application Support"),
        _ => match lookup("XDG_CONFIG_HOME").filter(|dir| !dir.is_empty()) {
            Some(dir) => PathBuf::from(dir),
            None => PathBuf::from(lookup("HOME")?).join(".config"),
        },
    };
    Some(base.join("netsu").join("desktop.json"))
}

/// The settings file for the running platform.
pub fn current_settings_path() -> Option<PathBuf> {
    settings_path(std::env::consts::OS, |key| std::env::var(key).ok())
}

/// Parses the settings text. Unknown values and invalid JSON give the defaults.
pub fn parse(text: &str) -> Settings {
    let theme = serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|value| value.get("theme")?.as_str().and_then(ThemeSetting::parse))
        .unwrap_or_default();
    Settings { theme }
}

pub fn load(path: &Path) -> Settings {
    std::fs::read_to_string(path)
        .map(|text| parse(&text))
        .unwrap_or_default()
}

/// Writes the file through a temporary sibling, so a crash never leaves it half written.
pub fn save(path: &Path, settings: Settings) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = serde_json::json!({ "theme": settings.theme.as_str() }).to_string();
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, text)?;
    std::fs::rename(&temporary, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |key| {
            pairs
                .iter()
                .find(|(name, _)| *name == key)
                .map(|(_, value)| value.to_string())
        }
    }

    #[test]
    fn theme_names_round_trip() {
        for setting in [
            ThemeSetting::System,
            ThemeSetting::Light,
            ThemeSetting::Dark,
        ] {
            assert_eq!(ThemeSetting::parse(setting.as_str()), Some(setting));
        }
        assert_eq!(ThemeSetting::parse("Dark"), None);
    }

    #[test]
    fn parse_reads_the_theme_and_defaults_everything_else() {
        assert_eq!(parse(r#"{"theme":"dark"}"#).theme, ThemeSetting::Dark);
        assert_eq!(parse(r#"{"theme":"neon"}"#).theme, ThemeSetting::System);
        assert_eq!(parse(r#"{"theme":3}"#).theme, ThemeSetting::System);
        assert_eq!(parse("not json").theme, ThemeSetting::System);
        assert_eq!(parse("{}").theme, ThemeSetting::System);
    }

    #[test]
    fn settings_path_follows_each_platform_convention() {
        assert_eq!(
            settings_path("macos", env(&[("HOME", "/Users/me")])),
            Some(PathBuf::from(
                "/Users/me/Library/Application Support/netsu/desktop.json"
            ))
        );
        assert_eq!(
            settings_path(
                "windows",
                env(&[("APPDATA", r"C:\Users\me\AppData\Roaming")])
            ),
            Some(
                PathBuf::from(r"C:\Users\me\AppData\Roaming")
                    .join("netsu")
                    .join("desktop.json")
            )
        );
        assert_eq!(
            settings_path("linux", env(&[("HOME", "/home/me")])),
            Some(PathBuf::from("/home/me/.config/netsu/desktop.json"))
        );
        assert_eq!(
            settings_path(
                "linux",
                env(&[("HOME", "/home/me"), ("XDG_CONFIG_HOME", "/cfg")])
            ),
            Some(PathBuf::from("/cfg/netsu/desktop.json"))
        );
        assert_eq!(settings_path("linux", env(&[])), None);
    }

    #[test]
    fn save_then_load_returns_the_same_settings() {
        let dir = std::env::temp_dir().join(format!("netsu-settings-{}", std::process::id()));
        let path = dir.join("desktop.json");
        let settings = Settings {
            theme: ThemeSetting::Light,
        };
        save(&path, settings).expect("save");
        assert_eq!(load(&path), settings);
        assert_eq!(load(&dir.join("missing.json")), Settings::default());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
