//! User settings: a small JSON file in the platform config directory. Anything missing
//! or malformed falls back to the defaults, so a damaged file never blocks startup.

use std::path::{Path, PathBuf};

/// How many recently used test targets are remembered.
pub const RECENT_HOSTS_LIMIT: usize = 8;
/// Longest target accepted into the recent list; longer strings are not host names.
const RECENT_HOST_MAX_BYTES: usize = 255;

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

/// The least opacity a surface can be set to. 0 is fully see-through; text and borders stay
/// opaque at every setting, so text still reads there.
pub const SURFACE_OPACITY_MIN: f32 = 0.0;
/// The opacity surfaces start at: see-through, but readable over the frosted window.
pub const SURFACE_OPACITY_DEFAULT: f32 = 0.6;

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub theme: ThemeSetting,
    /// Test targets the user typed or picked, newest first, without duplicates.
    pub recent_hosts: Vec<String>,
    /// Frosted, see-through window background. On by default; the switch in Settings turns
    /// it off for platforms or users where the blur looks wrong.
    pub glass: bool,
    /// How opaque the panels, cards and fields are, from `SURFACE_OPACITY_MIN` (see-through)
    /// to 1.0 (solid). It only applies while `glass` is on.
    pub surface_opacity: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: ThemeSetting::default(),
            recent_hosts: Vec::new(),
            glass: true,
            surface_opacity: SURFACE_OPACITY_DEFAULT,
        }
    }
}

/// Clamps an opacity into the range the settings accept.
pub fn clamp_surface_opacity(value: f32) -> f32 {
    value.clamp(SURFACE_OPACITY_MIN, 1.0)
}

impl Settings {
    /// Moves `host` to the front of the recent list, dropping any older copy and any
    /// entry beyond the limit. Blank and implausibly long values are ignored.
    pub fn remember_host(&mut self, host: &str) {
        remember_recent(&mut self.recent_hosts, host);
    }
}

/// The rules behind `Settings::remember_host`, on a bare list.
pub fn remember_recent(hosts: &mut Vec<String>, host: &str) {
    let host = host.trim();
    if host.is_empty() || host.len() > RECENT_HOST_MAX_BYTES {
        return;
    }
    hosts.retain(|known| known != host);
    hosts.insert(0, host.to_string());
    hosts.truncate(RECENT_HOSTS_LIMIT);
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

/// Parses the settings text. Unknown or malformed fields give their defaults.
pub fn parse(text: &str) -> Settings {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
        return Settings::default();
    };
    let theme = value
        .get("theme")
        .and_then(|theme| theme.as_str())
        .and_then(ThemeSetting::parse)
        .unwrap_or_default();
    let glass = value
        .get("glass")
        .and_then(|glass| glass.as_bool())
        .unwrap_or(true);
    let surface_opacity = value
        .get("surface_opacity")
        .and_then(|opacity| opacity.as_f64())
        .map(|opacity| clamp_surface_opacity(opacity as f32))
        .unwrap_or(SURFACE_OPACITY_DEFAULT);
    let mut settings = Settings {
        theme,
        recent_hosts: Vec::new(),
        glass,
        surface_opacity,
    };
    if let Some(hosts) = value.get("recent_hosts").and_then(|hosts| hosts.as_array()) {
        // Insert oldest first so the newest entry ends up at the front, applying the
        // same rules as `remember_host`.
        let stored: Vec<&str> = hosts.iter().filter_map(|host| host.as_str()).collect();
        for host in stored.iter().rev() {
            settings.remember_host(host);
        }
    }
    settings
}

pub fn load(path: &Path) -> Settings {
    std::fs::read_to_string(path)
        .map(|text| parse(&text))
        .unwrap_or_default()
}

/// Writes the file through a temporary sibling, so a crash never leaves it half written.
pub fn save(path: &Path, settings: &Settings) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = serde_json::json!({
        "theme": settings.theme.as_str(),
        "recent_hosts": settings.recent_hosts,
        "glass": settings.glass,
        "surface_opacity": settings.surface_opacity,
    })
    .to_string();
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, text)?;
    std::fs::rename(&temporary, path)
}

