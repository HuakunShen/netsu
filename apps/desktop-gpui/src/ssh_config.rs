//! Host aliases from the OpenSSH client configuration, for the host picker. Only the
//! `Host` and `HostName` lines are read. Patterns with wildcards or a leading `!` are
//! not concrete hosts, so they are skipped; `Match` blocks are ignored. `Include` lines
//! are not followed, so hosts that live only in an included file do not appear.

use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SshHost {
    /// The name to type after `ssh`, which is also what the test target should be.
    pub alias: String,
    /// The `HostName` from the same block, when the block sets one.
    pub hostname: Option<String>,
}

/// Parses OpenSSH client config text into concrete host aliases, sorted by name with the
/// first definition of each alias kept.
pub fn parse(text: &str) -> Vec<SshHost> {
    // Each block: the aliases from its `Host` line, and its `HostName` if it has one.
    let mut blocks: Vec<(Vec<String>, Option<String>)> = Vec::new();
    let mut in_match = false;

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = split_keyword(line);
        match key.to_ascii_lowercase().as_str() {
            "host" => {
                in_match = false;
                let aliases = value.split_whitespace().map(str::to_string).collect();
                blocks.push((aliases, None));
            }
            "match" => {
                in_match = true;
            }
            "hostname" if !in_match => {
                if let Some(block) = blocks.last_mut() {
                    if block.1.is_none() && !value.is_empty() {
                        block.1 = Some(value.to_string());
                    }
                }
            }
            _ => {}
        }
    }

    let mut hosts: Vec<SshHost> = Vec::new();
    for (aliases, hostname) in blocks {
        for alias in aliases {
            if !is_concrete(&alias) || hosts.iter().any(|host| host.alias == alias) {
                continue;
            }
            hosts.push(SshHost {
                alias,
                hostname: hostname.clone(),
            });
        }
    }
    hosts.sort_by_key(|host| host.alias.to_lowercase());
    hosts
}

/// Splits `Keyword value` or `Keyword=value` into its keyword and the trimmed value.
fn split_keyword(line: &str) -> (&str, &str) {
    let end = line
        .find(|c: char| c.is_whitespace() || c == '=')
        .unwrap_or(line.len());
    let (key, rest) = line.split_at(end);
    let value = rest
        .trim_start_matches(|c: char| c.is_whitespace() || c == '=')
        .trim();
    (key, value)
}

/// A pattern names one concrete host when it has no wildcard and is not negated.
fn is_concrete(alias: &str) -> bool {
    !alias.is_empty() && !alias.contains(['*', '?', '!'])
}

/// The user's config file: `~/.ssh/config` (`%USERPROFILE%` on Windows).
pub fn default_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    Some(PathBuf::from(home).join(".ssh").join("config"))
}

/// The hosts in the user's config file. A missing or unreadable file gives none.
pub fn load_default() -> Vec<SshHost> {
    default_path()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .map(|text| parse(&text))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn aliases(hosts: &[SshHost]) -> Vec<&str> {
        hosts.iter().map(|host| host.alias.as_str()).collect()
    }

    #[test]
    fn reads_concrete_aliases_and_their_hostnames() {
        let hosts = parse(
            "Host build\n  HostName build.example.com\n  User me\n\nHost  nas\n    HostName 10.0.0.5\n",
        );
        assert_eq!(aliases(&hosts), vec!["build", "nas"]);
        assert_eq!(hosts[0].hostname.as_deref(), Some("build.example.com"));
        assert_eq!(hosts[1].hostname.as_deref(), Some("10.0.0.5"));
    }

    #[test]
    fn skips_wildcards_and_negated_patterns() {
        let hosts = parse("Host *\n  ServerAliveInterval 60\nHost *.lan !secret web-1\n");
        assert_eq!(aliases(&hosts), vec!["web-1"]);
    }

    #[test]
    fn a_block_with_several_aliases_shares_its_hostname() {
        let hosts = parse("Host a b\n  HostName shared.example.com\n");
        assert_eq!(aliases(&hosts), vec!["a", "b"]);
        assert!(hosts
            .iter()
            .all(|host| host.hostname.as_deref() == Some("shared.example.com")));
    }

    #[test]
    fn match_blocks_do_not_leak_their_hostname_into_hosts() {
        // Lines after `Match` belong to the Match block, so neither HostName applies to
        // the `Host real` block above it.
        let hosts = parse(
            "Host real\nMatch host other\n  HostName wrong.example.com\nHostName also.example.com\n",
        );
        assert_eq!(aliases(&hosts), vec!["real"]);
        assert_eq!(hosts[0].hostname, None);
    }

    #[test]
    fn keywords_are_case_insensitive_and_accept_equals() {
        let hosts = parse("HOST=eq\nhostname=eq.example.com\n");
        assert_eq!(aliases(&hosts), vec!["eq"]);
        assert_eq!(hosts[0].hostname.as_deref(), Some("eq.example.com"));
    }

    #[test]
    fn comments_and_empty_input_give_no_hosts() {
        assert!(parse("").is_empty());
        assert!(parse("# Host commented\n   \n").is_empty());
    }

    #[test]
    fn sorts_case_insensitively_and_keeps_the_first_definition() {
        let hosts = parse("Host beta\n  HostName one\nHost Alpha beta\n  HostName two\n");
        assert_eq!(aliases(&hosts), vec!["Alpha", "beta"]);
        assert_eq!(hosts[1].hostname.as_deref(), Some("one"));
    }
}
