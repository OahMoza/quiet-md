//! A write that comes from outside the editor — a property edited in the page —
//! leaves the file's text before it in 版本历史, so it can be gone back to.

use fdl_core::store::{INTERNAL, Store};
use std::path::PathBuf;

fn library(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fdl-version-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("rule-a.md"), "---\nid: rule-a\nstatus: draft\n---\n\n# 规则 A\n").unwrap();
    dir
}

fn version_count(dir: &std::path::Path, id: &str) -> usize {
    std::fs::read_dir(dir.join(INTERNAL).join("history").join(id))
        .map(|d| d.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "md")).count())
        .unwrap_or(0)
}

#[test]
fn a_write_outside_the_editor_keeps_a_version() {
    let dir = library("kept");
    let mut store = Store::open_library(dir.clone()).unwrap();
    let a = store.list().into_iter().find(|e| e.title == "rule-a").map(|e| e.id).unwrap();
    let text = std::fs::read_to_string(dir.join("rule-a.md")).unwrap();
    assert_eq!(version_count(&dir, &a), 0);
    store.keep_version_of(&a, &text);
    assert_eq!(version_count(&dir, &a), 1);
    // The same text again adds nothing: the newest one already holds it.
    store.keep_version_of(&a, &text);
    assert_eq!(version_count(&dir, &a), 1);
    let _ = std::fs::remove_dir_all(&dir);
}
