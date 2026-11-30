//! How netsu was installed, and the command that upgrades it through that channel.
//!
//! netsu does not replace its own binary. Each install channel already has an
//! upgrade path with its own trust checks (Homebrew, winget, cargo, and the
//! checksum-verified `install.sh`), so netsu detects the channel from the resolved
//! executable path and runs or prints that channel's command.

use std::path::{Path, PathBuf};

/// The install channel, inferred from the executable's resolved path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Homebrew,
    Winget,
    Cargo,
    /// The `~/.local/bin/netsu` placed by `install.sh`.
    InstallScript,
    /// Anything else: a manual copy, a build tree, or an unknown package manager.
    Unknown,
}

impl Channel {
    /// Human-readable name for status output.
    pub fn label(self) -> &'static str {
        match self {
            Channel::Homebrew => "Homebrew",
            Channel::Winget => "winget",
            Channel::Cargo => "cargo",
            Channel::InstallScript => "install.sh",
            Channel::Unknown => "an unknown source",
        }
    }
}

/// Where the installer places netsu, relative to the home directory.
pub const INSTALL_SCRIPT_RELATIVE: &str = ".local/bin/netsu";

/// Classifies an executable path. `exe` should already be resolved (symlinks
/// followed); `home` is the user's home directory, if known.
pub fn detect(exe: &Path, home: Option<&Path>) -> Channel {
    let text = exe
        .to_string_lossy()
        .replace('\\', "/")
        .to_ascii_lowercase();
    if text.contains("/cellar/netsu/") {
        return Channel::Homebrew;
    }
    if text.contains("/winget/packages/") || text.contains("/winget/links/") {
        return Channel::Winget;
    }
    if text.contains("/.cargo/bin/") {
        return Channel::Cargo;
    }
    if let Some(home) = home
        && exe == home.join(INSTALL_SCRIPT_RELATIVE)
    {
        return Channel::InstallScript;
    }
    Channel::Unknown
}

/// The upgrade action for a channel: a command to run, or text to show when netsu
/// should not run it itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpgradeAction {
    /// A program and its arguments, run with inherited stdio.
    Run { program: String, args: Vec<String> },
    /// The user runs this line themselves (a shell pipeline netsu does not execute).
    Print { command: String },
}

pub const INSTALL_SCRIPT_URL: &str =
    "https://raw.githubusercontent.com/HuakunShen/netsu/main/install.sh";
pub const RELEASES_URL: &str = "https://github.com/HuakunShen/netsu/releases";

pub fn upgrade_action(channel: Channel) -> UpgradeAction {
    match channel {
        Channel::Homebrew => UpgradeAction::Run {
            program: "brew".into(),
            args: vec!["upgrade".into(), "netsu".into()],
        },
        Channel::Winget => UpgradeAction::Run {
            program: "winget".into(),
            args: vec![
                "upgrade".into(),
                "--id".into(),
                "HuakunShen.netsu".into(),
                "--exact".into(),
            ],
        },
        Channel::Cargo => UpgradeAction::Run {
            program: "cargo".into(),
            args: vec!["install".into(), "netsu".into(), "--locked".into()],
        },
        // The installer downloads over the network and pipes into a shell. netsu
        // shows the line instead of running it.
        Channel::InstallScript => UpgradeAction::Print {
            command: format!("curl -fsSL {INSTALL_SCRIPT_URL} | sh"),
        },
        Channel::Unknown => UpgradeAction::Print {
            command: format!("download the latest release from {RELEASES_URL}"),
        },
    }
}

/// The current executable's resolved path and the home directory, for `detect`.
pub fn current_install_location() -> Option<(PathBuf, Option<PathBuf>)> {
    let exe = std::env::current_exe().ok()?;
    let exe = std::fs::canonicalize(&exe).unwrap_or(exe);
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from);
    Some((exe, home))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn homebrew_cellar_paths_are_homebrew() {
        for path in [
            "/opt/homebrew/Cellar/netsu/0.2.8/bin/netsu",
            "/home/linuxbrew/.linuxbrew/Cellar/netsu/0.2.8/bin/netsu",
            "/usr/local/Cellar/netsu/0.2.8/bin/netsu",
        ] {
            assert_eq!(detect(Path::new(path), None), Channel::Homebrew, "{path}");
        }
    }

    #[test]
    fn winget_paths_are_winget_regardless_of_case_and_separator() {
        let path = r"C:\Users\me\AppData\Local\Microsoft\WinGet\Packages\HuakunShen.netsu_Microsoft.Winget.Source_8wekyb3d8bbwe\netsu.exe";
        assert_eq!(detect(Path::new(path), None), Channel::Winget);
        assert_eq!(
            detect(
                Path::new(r"C:\Users\me\AppData\Local\Microsoft\WinGet\Links\netsu.exe"),
                None
            ),
            Channel::Winget
        );
    }

    #[test]
    fn cargo_bin_is_cargo() {
        assert_eq!(
            detect(Path::new("/Users/me/.cargo/bin/netsu"), None),
            Channel::Cargo
        );
    }

    #[test]
    fn install_script_is_recognised_only_at_its_exact_location() {
        let home = Path::new("/Users/me");
        assert_eq!(
            detect(Path::new("/Users/me/.local/bin/netsu"), Some(home)),
            Channel::InstallScript
        );
        assert_eq!(
            detect(Path::new("/Users/me/bin/netsu"), Some(home)),
            Channel::Unknown
        );
        assert_eq!(
            detect(Path::new("/Users/me/.local/bin/netsu"), None),
            Channel::Unknown
        );
    }

    #[test]
    fn build_trees_are_unknown() {
        assert_eq!(
            detect(
                Path::new("/Volumes/x/netsu/netsu-rs/target/release/netsu"),
                None
            ),
            Channel::Unknown
        );
    }

    #[test]
    fn brew_upgrades_through_brew_and_cargo_through_cargo() {
        assert_eq!(
            upgrade_action(Channel::Homebrew),
            UpgradeAction::Run {
                program: "brew".into(),
                args: vec!["upgrade".into(), "netsu".into()],
            }
        );
        assert!(matches!(
            upgrade_action(Channel::Cargo),
            UpgradeAction::Run { ref program, .. } if program == "cargo"
        ));
    }

    #[test]
    fn install_script_and_unknown_are_printed_not_run() {
        assert!(matches!(
            upgrade_action(Channel::InstallScript),
            UpgradeAction::Print { .. }
        ));
        assert!(matches!(
            upgrade_action(Channel::Unknown),
            UpgradeAction::Print { .. }
        ));
    }
}
