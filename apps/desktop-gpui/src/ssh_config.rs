//! Host aliases from the OpenSSH client configuration, for the host picker. Only the
//! `Host` and `HostName` lines are read. Patterns with wildcards or a leading `!` are
//! not concrete hosts, so they are skipped; `Match` blocks are ignored. `Include` lines are
//! followed the way OpenSSH reads them: relative paths resolve from `~/.ssh`, `~` is the
//! home directory, and `*` and `?` match within a file name.

use std::path::{Path, PathBuf};

/// OpenSSH stops reading includes past a depth like this; so do we, which also breaks
/// accidental include cycles.
const MAX_INCLUDE_DEPTH: usize = 8;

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

/// The user's home directory and its `.ssh` folder.
fn ssh_dirs() -> Option<(PathBuf, PathBuf)> {
    let home = PathBuf::from(std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?);
    let ssh = home.join(".ssh");
    Some((home, ssh))
}

/// The hosts in the user's config file, including every file it includes. A missing or
/// unreadable file gives none.
pub fn load_default() -> Vec<SshHost> {
    let Some((home, ssh)) = ssh_dirs() else {
        return Vec::new();
    };
    let mut text = String::new();
    expand_file(&ssh.join("config"), &home, &ssh, 0, &mut text);
    parse(&text)
}

/// Appends `path`'s text to `out`, replacing each `Include` line with the text of the
/// files it names. Missing files are skipped.
fn expand_file(path: &Path, home: &Path, ssh: &Path, depth: usize, out: &mut String) {
    let Ok(content) = std::fs::read_to_string(path) else {
        return;
    };
    for line in content.lines() {
        let (key, value) = split_keyword(line.trim());
        if key.eq_ignore_ascii_case("include") && depth < MAX_INCLUDE_DEPTH {
            for pattern in value.split_whitespace() {
                for included in resolve_include(pattern, home, ssh) {
                    expand_file(&included, home, ssh, depth + 1, out);
                }
            }
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
}

/// The files one `Include` argument names, sorted, with `*` and `?` expanded in the
/// final path component.
fn resolve_include(pattern: &str, home: &Path, ssh: &Path) -> Vec<PathBuf> {
    let expanded = match pattern.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None => PathBuf::from(pattern),
    };
    let full = if expanded.is_absolute() {
        expanded
    } else {
        ssh.join(expanded)
    };
    let (Some(dir), Some(name)) = (full.parent(), full.file_name().and_then(|n| n.to_str())) else {
        return Vec::new();
    };
    if !name.contains(['*', '?']) {
        return if full.is_file() {
            vec![full.clone()]
        } else {
            Vec::new()
        };
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut matches: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|candidate| {
            candidate
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| wildcard_match(name, n))
                && candidate.is_file()
        })
        .collect();
    matches.sort();
    matches
}

/// Matches `text` against `pattern`, where `*` is any run of characters and `?` is one.
fn wildcard_match(pattern: &str, text: &str) -> bool {
    let (pattern, text): (Vec<char>, Vec<char>) =
        (pattern.chars().collect(), text.chars().collect());
    let (mut p, mut t) = (0, 0);
    let (mut star, mut mark) = (None, 0);
    while t < text.len() {
        if p < pattern.len() && (pattern[p] == '?' || pattern[p] == text[t]) {
            p += 1;
            t += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star = Some(p);
            mark = t;
            p += 1;
        } else if let Some(star_at) = star {
            p = star_at + 1;
            mark += 1;
            t = mark;
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|c| *c == '*')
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

    #[test]
    fn wildcard_match_handles_star_and_question_mark() {
        assert!(wildcard_match("*.conf", "a.conf"));
        assert!(wildcard_match("c?nfig", "config"));
        assert!(wildcard_match("extra*", "extra"));
        assert!(!wildcard_match("config", "config2"));
        assert!(!wildcard_match("c?nfig", "cnfig"));
    }

    #[test]
    fn includes_are_expanded_relative_to_the_ssh_directory() {
        let dir = std::env::temp_dir().join(format!("netsu-ssh-{}", std::process::id()));
        let ssh = dir.join(".ssh");
        std::fs::create_dir_all(ssh.join("conf.d")).unwrap();
        std::fs::write(
            ssh.join("config"),
            "Host main\n  HostName main.example.com\nInclude conf.d/*.conf\nInclude missing-file\n",
        )
        .unwrap();
        std::fs::write(ssh.join("conf.d/a.conf"), "Host from-a\n").unwrap();
        std::fs::write(ssh.join("conf.d/b.conf"), "Host from-b\n").unwrap();
        std::fs::write(ssh.join("conf.d/skip.txt"), "Host skipped\n").unwrap();

        let mut text = String::new();
        expand_file(&ssh.join("config"), &dir, &ssh, 0, &mut text);
        let hosts = parse(&text);
        assert_eq!(aliases(&hosts), vec!["from-a", "from-b", "main"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn include_cycles_stop_at_the_depth_limit() {
        let dir = std::env::temp_dir().join(format!("netsu-ssh-cycle-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("config"), "Include config\nHost loop\n").unwrap();
        let mut text = String::new();
        expand_file(&dir.join("config"), &dir, &dir, 0, &mut text);
        assert_eq!(aliases(&parse(&text)), vec!["loop"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
