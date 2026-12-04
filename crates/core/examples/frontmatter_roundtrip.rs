//! Reads every Markdown file under a directory and checks that front matter
//! read as properties writes back byte for byte: the gate for editing one
//! property without disturbing a byte of the rest.
//!
//! cargo run --release -p fdl_core --example frontmatter_roundtrip -- <dir>

use fdl_core::frontmatter::parse;
use fdl_core::markdown::front_matter;
use std::path::Path;

fn main() {
    let dir = std::env::args().nth(1).unwrap_or_else(|| {
        eprintln!("usage: frontmatter_roundtrip <dir>");
        std::process::exit(2)
    });
    let mut seen = 0usize;
    let mut with_front = 0usize;
    let mut checked = 0usize;
    let mut malformed: Vec<String> = Vec::new();
    let mut mismatched: Vec<String> = Vec::new();
    walk(Path::new(&dir), &mut |path| {
        let Ok(text) = std::fs::read_to_string(path) else { return };
        seen += 1;
        let (front, _) = front_matter(&text);
        if front.is_empty() {
            return;
        }
        with_front += 1;
        let fm = parse(front);
        if fm.malformed {
            malformed.push(path.display().to_string());
            return;
        }
        for prop in &fm.props {
            checked += 1;
            match fdl_core::frontmatter::set(front, &prop.key, &prop.value) {
                Some(out) if out == front => {}
                _ => mismatched.push(format!("{} :: {}", path.display(), prop.key)),
            }
        }
    });
    println!("files {seen}, with front matter {with_front}, properties checked {checked}");
    if !malformed.is_empty() {
        println!("\nmalformed (shown raw, never rewritten): {}", malformed.len());
        for p in malformed.iter().take(10) {
            println!("  {p}");
        }
    }
    if !mismatched.is_empty() {
        println!("\nMISMATCH: {}", mismatched.len());
        for p in mismatched.iter().take(20) {
            println!("  {p}");
        }
        std::process::exit(1);
    }
    println!("\nround trip: byte for byte");
}

fn walk(dir: &Path, f: &mut impl FnMut(&Path)) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, f);
        } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("md")) {
            f(&path);
        }
    }
}
