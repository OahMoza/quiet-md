//! A knowledge base entry's front matter is what `@` finds it by and what
//! 反向引用 reads: its own `id`, and the `related_to` targets it declares.

use fdl_core::store::Store;
use std::path::PathBuf;

const RULE_A: &str = "---\nid: rule-a\ntitle: 规则 A\nrelated_to:\n  - rule-b\n---\n\n# 规则 A\n";
const RULE_B: &str = "---\nid: rule-b\ntitle: 规则 B\n---\n\n# 规则 B\n";

fn library(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fdl-kb-refs-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("rule-a.md"), RULE_A).unwrap();
    std::fs::write(dir.join("rule-b.md"), RULE_B).unwrap();
    dir
}

fn id_of(store: &mut Store, title: &str) -> String {
    store.list().into_iter().find(|e| e.title == title).unwrap_or_else(|| panic!("no {title}")).id
}

#[test]
fn an_entry_is_found_by_its_front_matter_id() {
    let dir = library("id");
    let mut store = Store::open_library(dir.clone()).unwrap();
    let a = id_of(&mut store, "rule-a");
    assert_eq!(store.kb_id_of(&a), Some("rule-a"));
    assert_eq!(store.related_of(&a), ["rule-b".to_string()]);
    let b = id_of(&mut store, "rule-b");
    assert_eq!(store.kb_id_of(&b), Some("rule-b"));
    assert!(store.related_of(&b).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_wiki_link_names_the_document_it_points_at() {
    let dir = library("wiki");
    std::fs::write(dir.join("linked.md"), "# Linked\n\nSee [[rule-a]] and [[rule-b|别名]].\n").unwrap();
    let mut store = Store::open_library(dir.clone()).unwrap();
    let a = id_of(&mut store, "rule-a");
    let b = id_of(&mut store, "rule-b");
    let linked = id_of(&mut store, "linked");
    let mut got = store.wiki_of(&linked).to_vec();
    got.sort();
    let mut want = vec![a, b];
    want.sort();
    assert_eq!(got, want);
    // A page that only names itself is no reference.
    std::fs::write(dir.join("self.md"), "# Self\n\n[[self]]\n").unwrap();
    let mut store = Store::open_library(dir.clone()).unwrap();
    let me = id_of(&mut store, "self");
    assert!(store.wiki_of(&me).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_document_without_front_matter_has_no_id() {
    let dir = library("plain");
    std::fs::write(dir.join("plain.md"), "# Just a note\n").unwrap();
    let mut store = Store::open_library(dir.clone()).unwrap();
    let plain = id_of(&mut store, "plain");
    assert_eq!(store.kb_id_of(&plain), None);
    assert!(store.related_of(&plain).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}
