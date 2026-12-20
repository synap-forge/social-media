//! No logging call in the workspace may name post text, a handle, a DID, a link or an IP address.
//!
//! It reads the source of every crate and binary, finds each `trace!`, `debug!`, `info!`, `warn!`, `error!` and `event!`
//! call, and checks the names used as fields, arguments and `{placeholders}`. Words inside a plain string literal are
//! allowed (`"no text found"` is fine); `{text}` inside it is not, because that prints a variable called `text`.

use std::path::{Path, PathBuf};

/// A name is rejected if any of its `_`-separated words is one of these. The same words as `schemas/check-privacy.sh`.
const FORBIDDEN: &[&str] = &[
    "text", "handle", "did", "ip", "content", "body", "author", "username", "user", "email",
    "comment", "uri", "url", "rkey", "cid", "link",
];

const MACROS: &[&str] = &["trace", "debug", "info", "warn", "error", "event"];

#[derive(Debug, PartialEq)]
struct Finding {
    macro_name: String,
    name: String,
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The text between the parentheses that open at `start` (the index just after `(`), with nesting and strings respected.
fn balanced(src: &str, start: usize) -> Option<&str> {
    let bytes = src.as_bytes();
    let (mut depth, mut i, mut in_str) = (1usize, start, false);
    while i < bytes.len() {
        let c = bytes[i];
        if in_str {
            if c == b'\\' {
                i += 1;
            } else if c == b'"' {
                in_str = false;
            }
        } else {
            match c {
                b'"' => in_str = true,
                b'(' => depth += 1,
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(&src[start..i]);
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }
    None
}

/// Splits a macro body into code and the contents of its string literals.
fn split_literals(body: &str) -> (String, Vec<String>) {
    let (mut code, mut literals) = (String::new(), Vec::new());
    let mut chars = body.chars();
    while let Some(c) = chars.next() {
        if c == '"' {
            let mut lit = String::new();
            while let Some(d) = chars.next() {
                match d {
                    '\\' => {
                        chars.next();
                    }
                    '"' => break,
                    other => lit.push(other),
                }
            }
            literals.push(lit);
            code.push(' ');
        } else {
            code.push(c);
        }
    }
    (code, literals)
}

/// Names used in a literal as `{name}` or `{name:?}` placeholders (not `{{` escapes).
fn placeholders(lit: &str) -> Vec<String> {
    let mut out = Vec::new();
    let chars: Vec<char> = lit.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '{' {
            if chars.get(i + 1) == Some(&'{') {
                i += 2;
                continue;
            }
            let name: String = chars[i + 1..]
                .iter()
                .take_while(|c| is_ident(**c))
                .collect();
            if !name.is_empty() {
                out.push(name);
            }
        }
        i += 1;
    }
    out
}

fn forbidden_word(name: &str) -> bool {
    name.split('_')
        .any(|w| FORBIDDEN.contains(&w.to_lowercase().as_str()))
}

fn scan_source(src: &str) -> (usize, Vec<Finding>) {
    let (mut calls, mut findings) = (0, Vec::new());
    for macro_name in MACROS {
        let needle = format!("{macro_name}!(");
        for (at, _) in src.match_indices(&needle) {
            // Must be the macro itself: `info!(` or `tracing::info!(`, not `my_info!(`.
            if src[..at].chars().next_back().is_some_and(is_ident) {
                continue;
            }
            let Some(body) = balanced(src, at + needle.len()) else {
                continue;
            };
            calls += 1;
            let (code, literals) = split_literals(body);
            let mut names: Vec<String> = code
                .split(|c: char| !is_ident(c))
                .filter(|w| !w.is_empty())
                .map(String::from)
                .collect();
            for lit in &literals {
                names.extend(placeholders(lit));
            }
            for name in names {
                if forbidden_word(&name) {
                    findings.push(Finding {
                        macro_name: macro_name.to_string(),
                        name,
                    });
                }
            }
        }
    }
    (calls, findings)
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|x| x == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn the_scanner_flags_bad_calls() {
    for bad in [
        "info!(text = %t, \"x\");",
        "warn!(\"got {handle}\");",
        "tracing::error!(?did, \"x\");",
        "debug!(post_text);",
        "info!(\"from {client_ip:?}\");",
        "trace!(author_did = %a);",
        "info!(error = %e, url = u, \"fetch\");",
    ] {
        let (calls, findings) = scan_source(bad);
        assert_eq!(calls, 1, "{bad}");
        assert!(!findings.is_empty(), "should flag: {bad}");
    }
}

#[test]
fn the_scanner_allows_good_calls() {
    for good in [
        "info!(places = n, \"loaded {n} places\");",
        "info!(\"no text found in this batch\");",
        "warn!(error = %e, attempt, \"write failed, retrying\");",
        "tracing::info!(signal = which, \"shutdown requested\");",
        "info!(%health_addr, \"health endpoint listening\");",
        "info!(\"braces {{text}} are escaped\");",
        "info!(place_id = %id, topic = %topic, lang = %lang, \"post matched\");",
        "my_info!(text);",
    ] {
        let (_, findings) = scan_source(good);
        assert!(findings.is_empty(), "should allow: {good} -> {findings:?}");
    }
}

#[test]
fn no_logging_call_in_the_workspace_names_text_handles_dids_or_ips() {
    let root: PathBuf = [env!("CARGO_MANIFEST_DIR"), "..", ".."].iter().collect();
    let mut files = Vec::new();
    for group in ["crates", "bins"] {
        let Ok(dirs) = std::fs::read_dir(root.join(group)) else {
            continue;
        };
        for d in dirs.flatten() {
            rust_files(&d.path().join("src"), &mut files);
        }
    }
    assert!(
        files.len() >= 10,
        "found only {} source files; is the path right?",
        files.len()
    );
    let (mut calls, mut violations) = (0, Vec::new());
    for file in &files {
        let src = std::fs::read_to_string(file).unwrap();
        let (n, findings) = scan_source(&src);
        calls += n;
        for f in findings {
            violations.push(format!(
                "{}: {}!(..) uses `{}`",
                file.display(),
                f.macro_name,
                f.name
            ));
        }
    }
    assert!(
        calls >= 3,
        "found only {calls} logging calls; the scanner is not looking at the right code"
    );
    assert!(
        violations.is_empty(),
        "privacy rule broken:\n{}",
        violations.join("\n")
    );
}
