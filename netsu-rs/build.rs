//! Embeds the built web UI (`web-dist/`) into the `netsu` binary.
//!
//! `web-dist` is the build output of `apps/web` and is git-ignored; it is
//! produced by `bun run build:web` at the repository root. Without it the
//! crate still builds and serves a placeholder page that explains how to build
//! the real one, unless `NETSU_REQUIRE_WEB_DIST=1` is set (release builds), in
//! which case a missing UI fails the build instead of shipping a placeholder.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

const PLACEHOLDER: &str =
    "netsu web UI was not built. Run \"bun run build:web\" at the repository root and rebuild.";

fn main() {
    println!("cargo:rerun-if-changed=web-dist");
    println!("cargo:rerun-if-env-changed=NETSU_REQUIRE_WEB_DIST");

    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR is set by cargo"));
    let target = out_dir.join("web_assets.rs");

    if std::env::var_os("CARGO_FEATURE_WEB").is_none() {
        std::fs::write(&target, "pub static ASSETS: &[(&str, &[u8])] = &[];\n")
            .expect("write web_assets.rs");
        return;
    }

    // The generated `include_bytes!` paths are resolved relative to OUT_DIR, so
    // the dist directory must be absolute or every embed fails to compile.
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("set by cargo"));
    let dist_path = manifest.join("web-dist");
    let dist = dist_path.as_path();
    let index = dist.join("index.html");
    let require = std::env::var_os("NETSU_REQUIRE_WEB_DIST").is_some_and(|value| value == "1");

    if !index.is_file() {
        if require {
            panic!("{PLACEHOLDER}");
        }
        let placeholder = out_dir.join("placeholder-index.html");
        std::fs::write(&placeholder, placeholder_html()).expect("write placeholder page");
        let mut source = String::from("pub static ASSETS: &[(&str, &[u8])] = &[\n");
        writeln!(
            source,
            "    (\"index.html\", include_bytes!({:?})),",
            placeholder.display().to_string()
        )
        .unwrap();
        source.push_str("];\n");
        std::fs::write(&target, source).expect("write web_assets.rs");
        return;
    }

    let mut files = Vec::new();
    collect(dist, dist, &mut files).expect("walk web-dist");
    files.sort();

    let mut source = String::from("pub static ASSETS: &[(&str, &[u8])] = &[\n");
    for (relative, absolute) in files {
        writeln!(
            source,
            "    ({relative:?}, include_bytes!({:?})),",
            absolute.display().to_string()
        )
        .unwrap();
    }
    source.push_str("];\n");
    std::fs::write(&target, source).expect("write web_assets.rs");
}

/// Collects `(forward-slash relative path, absolute path)` for every file.
fn collect(root: &Path, dir: &Path, files: &mut Vec<(String, PathBuf)>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let metadata = entry.metadata()?;
        if metadata.is_dir() {
            collect(root, &path, files)?;
        } else if metadata.is_file() {
            let relative = path
                .strip_prefix(root)
                .expect("path is under web-dist")
                .to_string_lossy()
                .replace('\\', "/");
            files.push((relative, path));
        }
    }
    Ok(())
}

fn placeholder_html() -> String {
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head><meta charset=\"utf-8\">\
<title>netsu web</title></head>\n<body style=\"font-family: system-ui, sans-serif; \
max-width: 40rem; margin: 4rem auto; padding: 0 1rem;\">\n\
<h1>netsu web</h1>\n<p>{PLACEHOLDER}</p>\n</body>\n</html>\n"
    )
}