/// Loads the file, applies `change`, and saves it. Each writer changes only its own
/// fields, so the theme and the recent hosts can be saved independently.
pub fn update(path: &Path, change: impl FnOnce(&mut Settings)) -> std::io::Result<()> {
    let mut settings = load(path);
    change(&mut settings);
    save(path, &settings)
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
    fn remember_host_puts_the_newest_first_and_dedupes() {
        let mut settings = Settings::default();
        settings.remember_host("alpha");
        settings.remember_host("beta");
        settings.remember_host(" alpha ");
        assert_eq!(settings.recent_hosts, vec!["alpha", "beta"]);
    }

    #[test]
    fn remember_host_keeps_only_the_limit_and_ignores_blank_input() {
        let mut settings = Settings::default();
        for index in 0..(RECENT_HOSTS_LIMIT + 3) {
            settings.remember_host(&format!("host-{index}"));
        }
        settings.remember_host("   ");
        settings.remember_host(&"x".repeat(RECENT_HOST_MAX_BYTES + 1));
        assert_eq!(settings.recent_hosts.len(), RECENT_HOSTS_LIMIT);
        assert_eq!(
            settings.recent_hosts[0],
            format!("host-{}", RECENT_HOSTS_LIMIT + 2)
        );
    }

    #[test]
    fn parse_reads_recent_hosts_and_applies_the_rules() {
        let settings = parse(r#"{"recent_hosts":["a"," b ","a","",3]}"#);
        assert_eq!(settings.recent_hosts, vec!["a", "b"]);
        assert!(parse(r#"{"recent_hosts":"nope"}"#).recent_hosts.is_empty());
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
    fn save_then_load_keeps_theme_and_hosts() {
        let dir = std::env::temp_dir().join(format!("netsu-settings-{}", std::process::id()));
        let path = dir.join("desktop.json");
        let mut settings = Settings {
            theme: ThemeSetting::Light,
            recent_hosts: vec![],
            glass: false,
            surface_opacity: 0.4,
        };
        settings.remember_host("box.local");
        save(&path, &settings).expect("save");
        assert_eq!(load(&path), settings);
        assert_eq!(load(&dir.join("missing.json")), Settings::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn surface_opacity_defaults_and_stays_in_range() {
        assert_eq!(Settings::default().surface_opacity, SURFACE_OPACITY_DEFAULT);
        assert_eq!(parse("{}").surface_opacity, SURFACE_OPACITY_DEFAULT);
        assert_eq!(parse(r#"{"surface_opacity":0.9}"#).surface_opacity, 0.9);
        assert_eq!(parse(r#"{"surface_opacity":0.01}"#).surface_opacity, 0.01);
        assert_eq!(
            parse(r#"{"surface_opacity":-3}"#).surface_opacity,
            SURFACE_OPACITY_MIN
        );
        assert_eq!(parse(r#"{"surface_opacity":7}"#).surface_opacity, 1.0);
        assert_eq!(
            parse(r#"{"surface_opacity":"x"}"#).surface_opacity,
            SURFACE_OPACITY_DEFAULT
        );
    }

    #[test]
    fn glass_is_on_unless_the_file_turns_it_off() {
        assert!(Settings::default().glass);
        assert!(parse("{}").glass);
        assert!(parse(r#"{"glass":true}"#).glass);
        assert!(!parse(r#"{"glass":false}"#).glass);
        assert!(parse(r#"{"glass":"no"}"#).glass);
    }

    #[test]
    fn update_changes_only_the_named_field() {
        let dir = std::env::temp_dir().join(format!("netsu-update-{}", std::process::id()));
        let path = dir.join("desktop.json");
        update(&path, |s| s.theme = ThemeSetting::Dark).expect("theme");
        update(&path, |s| s.remember_host("edge-1")).expect("host");
        let loaded = load(&path);
        assert_eq!(loaded.theme, ThemeSetting::Dark);
        assert_eq!(loaded.recent_hosts, vec!["edge-1"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
